// viewer から抽出 Worker を呼ぶ（設計書 6 章「viewer と抽出 Worker」、7 章「描き方」）。
// Worker からの応答は shared/messages.ts で確かめ、形の違うものと、送った要求に合わないものは捨てる。
// renderRegion は Worker ごとに 1 つずつ送り、時間切れか Worker の error では、その Worker を作り直して open で開き直す。
// 描画の補助の Worker を 1 つ足し、抽出のあとは全体で同時に 2 件まで描く（ADR-0011）。

import type { Extracted } from '../shared/layout.ts';
import {
  EXTRACT_TIMEOUT_MS,
  MAX_CONCURRENT_RENDERS,
  MAX_PDF_BYTES_FOR_HELPER,
  RENDER_TIMEOUT_MS,
} from '../shared/limits.ts';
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

/** 描画の補助の Worker を起動してよいかを決める手がかり（ADR-0011）。 */
export interface HelperEnvironment {
  /** navigator.deviceMemory（GB）。取れなければ undefined。 */
  deviceMemory: number | undefined;
  /** navigator.hardwareConcurrency。取れなければ undefined。 */
  hardwareConcurrency: number | undefined;
}

/**
 * 機種から見て、描画の補助の Worker を起動するか（ADR-0011）。
 * 補助は PDF をもう 1 つ持ち、canvas を同時に 2 枚作るので、メモリーの少ない機種では起動しない。
 * コアが 2 つ以下の機種では、viewer のメインスレッドと Worker 2 つが CPU を取り合い、速くならないので起動しない。
 * PDF の大きさは、取得を終えてから ExtractClient が確かめる（MAX_PDF_BYTES_FOR_HELPER）。
 */
export function canStartRenderHelper(env: HelperEnvironment): boolean {
  if (env.deviceMemory !== undefined && !(env.deviceMemory > 4)) return false;
  return env.hardwareConcurrency !== undefined && env.hardwareConcurrency >= 3;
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
  /**
   * 描画の補助の Worker を起動するか（機種の条件。ADR-0011）。true なら、Worker 0 と一緒に起動しておき、
   * extract を送るときに、PDF が MAX_PDF_BYTES_FOR_HELPER 以下なら open させる。渡さなければ Worker 1 つで描く。
   */
  renderHelper?: boolean;
}

interface ExtractPending {
  type: 'extract';
  timer: unknown;
  onProgress: ((done: number, total: number) => void) | undefined;
  resolve: (data: Extracted) => void;
  reject: (e: ExtractError) => void;
}

interface RenderJob {
  request: RegionRequest;
  resolve: (blob: Blob) => void;
  reject: (e: RenderError) => void;
}

interface RenderPending {
  type: 'render';
  id: number;
  timer: unknown;
  job: RenderJob;
  /** 開いた（作り直した）Worker への最初の要求か。補助の Worker では、この要求の間の error を open の失敗とみなす。 */
  afterOpen: boolean;
}

/** Worker 1 つ分の状態。作り直しの規則は Worker ごとに当てる（設計書 6 章、ADR-0011）。 */
interface Slot {
  /** main は extract をした Worker、helper は抽出のあとに足した描画の補助の Worker。 */
  role: 'main' | 'helper';
  worker: Worker;
  current: ExtractPending | RenderPending | null;
  /** open を送ったあと、まだ最初の renderRegion を送っていないか（open の時間を含めて長い制限時間を当てる）。 */
  reopened: boolean;
}

/** 抽出 Worker を持ち、extract と renderRegion を送る。抽出のあとは、描画の補助の Worker を 1 つ足しうる。 */
export class ExtractClient {
  private readonly options: ExtractClientOptions;
  private readonly main: Slot;
  private helper: Slot | null = null;
  /** 作り直しと補助の Worker に備えて持つ PDF の元（設計書 6 章）。release で手放す。 */
  private pdf: Uint8Array | null = null;
  private resources: PdfjsResources | null = null;
  private readonly queue: RenderJob[] = [];
  private nextId = 0;
  /** 開き直しに失敗したか。失敗したら、その後の描画はすべて unavailable にする。 */
  private openFailed = false;
  /** extract を送る前に Worker が error を出したか（Worker の読み込みの失敗など）。 */
  private failedBeforeExtract = false;
  private released = false;

  constructor(options: ExtractClientOptions) {
    this.options = options;
    // PDF の取得と並行して Worker と pdf.js の読み込みを始めるため、作った時点で Worker を起動する（設計書 7 章の 8）。
    const main: Slot = { role: 'main', worker: undefined as unknown as Worker, current: null, reopened: false };
    this.main = main;
    this.spawn(main);
    // 補助の Worker も、スクリプトと pdf.js の読み込みを PDF の取得の間に済ませるため、ここで起動する（ADR-0011）。
    // 新しく起動した Worker は、読み込みと最初のフォントの読み込みに 100 ms 以上かかり、抽出のあとに起動すると描き始めに間に合わなかった。
    if (options.renderHelper === true) {
      const helper: Slot = { role: 'helper', worker: undefined as unknown as Worker, current: null, reopened: false };
      this.helper = helper;
      this.spawn(helper);
    }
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
    const slot = this.main;
    return new Promise<Extracted>((resolve, reject) => {
      const pending: ExtractPending = {
        type: 'extract',
        timer: undefined,
        onProgress,
        resolve,
        reject,
      };
      slot.current = pending;
      pending.timer = this.setTimer(() => {
        if (slot.current !== pending) return;
        // 応答を返さなくなった Worker を止める（設計書 6 章：圧縮爆弾や重い path への備え）。
        slot.worker.terminate();
        this.finishExtract(pending, new ExtractError('timeout'));
      }, this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS);
      const copy = pdf.slice().buffer;
      if (!this.post(slot, { type: 'extract', pdf: copy, resources }, [copy])) {
        this.finishExtract(pending, new ExtractError('parse'));
        return;
      }
      this.openHelper(pdf, resources);
    });
  }

  /** ページの一部を描く。手の空いた Worker に、全体で同時に 2 件まで送る（設計書 6 章、ADR-0011）。 */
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

  /**
   * 描画の補助の Worker を止め、Worker 1 つで描く（描く対象が 1 つ以下で、補助が要らないとき。ADR-0011）。
   * 補助が描いている途中の要求は、列に戻して Worker 0 で描き直す。
   */
  stopHelper(): void {
    this.dropHelper();
  }

  /** すべての Worker を止め、PDF の元を手放す（描いていない図と画像にする数式がなくなったとき、タブを閉じるとき）。 */
  release(): void {
    if (this.released) return;
    this.released = true;
    this.pdf = null;
    const slots = this.slots();
    this.helper = null;
    for (const slot of slots) {
      slot.worker.terminate();
      const current = slot.current;
      if (current?.type === 'render') this.finishRender(slot, current, new RenderError('unavailable'));
      if (current?.type === 'extract') this.finishExtract(current, new ExtractError('parse'));
    }
    for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
  }

  private slots(): Slot[] {
    return this.helper === null ? [this.main] : [this.main, this.helper];
  }

  private isLive(slot: Slot): boolean {
    return slot === this.main || slot === this.helper;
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

  /** slot に新しい Worker を作って入れる。 */
  private spawn(slot: Slot): void {
    const worker = this.options.createWorker();
    slot.worker = worker;
    // どの Worker からのイベントかを確かめ、止めた Worker と外した補助の Worker から遅れて届いたものは捨てる。
    const live = (): boolean => slot.worker === worker && this.isLive(slot);
    worker.addEventListener('message', (event: MessageEvent<unknown>) => {
      if (live()) this.onMessage(slot, event.data);
    });
    worker.addEventListener('error', () => {
      if (live()) this.onError(slot);
    });
    worker.addEventListener('messageerror', () => {
      if (live()) this.onMessageError(slot);
    });
  }

  private post(slot: Slot, message: WorkerRequest, transfer: Transferable[]): boolean {
    try {
      slot.worker.postMessage(message, transfer);
      return true;
    } catch {
      return false;
    }
  }

  private onMessage(slot: Slot, data: unknown): void {
    const current = slot.current;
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
        // parseWorkerResponse が、要求の ID がこの Worker の待っている要求と合うことを確かめている。
        if (current?.type === 'render') this.finishRender(slot, current, message.blob);
        return;
      case 'failed':
        if (message.requestId !== undefined) {
          if (current?.type === 'render') this.finishRender(slot, current, new RenderError('render'));
        } else if (current?.type === 'extract') {
          this.finishExtract(current, new ExtractError(message.kind, message.limitItem, message.limit));
        } else if (this.pdf !== null) {
          // 抽出のあとに届く要求の ID のない failed は、作り直した（補助の）Worker の open の失敗（設計書 6 章）。
          this.failOpenOf(slot);
        }
        return;
    }
  }

  private onError(slot: Slot): void {
    const current = slot.current;
    if (current?.type === 'extract') {
      this.finishExtract(current, new ExtractError('parse'));
    } else if (current?.type === 'render') {
      if (slot.role === 'helper' && current.afterOpen) {
        // 補助の Worker は open に応答を返さないので、最初の要求の間の error は open の失敗と区別できない。
        // 補助は速くするためだけにあるので、図を失敗にせず、補助を外して Worker 0 で描き直す（ADR-0011）。
        this.dropHelper();
        return;
      }
      // Worker の中の処理されない例外。その Worker の状態を信用できないので作り直す（設計書 6 章）。
      this.failAndRecreate(slot, current, 'crashed');
    } else if (slot.role === 'helper' && (this.pdf === null || slot.reopened)) {
      // 補助の Worker の、open を送る前か open を処理している間の error。補助は速くするためだけにあるので、外すだけにする。
      this.dropHelper();
    } else if (slot.role === 'main' && this.pdf === null) {
      // extract を送る前（PDF の取得中）の error。extract を呼ばれたらすぐ失敗させる。
      this.failedBeforeExtract = true;
      slot.worker.terminate();
    } else if (slot.reopened) {
      // 作り直した Worker が open を処理している間の error は、open の失敗として扱う。
      this.failOpenOf(slot);
    } else {
      // 抽出のあと、描く要求を待っている間の error。次の要求に備えて作り直す。
      this.recreate(slot);
    }
  }

  private onMessageError(slot: Slot): void {
    const current = slot.current;
    if (current?.type === 'extract') this.finishExtract(current, new ExtractError('parse'));
    else if (current?.type === 'render') this.finishRender(slot, current, new RenderError('render'));
  }

  private finishExtract(pending: ExtractPending, result: Extracted | ExtractError): void {
    if (this.main.current !== pending) return;
    this.main.current = null;
    this.clearTimer(pending.timer);
    if (result instanceof ExtractError) {
      pending.reject(result);
    } else {
      pending.resolve(result);
    }
    this.pump();
  }

  private finishRender(slot: Slot, pending: RenderPending, result: Blob | RenderError): void {
    if (slot.current !== pending) return;
    slot.current = null;
    this.clearTimer(pending.timer);
    if (result instanceof RenderError) pending.job.reject(result);
    else pending.job.resolve(result);
    this.pump();
  }

  /**
   * 補助の Worker に PDF の写しを open させる（ADR-0011）。
   * Worker 0 の抽出と並行して開くので、描き始めるまでに open と pdf.js の準備が終わる。
   * PDF が大きければ、PDF をもう 1 つ持たないよう、補助を止めて Worker 1 つで描く。
   */
  private openHelper(pdf: Uint8Array, resources: PdfjsResources): void {
    const slot = this.helper;
    if (slot === null) return;
    if (pdf.byteLength > MAX_PDF_BYTES_FOR_HELPER) {
      this.dropHelper();
      return;
    }
    this.open(slot, pdf, resources);
  }

  /** slot の Worker に PDF の写しを open させる。送れなければ open の失敗として扱う。 */
  private open(slot: Slot, pdf: Uint8Array, resources: PdfjsResources): void {
    const copy = pdf.slice().buffer;
    if (this.post(slot, { type: 'open', pdf: copy, resources }, [copy])) {
      slot.reopened = true;
    } else {
      this.failOpenOf(slot);
    }
  }

  /** slot の Worker が開き直せなかった。Worker 0 なら残りの図をすべて失敗にし、補助なら補助を外すだけにする。 */
  private failOpenOf(slot: Slot): void {
    if (slot.role === 'helper') this.dropHelper();
    else this.failOpen();
  }

  /** 補助の Worker を止めて外す。描いている途中の要求は、図を失敗にせず列の先頭に戻す（ADR-0011）。 */
  private dropHelper(): void {
    const slot = this.helper;
    if (slot === null) return;
    this.helper = null;
    slot.worker.terminate();
    const current = slot.current;
    slot.current = null;
    if (current?.type === 'render') {
      this.clearTimer(current.timer);
      this.queue.unshift(current.job);
    }
    this.pump();
  }

  /** Worker 0 の開き直しに失敗した。どの図も描けないので、すべての Worker を止めて PDF の元を手放す（設計書 6 章）。 */
  private failOpen(): void {
    if (this.openFailed) return;
    this.openFailed = true;
    this.pdf = null;
    const slots = this.slots();
    this.helper = null;
    for (const slot of slots) {
      slot.reopened = false;
      slot.worker.terminate();
      const current = slot.current;
      if (current?.type === 'render') this.finishRender(slot, current, new RenderError('unavailable'));
    }
    for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
    this.options.onUnavailable?.();
  }

  /**
   * 時間切れか error の図を失敗にし、その Worker を作り直す。
   * Worker 0 は、作り直してから失敗を返す（開き直しを送れなければ、その図も unavailable にする。設計書 6 章）。
   * 補助は、先に図を失敗にしてから作り直す。開き直しを送れずに補助を外すとき、時間切れの図を列に戻して描き直さないため。
   */
  private failAndRecreate(slot: Slot, pending: RenderPending, kind: 'timeout' | 'crashed'): void {
    if (slot.role === 'main') {
      this.recreate(slot);
      this.finishRender(slot, pending, new RenderError(kind));
      return;
    }
    if (slot.current !== pending) return;
    slot.current = null;
    this.clearTimer(pending.timer);
    pending.job.reject(new RenderError(kind));
    this.recreate(slot);
    this.pump();
  }

  /** slot の Worker を止めて作り直し、open で文書を開き直させる（設計書 6 章）。 */
  private recreate(slot: Slot): void {
    slot.worker.terminate();
    const pdf = this.pdf;
    const resources = this.resources;
    if (this.released || pdf === null || resources === null) return;
    this.spawn(slot);
    this.open(slot, pdf, resources);
  }

  private pump(): void {
    if (this.released || this.main.current?.type === 'extract') return;
    // 描けないあいだは、待っている要求をまとめて失敗させる（再帰せずにループで回す）。
    if (this.openFailed || this.pdf === null) {
      for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
      return;
    }
    // Worker 0 を先に使う。補助はまだ open を処理している途中かもしれないため。
    for (const slot of this.slots()) {
      if (this.queue.length === 0) return;
      if (slot.current !== null) continue;
      const inFlight = this.slots().filter((s) => s.current?.type === 'render').length;
      if (inFlight >= MAX_CONCURRENT_RENDERS) return;
      const job = this.queue.shift();
      if (job !== undefined) this.dispatch(slot, job);
    }
  }

  private dispatch(slot: Slot, job: RenderJob): void {
    const id = this.nextId;
    this.nextId += 1;
    const afterOpen = slot.reopened;
    const timeout = afterOpen
      ? (this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS)
      : (this.options.renderTimeoutMs ?? RENDER_TIMEOUT_MS);
    slot.reopened = false;
    const pending: RenderPending = { type: 'render', id, timer: undefined, job, afterOpen };
    slot.current = pending;
    pending.timer = this.setTimer(() => {
      if (slot.current !== pending) return;
      // 1 枚の図の時間切れで、残りの図を描けなくしないよう、その Worker を作り直す（設計書 6 章）。
      this.failAndRecreate(slot, pending, 'timeout');
    }, timeout);
    if (!this.post(slot, { type: 'renderRegion', requestId: id, ...job.request }, [])) {
      this.finishRender(slot, pending, new RenderError('render'));
    }
  }
}
