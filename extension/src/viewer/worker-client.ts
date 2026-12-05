// viewer から抽出 Worker を呼ぶ（設計書 6 章「viewer と抽出 Worker」、7 章「描き方」）。
// Worker からの応答は shared/messages.ts で確かめ、形の違うものと、送った要求に合わないものは捨てる。
// renderRegion は 1 つずつ送り、時間切れか Worker の error では Worker を作り直して open で開き直す。

import type { Extracted } from '../shared/layout.ts';
import { EXTRACT_TIMEOUT_MS, RENDER_TIMEOUT_MS } from '../shared/limits.ts';
import {
  parseWorkerResponse,
  type FailureKind,
  type PdfjsResources,
  type RectUnits,
  type RegionKind,
  type WorkerRequest,
} from '../shared/messages.ts';

export class ExtractError extends Error {
  readonly kind: FailureKind | 'timeout';
  readonly limitItem: string | undefined;
  readonly limit: number | undefined;
  constructor(kind: FailureKind | 'timeout', limitItem?: string, limit?: number) {
    super(`抽出に失敗した: ${kind}`);
    this.kind = kind;
    this.limitItem = limitItem;
    this.limit = limit;
  }
}

/**
 * 描画の失敗の種類。画面ではどれも 13 章「図の描画の失敗」として扱う。
 * - render：Worker が failed を返した
 * - timeout：制限時間を過ぎた（Worker を作り直した）
 * - crashed：Worker が error を出した（Worker を作り直した）
 * - unavailable：開き直しに失敗したか、Worker を止めたあとなので、描けない
 */
export type RenderFailureKind = 'render' | 'timeout' | 'crashed' | 'unavailable';

export class RenderError extends Error {
  readonly kind: RenderFailureKind;
  constructor(kind: RenderFailureKind) {
    super(`描画に失敗した: ${kind}`);
    this.kind = kind;
  }
}

/** 描く範囲と画素数（renderRegion の中身から、要求の ID を除いたもの）。 */
export interface RegionRequest {
  kind: RegionKind;
  index: number;
  page: number;
  rect: RectUnits;
  width: number;
  height: number;
}

export interface ExtractClientOptions {
  createWorker: () => Worker;
  /** extract と、作り直した Worker への最初の renderRegion の制限時間（ミリ秒）。 */
  timeoutMs?: number;
  /** renderRegion の制限時間（1 回、ミリ秒）。 */
  renderTimeoutMs?: number;
  setTimeout?: (fn: () => void, ms: number) => unknown;
  clearTimeout?: (handle: unknown) => void;
  /** 開き直しに失敗し、残りの図をどれも描けなくなったときに 1 回だけ呼ぶ（設計書 6 章）。 */
  onUnavailable?: () => void;
}

interface ExtractPending {
  type: 'extract';
  timer: unknown;
  onProgress: ((done: number, total: number) => void) | undefined;
  resolve: (data: Extracted) => void;
  reject: (e: ExtractError) => void;
}

interface RenderPending {
  type: 'render';
  id: number;
  timer: unknown;
  resolve: (blob: Blob) => void;
  reject: (e: RenderError) => void;
}

interface RenderJob {
  request: RegionRequest;
  resolve: (blob: Blob) => void;
  reject: (e: RenderError) => void;
}

/** 抽出 Worker を 1 つ持ち、extract と renderRegion を送る。 */
export class ExtractClient {
  private readonly options: ExtractClientOptions;
  private worker: Worker;
  /** 作り直しに備えて持つ PDF の元（設計書 6 章）。release で手放す。 */
  private pdf: Uint8Array | null = null;
  private resources: PdfjsResources | null = null;
  private current: ExtractPending | RenderPending | null = null;
  private readonly queue: RenderJob[] = [];
  private nextId = 0;
  /** 作り直した Worker への最初の renderRegion か（open の時間を含めて長い制限時間を当てる）。 */
  private reopened = false;
  /** 開き直しに失敗したか。失敗したら、その後の描画はすべて unavailable にする。 */
  private openFailed = false;
  /** extract を送る前に Worker が error を出したか（Worker の読み込みの失敗など）。 */
  private failedBeforeExtract = false;
  private released = false;

  constructor(options: ExtractClientOptions) {
    this.options = options;
    // PDF の取得と並行して Worker と pdf.js の読み込みを始めるため、作った時点で Worker を起動する（設計書 7 章の 8）。
    this.worker = this.spawn();
  }

  /**
   * PDF を抽出する。pdf は手元に持ち、写しを Worker に移す（設計書 6 章）。
   * @param onProgress Worker が progress を送るたびに、処理し終えたページの数とページの数で呼ぶ。抽出を待っている間だけ呼ぶ。
   */
  extract(
    pdf: Uint8Array,
    resources: PdfjsResources,
    onProgress?: (done: number, total: number) => void,
  ): Promise<Extracted> {
    if (this.failedBeforeExtract || this.released) {
      // 応答できない Worker に送って、制限時間まで待たないようにする。
      return Promise.reject(new ExtractError('parse'));
    }
    this.pdf = pdf;
    this.resources = resources;
    return new Promise<Extracted>((resolve, reject) => {
      const pending: ExtractPending = {
        type: 'extract',
        timer: undefined,
        onProgress,
        resolve,
        reject,
      };
      this.current = pending;
      pending.timer = this.setTimer(() => {
        if (this.current !== pending) return;
        // 応答を返さなくなった Worker を止める（設計書 6 章：圧縮爆弾や重い path への備え）。
        this.worker.terminate();
        this.finishExtract(pending, new ExtractError('timeout'));
      }, this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS);
      const copy = pdf.slice().buffer;
      if (!this.post({ type: 'extract', pdf: copy, resources }, [copy])) {
        this.finishExtract(pending, new ExtractError('parse'));
      }
    });
  }

  /** ページの一部を描く。前の要求の応答か時間切れを待ってから送る（設計書 6 章）。 */
  renderRegion(request: RegionRequest): Promise<Blob> {
    return new Promise<Blob>((resolve, reject) => {
      if (this.released) {
        reject(new RenderError('unavailable'));
        return;
      }
      this.queue.push({ request, resolve, reject });
      this.pump();
    });
  }

  /** 開き直しに失敗したか、release したあとで、どの図ももう描けないか。 */
  isUnavailable(): boolean {
    return this.openFailed || this.released;
  }

  /** Worker を止め、PDF の元を手放す（描いていない図と画像にする数式がなくなったとき、タブを閉じるとき）。 */
  release(): void {
    if (this.released) return;
    this.released = true;
    this.worker.terminate();
    this.pdf = null;
    const current = this.current;
    if (current?.type === 'render') this.finishRender(current, new RenderError('unavailable'));
    if (current?.type === 'extract') this.finishExtract(current, new ExtractError('parse'));
    for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
  }

  private setTimer(fn: () => void, ms: number): unknown {
    return this.options.setTimeout === undefined ? globalThis.setTimeout(fn, ms) : this.options.setTimeout(fn, ms);
  }

  private clearTimer(handle: unknown): void {
    if (this.options.clearTimeout === undefined) {
      globalThis.clearTimeout(handle as ReturnType<typeof globalThis.setTimeout>);
    } else {
      this.options.clearTimeout(handle);
    }
  }

  private spawn(): Worker {
    const worker = this.options.createWorker();
    // どの Worker からのイベントかを確かめ、止めた Worker から遅れて届いたものは捨てる。
    worker.addEventListener('message', (event: MessageEvent<unknown>) => {
      if (worker === this.worker) this.onMessage(event.data);
    });
    worker.addEventListener('error', () => {
      if (worker === this.worker) this.onError();
    });
    worker.addEventListener('messageerror', () => {
      if (worker === this.worker) this.onMessageError();
    });
    return worker;
  }

  private post(message: WorkerRequest, transfer: Transferable[]): boolean {
    try {
      this.worker.postMessage(message, transfer);
      return true;
    } catch {
      return false;
    }
  }

  private onMessage(data: unknown): void {
    const current = this.current;
    const pending = new Set<number>(current?.type === 'render' ? [current.id] : []);
    const message = parseWorkerResponse(data, pending);
    if (message === null) return;
    switch (message.type) {
      case 'extracted':
        if (current?.type === 'extract') this.finishExtract(current, message.data);
        return;
      case 'progress':
        // 抽出を待っている間だけ伝える。抽出のあと（描画の間など）に届いたものは捨てる。
        if (current?.type === 'extract') current.onProgress?.(message.done, message.total);
        return;
      case 'regionRendered':
        // parseWorkerResponse が、要求の ID が待っている要求と合うことを確かめている。
        if (current?.type === 'render') this.finishRender(current, message.blob);
        return;
      case 'failed':
        if (message.requestId !== undefined) {
          if (current?.type === 'render') this.finishRender(current, new RenderError('render'));
        } else if (current?.type === 'extract') {
          this.finishExtract(current, new ExtractError(message.kind, message.limitItem, message.limit));
        } else if (this.pdf !== null) {
          // 抽出のあとに届く要求の ID のない failed は、作り直した Worker の open の失敗（設計書 6 章）。
          this.failOpen();
        }
        return;
    }
  }

  private onError(): void {
    const current = this.current;
    if (current?.type === 'extract') {
      this.finishExtract(current, new ExtractError('parse'));
    } else if (current?.type === 'render') {
      // Worker の中の処理されない例外。その Worker の状態を信用できないので作り直す（設計書 6 章）。
      this.recreate();
      this.finishRender(current, new RenderError('crashed'));
    } else if (this.pdf === null) {
      // extract を送る前（PDF の取得中）の error。extract を呼ばれたらすぐ失敗させる。
      this.failedBeforeExtract = true;
      this.worker.terminate();
    } else if (this.reopened) {
      // 作り直した Worker が open を処理している間の error は、open の失敗として扱う。
      this.failOpen();
    } else {
      // 抽出のあと、描く要求を待っている間の error。次の要求に備えて作り直す。
      this.recreate();
    }
  }

  private onMessageError(): void {
    const current = this.current;
    if (current?.type === 'extract') this.finishExtract(current, new ExtractError('parse'));
    else if (current?.type === 'render') this.finishRender(current, new RenderError('render'));
  }

  private finishExtract(pending: ExtractPending, result: Extracted | ExtractError): void {
    if (this.current !== pending) return;
    this.current = null;
    this.clearTimer(pending.timer);
    if (result instanceof ExtractError) pending.reject(result);
    else pending.resolve(result);
    this.pump();
  }

  private finishRender(pending: RenderPending, result: Blob | RenderError): void {
    if (this.current !== pending) return;
    this.current = null;
    this.clearTimer(pending.timer);
    if (result instanceof RenderError) pending.reject(result);
    else pending.resolve(result);
    this.pump();
  }

  /** 開き直しに失敗した。どの図も描けないので、Worker を止めて PDF の元を手放す（設計書 6 章）。 */
  private failOpen(): void {
    if (this.openFailed) return;
    this.openFailed = true;
    this.reopened = false;
    this.worker.terminate();
    this.pdf = null;
    const current = this.current;
    if (current?.type === 'render') this.finishRender(current, new RenderError('unavailable'));
    for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
    this.options.onUnavailable?.();
  }

  /** Worker を止めて作り直し、open で文書を開き直させる（設計書 6 章）。 */
  private recreate(): void {
    this.worker.terminate();
    const pdf = this.pdf;
    const resources = this.resources;
    if (this.released || pdf === null || resources === null) return;
    this.worker = this.spawn();
    const copy = pdf.slice().buffer;
    if (this.post({ type: 'open', pdf: copy, resources }, [copy])) {
      this.reopened = true;
    } else {
      this.failOpen();
    }
  }

  private pump(): void {
    if (this.current !== null || this.released) return;
    // 描けないあいだは、待っている要求をまとめて失敗させる（再帰せずにループで回す）。
    while (this.openFailed || this.pdf === null) {
      const job = this.queue.shift();
      if (job === undefined) return;
      job.reject(new RenderError('unavailable'));
    }
    const job = this.queue.shift();
    if (job === undefined) return;
    const id = this.nextId;
    this.nextId += 1;
    const timeout = this.reopened
      ? (this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS)
      : (this.options.renderTimeoutMs ?? RENDER_TIMEOUT_MS);
    this.reopened = false;
    const pending: RenderPending = {
      type: 'render',
      id,
      timer: undefined,
      resolve: job.resolve,
      reject: job.reject,
    };
    this.current = pending;
    pending.timer = this.setTimer(() => {
      if (this.current !== pending) return;
      // 1 枚の図の時間切れで、残りの図を描けなくしないよう、Worker を作り直す（設計書 6 章）。
      this.recreate();
      this.finishRender(pending, new RenderError('timeout'));
    }, timeout);
    if (!this.post({ type: 'renderRegion', requestId: id, ...job.request }, [])) {
      this.finishRender(pending, new RenderError('render'));
    }
  }
}
