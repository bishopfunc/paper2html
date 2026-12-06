// viewer から抽出 Worker を呼ぶ（設計書 6 章「viewer と抽出 Worker」、7 章「描き方」）。
// Worker からの応答は shared/messages.ts で確かめ、形の違うものと、送った要求に合わないものは捨てる。
// renderRegions は Worker ごとに 1 つずつ送り、時間切れか Worker の error では、その Worker を作り直して open で開き直す。
// 待っている描画の要求のうち同じページのものは、1 つの renderRegions にまとめて送る（ADR-0024）。
// 描画の補助の Worker を 1 つ足し、抽出のあとは全体で同時に 2 件まで描く（ADR-0011）。
// ページごとの抽出に使った Worker も、抽出を終えたら止めずに描画に使い、同時に描く数をその分だけ増やす（ADR-0024）。
// 長い PDF では、ページの抽出を複数の Worker に分け、かたまりをページの順につなぐ（設計書 6 章「ページごとの抽出の並列」、ADR-0011）。

import type { Extracted } from '../shared/layout.ts';
import { LimitError } from '../shared/limit-error.ts';
import {
  EXTRACT_CHUNK_PAGES,
  EXTRACT_TIMEOUT_MS,
  EXTRACT_WORKER_OVERHEAD_BYTES,
  MAX_CONCURRENT_RENDERS,
  MAX_EXTRACT_WORKERS,
  MAX_PDF_BYTES_FOR_HELPER,
  MAX_REGIONS_PER_RENDER,
  MIN_PAGES_PER_WORKER,
  PARALLEL_EXTRACT_MEMORY_BYTES,
  PARALLEL_EXTRACT_THRESHOLD_PAGES,
  RENDER_TIMEOUT_MS,
} from '../shared/limits.ts';
import { addChunkTotals, mergeExtracted, type ChunkTotals } from '../shared/merge-extracted.ts';
import {
  parseWorkerResponse,
  type FailureKind,
  type PageRange,
  type PdfjsResources,
  type RectUnits,
  type RegionKind,
  type WorkerRequest,
  type WorkerResponse,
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

/** 描く対象と、範囲と画素数。kind と index は viewer の中で対象を見分けるためだけに使い、Worker には送らない。 */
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

/**
 * 機種から見た、ページごとの抽出に使う抽出 Worker の数の上限（Worker 0 を含む。ADR-0011）。
 * viewer のメインスレッドに 1 コアを残し、メモリーの少ない機種では 2 つまでにする。1 なら Worker 0 だけで抽出する。
 */
export function maxExtractWorkers(env: HelperEnvironment): number {
  let w = Math.min(MAX_EXTRACT_WORKERS, (env.hardwareConcurrency ?? 1) - 1);
  if (env.deviceMemory !== undefined && !(env.deviceMemory > 4)) w = Math.min(w, 2);
  return Math.max(1, w);
}

/**
 * PDF のバイト数から見た、ページごとの抽出に使う Worker の数の上限（ADR-0011）。
 * Worker ごとに PDF の写しを持つので、写しと Worker の分の合計が PARALLEL_EXTRACT_MEMORY_BYTES を超えない数にする。
 */
export function extractWorkersForBytes(pdfBytes: number): number {
  return Math.max(1, Math.floor(PARALLEL_EXTRACT_MEMORY_BYTES / (pdfBytes + EXTRACT_WORKER_OVERHEAD_BYTES)));
}

/**
 * 文書のページの数から見た、ページごとの抽出に使う Worker の数（ADR-0011）。
 * PARALLEL_EXTRACT_THRESHOLD_PAGES 以下なら 1（Worker 0 だけ）にし、多ければ 1 つあたり MIN_PAGES_PER_WORKER ページ以上にする。
 * Worker 0 の最初のかたまりがしきい値ぶんのページなので、しきい値ちょうどの文書には、ほかの Worker に頼むページが残らない。
 */
export function extractWorkersForPages(numPages: number, available: number): number {
  if (numPages <= PARALLEL_EXTRACT_THRESHOLD_PAGES) return 1;
  return Math.max(1, Math.min(available, Math.ceil(numPages / MIN_PAGES_PER_WORKER)));
}

export interface ExtractClientOptions {
  createWorker: () => Worker;
  /** extract と、作り直した Worker への最初の renderRegions の制限時間（ミリ秒）。 */
  timeoutMs?: number;
  /** renderRegions の制限時間（1 回、ミリ秒）。 */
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
  /**
   * ページごとの抽出に使う抽出 Worker の数の上限（Worker 0 と描画の補助を含む。maxExtractWorkers。ADR-0011）。
   * 2 以上なら、足りない分の Worker を Worker 0 と一緒に起動しておき、extract では load で開かせてページの数を聞き、
   * ページの数が PARALLEL_EXTRACT_THRESHOLD_PAGES より多ければページを分けて抽出する。渡さないか 1 以下なら、extract を Worker 0 に送る。
   */
  extractWorkers?: number;
}

/** ページごとの抽出の状態（設計書 6 章「ページごとの抽出の並列」）。 */
interface ParallelExtract {
  timer: unknown;
  onProgress: ((done: number, total: number) => void) | undefined;
  resolve: (data: Extracted) => void;
  reject: (e: ExtractError) => void;
  /** かたまりを頼んでよい Worker（Worker 0、描画の補助、抽出だけの Worker の順）。load を処理している途中のものを含む。 */
  pool: Slot[];
  /** load に loaded を返した Worker。 */
  ready: Set<Slot>;
  /** Worker 0 の loaded で分かった文書のページの数。 */
  numPages: number | null;
  /** 次に頼むページの番号。 */
  next: number;
  /** 頼んだ Worker を外したために、頼み直すページの範囲。 */
  retry: PageRange[];
  /** 受け取ったかたまり（キーは範囲の start）。 */
  chunks: Map<number, Extracted>;
  /** 抽出を終えたページの数。 */
  done: number;
  /** 受け取ったかたまりの合計の数。受け取るたびに全体の上限と比べる。 */
  totals: ChunkTotals;
  /** かたまりの失敗（要求の ID のある failed）。1 つでもあれば、新しく頼まず、頼んだ分を待ってから全体を失敗にする。 */
  failures: { start: number; error: ExtractError }[];
}

interface ExtractPending {
  type: 'extract';
  timer: unknown;
  onProgress: ((done: number, total: number) => void) | undefined;
  resolve: (data: Extracted) => void;
  reject: (e: ExtractError) => void;
}

/** load を送り、loaded を待っている。 */
interface LoadPending {
  type: 'load';
}

/** extractPages を送り、pagesExtracted を待っている。 */
interface PagesPending {
  type: 'pages';
  id: number;
  range: PageRange;
  /** Worker 0 に load と一緒に送った最初のかたまりで、まだ loaded を受け取っていないか。 */
  loading: boolean;
  /** Worker の progress で分かった、処理し終えたページの数（文書の先頭から数える）。まだ届いていなければ range.start。 */
  progress: number;
  /**
   * limitPages を送り、pagesLimited を待っているなら、その理由（ADR-0022）。
   * share は Worker 0 を取り分まで縮めるため、steal は手の空いた Worker が残りを引き取るため。
   */
  limiting: 'share' | 'steal' | null;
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
  /** 1 つの renderRegions にまとめた、同じページの要求（送った regions と同じ順）。 */
  jobs: RenderJob[];
  /** open か load で開いた Worker への最初の要求か。補助の Worker では、この要求の間の error を開く処理の失敗とみなす。 */
  afterOpen: boolean;
}

/** Worker 1 つ分の状態。作り直しの規則は Worker ごとに当てる（設計書 6 章、ADR-0011）。 */
interface Slot {
  /**
   * main は extract をした Worker、helper は描画の補助の Worker、extra はページごとの抽出にだけ使う Worker
   * （抽出を終えたら止める）。
   */
  role: 'main' | 'helper' | 'extra';
  worker: Worker;
  current: ExtractPending | RenderPending | LoadPending | PagesPending | null;
  /** open を送ったあと、まだ最初の renderRegions を送っていないか（open の時間を含めて長い制限時間を当てる）。 */
  reopened: boolean;
  /**
   * open か load を送ったあと、まだ最初の renderRegions を送っていないか（設計書 6 章「描画の補助の Worker」）。
   * 補助では、その要求の間の error を開く処理の失敗とみなして外す。load は loaded を受け取ってから描く要求を送るので、
   * 制限時間は reopened で分け、load では長くしない。
   */
  fresh: boolean;
}

/** 抽出 Worker を持ち、extract と renderRegions を送る。抽出のあとは、描画の補助の Worker を 1 つ足しうる。 */
export class ExtractClient {
  private readonly options: ExtractClientOptions;
  private readonly main: Slot;
  private helper: Slot | null = null;
  /** ページごとの抽出にだけ使う Worker（ADR-0011）。抽出を終えたら、抽出を終えて手の空いたものを renderExtras に移し、ほかは止める。 */
  private extras: Slot[] = [];
  /**
   * ページごとの抽出に使ったあと、描画に使う Worker（ADR-0024）。文書を開いてフォントも読み込んであるので、すぐ描ける。
   * 描画の補助と同じく速くするためだけにあるので、失敗したら作り直さずに外す。
   */
  private renderExtras: Slot[] = [];
  private parallel: ParallelExtract | null = null;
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
    const main: Slot = { role: 'main', worker: undefined as unknown as Worker, current: null, reopened: false, fresh: false };
    this.main = main;
    this.spawn(main);
    // 補助の Worker も、スクリプトと pdf.js の読み込みを PDF の取得の間に済ませるため、ここで起動する（ADR-0011）。
    // 新しく起動した Worker は、読み込みと最初のフォントの読み込みに 100 ms 以上かかり、抽出のあとに起動すると描き始めに間に合わなかった。
    if (options.renderHelper === true) {
      const helper: Slot = { role: 'helper', worker: undefined as unknown as Worker, current: null, reopened: false, fresh: false };
      this.helper = helper;
      this.spawn(helper);
    }
    // ページごとの抽出に使う Worker も、同じ理由でここで起動する。ページの数は PDF を開くまで分からないので、
    // 短い PDF でも起動し、ページの数が分かった時点で止める（ADR-0011）。
    const want = options.extractWorkers ?? 1;
    if (want >= 2) {
      const count = Math.max(0, want - 1 - (this.helper === null ? 0 : 1));
      for (let i = 0; i < count; i += 1) {
        const extra: Slot = { role: 'extra', worker: undefined as unknown as Worker, current: null, reopened: false, fresh: false };
        this.extras.push(extra);
        this.spawn(extra);
      }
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
    if ((this.options.extractWorkers ?? 1) >= 2) return this.extractParallel(pdf, onProgress);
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

  /** ページの一部を描く。renderRegions に 1 つだけ渡したときと同じ。 */
  renderRegion(request: RegionRequest): Promise<Blob> {
    const [result] = this.renderRegions([request]);
    return result ?? Promise.reject(new RenderError('unavailable'));
  }

  /**
   * ページの一部をいくつか描き、要求ごとの結果を渡した順に返す。
   * 手の空いた Worker に、全体で同時に MAX_CONCURRENT_RENDERS 件まで送る（設計書 6 章、ADR-0011、ADR-0024）。
   * 同じページの要求は 1 つの renderRegions にまとめて送るので、同時に近づいた対象はまとめて渡す（ADR-0024）。
   */
  renderRegions(requests: readonly RegionRequest[]): Promise<Blob>[] {
    const results = requests.map(
      (request) =>
        new Promise<Blob>((resolve, reject) => {
          if (this.released) {
            reject(new RenderError('unavailable'));
            return;
          }
          this.queue.push({ request, resolve, reject });
        }),
    );
    this.pump();
    return results;
  }

  /** 開き直しに失敗したか、release したあとで、どの図ももう描けないか。 */
  isUnavailable(): boolean {
    return this.openFailed || this.released;
  }

  /**
   * 描画の補助の Worker と、描画に使う抽出だけの Worker を止め、Worker 1 つで描く（描く対象が 1 つ以下で、補助が要らないとき。ADR-0011）。
   * 補助が描いている途中の要求は、列に戻して Worker 0 で描き直す。
   */
  stopHelper(): void {
    this.dropHelper();
    for (const slot of [...this.renderExtras]) this.dropRenderExtra(slot);
  }

  /** すべての Worker を止め、PDF の元を手放す（描いていない図と画像にする数式がなくなったとき、タブを閉じるとき）。 */
  release(): void {
    if (this.released) return;
    this.released = true;
    this.pdf = null;
    const slots = this.slots();
    this.helper = null;
    this.renderExtras = [];
    this.finishParallel(new ExtractError('parse'));
    this.stopExtras();
    for (const slot of slots) {
      slot.worker.terminate();
      const current = slot.current;
      if (current?.type === 'render') this.finishRender(slot, current, new RenderError('unavailable'));
      if (current?.type === 'extract') this.finishExtract(current, new ExtractError('parse'));
    }
    for (const job of this.queue.splice(0)) job.reject(new RenderError('unavailable'));
  }

  /** 描画に使う Worker。Worker 0 を先に使う。 */
  private slots(): Slot[] {
    return [this.main, ...(this.helper === null ? [] : [this.helper]), ...this.renderExtras];
  }

  private isLive(slot: Slot): boolean {
    return slot === this.main || slot === this.helper || this.extras.includes(slot) || this.renderExtras.includes(slot);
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
    const pending = new Map<number, number>(current?.type === 'render' ? [[current.id, current.jobs.length]] : []);
    const pagesPending = new Map<number, PageRange>(current?.type === 'pages' ? [[current.id, current.range]] : []);
    const message = parseWorkerResponse(data, pending, pagesPending);
    if (message === null) return;
    if (current?.type === 'load' || current?.type === 'pages') {
      this.onParallelMessage(slot, current, message);
      return;
    }
    switch (message.type) {
      case 'loaded':
      case 'pagesExtracted':
      case 'pagesLimited':
        // 抽出を終えたあとに届いたもの。
        return;
      case 'extracted':
        if (current?.type === 'extract') this.finishExtract(current, message.data);
        return;
      case 'progress':
        // 抽出を待っている間だけ伝える。抽出のあと（描画の間など）に届いたものは捨てる。
        if (current?.type === 'extract') current.onProgress?.(message.done, message.total);
        return;
      case 'regionsRendered':
        // parseWorkerResponse が、要求の ID がこの Worker の待っている要求と合い、blobs の数が要求の数と同じことを確かめている。
        if (current?.type === 'render') this.finishRender(slot, current, message.blobs);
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
    if (this.parallel !== null && (this.parallel.pool.includes(slot) || current?.type === 'load')) {
      this.onParallelError(slot);
      return;
    }
    if (current?.type === 'load') {
      // 抽出を終えたあとも load を処理している描画の補助。open を処理している間と同じく外す。
      this.dropHelper();
      return;
    }
    if (this.renderExtras.includes(slot)) {
      // 描画に使う抽出だけの Worker の error。その要求の図は Worker 0 と同じく失敗にし、作り直さずに外す（ADR-0024）。
      if (current?.type === 'render') this.failAndRecreate(slot, current, 'crashed');
      else this.dropRenderExtra(slot);
      return;
    }
    if (current?.type === 'extract') {
      this.finishExtract(current, new ExtractError('parse'));
    } else if (current?.type === 'render') {
      if (slot.role === 'helper' && current.afterOpen) {
        // 補助の Worker は open に応答を返さないので、最初の要求の間の error は open の失敗と区別できない。
        // load で開いた補助も、ページごとの抽出のあとの最初の描画で同じ規則にする（設計書 6 章「描画の補助の Worker」）。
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
    if (this.parallel !== null && (current?.type === 'load' || current?.type === 'pages')) {
      this.onParallelError(slot);
      return;
    }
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

  /** まとめた要求の結果を返す。blobs の null は、その範囲だけを描けなかった（render の失敗）。 */
  private finishRender(slot: Slot, pending: RenderPending, result: (Blob | null)[] | RenderError): void {
    if (slot.current !== pending) return;
    slot.current = null;
    this.clearTimer(pending.timer);
    settleJobs(pending.jobs, result);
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
      slot.fresh = true;
    } else {
      this.failOpenOf(slot);
    }
  }

  /** slot の Worker が開き直せなかった。Worker 0 なら残りの図をすべて失敗にし、補助と抽出だけの Worker なら外すだけにする。 */
  private failOpenOf(slot: Slot): void {
    if (slot.role === 'helper') this.dropHelper();
    else if (this.renderExtras.includes(slot)) this.dropRenderExtra(slot);
    else this.failOpen();
  }

  /** 描画に使う抽出だけの Worker を止めて外す。描いている途中の要求は、図を失敗にせず列の先頭に戻す（ADR-0024）。 */
  private dropRenderExtra(slot: Slot): void {
    if (!this.renderExtras.includes(slot)) return;
    this.renderExtras = this.renderExtras.filter((s) => s !== slot);
    slot.worker.terminate();
    const current = slot.current;
    slot.current = null;
    if (current?.type === 'render') {
      this.clearTimer(current.timer);
      this.queue.unshift(...current.jobs);
    }
    this.pump();
  }

  /** 補助の Worker を止めて外す。描いている途中の要求は、図を失敗にせず列の先頭に戻す（ADR-0011）。 */
  private dropHelper(): void {
    const slot = this.helper;
    if (slot === null) return;
    this.helper = null;
    this.leavePool(slot);
    slot.worker.terminate();
    const current = slot.current;
    slot.current = null;
    if (current?.type === 'render') {
      this.clearTimer(current.timer);
      this.queue.unshift(...current.jobs);
    }
    this.pump();
    this.dispatchPages();
  }

  /** Worker 0 の開き直しに失敗した。どの図も描けないので、すべての Worker を止めて PDF の元を手放す（設計書 6 章）。 */
  private failOpen(): void {
    if (this.openFailed) return;
    this.openFailed = true;
    this.pdf = null;
    const slots = this.slots();
    this.helper = null;
    this.renderExtras = [];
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
    if (this.renderExtras.includes(slot)) {
      // 抽出だけの Worker は作り直さずに外す。図は失敗にしてから外し、列に戻して描き直さない。
      if (slot.current !== pending) return;
      slot.current = null;
      this.clearTimer(pending.timer);
      settleJobs(pending.jobs, new RenderError(kind));
      this.dropRenderExtra(slot);
      return;
    }
    if (slot.role === 'main') {
      this.recreate(slot);
      this.finishRender(slot, pending, new RenderError(kind));
      return;
    }
    if (slot.current !== pending) return;
    slot.current = null;
    this.clearTimer(pending.timer);
    settleJobs(pending.jobs, new RenderError(kind));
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

  /**
   * ページごとの抽出（設計書 6 章「ページごとの抽出の並列」、ADR-0011）。
   * 使う Worker に PDF の写しを load で送り、Worker 0 の loaded でページの数を知ってから、使う Worker の数を決める。
   * ページは番号の小さいものから EXTRACT_CHUNK_PAGES ずつ、手の空いた Worker に頼む。
   * 割り振りを先に決めないのは、図の多いページなどで、Worker ごとの時間が偏るため。
   */
  private extractParallel(
    pdf: Uint8Array,
    onProgress: ((done: number, total: number) => void) | undefined,
  ): Promise<Extracted> {
    return new Promise<Extracted>((resolve, reject) => {
      // PDF が大きければ、写しを持つ Worker の数を減らす。描画の補助は、これまでどおり PDF の大きさでも止める。
      if (this.helper !== null && pdf.byteLength > MAX_PDF_BYTES_FOR_HELPER) this.dropHelper();
      const candidates = [this.main, ...(this.helper === null ? [] : [this.helper]), ...this.extras];
      const pool = candidates.slice(0, Math.min(this.options.extractWorkers ?? 1, extractWorkersForBytes(pdf.byteLength)));
      for (const extra of this.extras.filter((e) => !pool.includes(e))) this.stopExtra(extra);
      const state: ParallelExtract = {
        timer: undefined,
        onProgress,
        resolve,
        reject,
        pool,
        ready: new Set(),
        numPages: null,
        next: 0,
        retry: [],
        chunks: new Map(),
        done: 0,
        totals: { pages: 0, glyphs: 0, rules: 0, paths: 0, images: 0 },
        failures: [],
      };
      this.parallel = state;
      state.timer = this.setTimer(() => {
        if (this.parallel !== state) return;
        // 応答を返さなくなった Worker を止める（設計書 6 章：圧縮爆弾や重い path への備え）。全体の締め切りなので、使う Worker をすべて止める。
        for (const slot of state.pool) slot.worker.terminate();
        this.finishParallel(new ExtractError('timeout'));
      }, this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS);
      // 抽出だけの Worker には、ページの数が分かってから load を送る（planPages）。短い PDF で、Worker 0 の抽出と
      // CPU を取り合わないため。描画の補助は、描画のためにどのみち開くので、ここで送る。
      for (const slot of pool.filter((s) => s.role !== 'extra')) this.sendLoad(state, slot);
      // Worker 0 には、loaded を待たずに先頭の PARALLEL_EXTRACT_THRESHOLD_PAGES ページを頼む（Worker は文書のページの数で頭打ちにする）。
      // loaded を待ってから頼むと、その往復の間 viewer のメインスレッドの手が空くのを待ち、短い PDF で遅くなったため（2026-12-05 の実測）。
      // しきい値以下の PDF では、これが全ページを 1 回で頼むことになり、逐次の抽出と同じ結果になる。
      if (this.parallel === state && this.main.current?.type === 'load') {
        const id = this.nextId;
        this.nextId += 1;
        const range = { start: 0, end: PARALLEL_EXTRACT_THRESHOLD_PAGES };
        this.main.current = { type: 'pages', id, range, loading: true, progress: range.start, limiting: null };
        if (!this.post(this.main, { type: 'extractPages', requestId: id, ...range }, [])) {
          this.finishParallel(new ExtractError('parse'));
        }
      }
    });
  }

  /** slot に PDF の写しを load で送る。送れなければ、Worker 0 なら抽出の失敗にし、ほかは外す。 */
  private sendLoad(state: ParallelExtract, slot: Slot): void {
    const pdf = this.pdf;
    const resources = this.resources;
    if (this.parallel !== state || pdf === null || resources === null) return;
    const copy = pdf.slice().buffer;
    if (this.post(slot, { type: 'load', pdf: copy, resources }, [copy])) {
      slot.current = { type: 'load' };
      slot.fresh = true;
    } else if (slot === this.main) {
      this.finishParallel(new ExtractError('parse'));
    } else {
      this.leaveExtraction(slot);
    }
  }

  private onParallelMessage(slot: Slot, current: LoadPending | PagesPending, message: WorkerResponse): void {
    const state = this.parallel;
    if (state === null) {
      // 抽出を終えたあとに、描画の補助が load を処理し終えた。ここから描画に使う。
      if (current.type === 'load' && message.type === 'loaded') {
        slot.current = null;
        this.pump();
      } else if (current.type === 'load' && message.type === 'failed' && message.requestId === undefined) {
        this.leaveExtraction(slot);
      }
      return;
    }
    switch (message.type) {
      case 'loaded':
        if (current.type === 'load') {
          slot.current = null;
        } else if (current.loading) {
          // Worker 0 の最初のかたまりを、文書のページの数で頭打ちにする（Worker と同じ規則）。
          current.loading = false;
          current.range = { start: 0, end: Math.min(current.range.end, message.numPages) };
        } else {
          return;
        }
        state.ready.add(slot);
        if (slot === this.main) this.planPages(state, message.numPages);
        this.dispatchPages();
        return;
      case 'progress':
        // 残りのページを引き取るときの見積もりに使う（stealPages）。
        if (current.type === 'pages' && message.done > current.range.start && message.done <= current.range.end) {
          current.progress = message.done;
        }
        // 全ページを 1 回で頼んだときだけ、Worker が送るページごとの進み具合を伝える。分けたときは、かたまりの数で数える。
        if (
          current.type === 'pages' &&
          state.numPages !== null &&
          current.range.start === 0 &&
          current.range.end >= state.numPages
        ) {
          state.onProgress?.(message.done, message.total);
        }
        return;
      case 'pagesLimited':
        // parseWorkerResponse が、縮めた終わりが頼んだ範囲の中にあることを確かめている。
        if (current.type !== 'pages' || current.limiting === null) return;
        current.limiting = null;
        if (message.end < current.range.end) {
          // 縮めて空いたページを、EXTRACT_CHUNK_PAGES ずつ、手の空いた Worker に頼む。
          for (let start = message.end; start < current.range.end; start += EXTRACT_CHUNK_PAGES) {
            state.retry.push({ start, end: Math.min(current.range.end, start + EXTRACT_CHUNK_PAGES) });
          }
          current.range = { start: current.range.start, end: message.end };
        }
        this.dispatchPages();
        return;
      case 'pagesExtracted':
        if (current.type !== 'pages') return;
        slot.current = null;
        if (state.failures.length > 0) {
          // 失敗が決まった後のかたまりはつながないので、持たずに捨て、頼んだ残りを待つ。
          this.dispatchPages();
          return;
        }
        {
          // 合計が全体の上限を超えたら、全ページを待たずに新しく頼むのをやめ、受け取ったかたまりを手放す。
          // かたまりごとには上限の内でも、合計が上限を超える PDF で、結果をため続けてタブのメモリーを使い切らないため
          // （docs/dev/security.md「上限」、Codex のレビュー、PR #29、2026-12-06）。
          const over = addChunkTotals(state.totals, message.data);
          if (over !== null) {
            state.chunks.clear();
            state.failures.push({ start: current.range.start, error: new ExtractError('limit', over.item, over.limit) });
            this.dispatchPages();
            return;
          }
        }
        state.chunks.set(current.range.start, message.data);
        state.done += current.range.end - current.range.start;
        if (state.numPages !== null) state.onProgress?.(state.done, state.numPages);
        this.dispatchPages();
        return;
      case 'failed':
        if (current.type === 'pages' && message.requestId !== undefined && !current.loading) {
          slot.current = null;
          state.failures.push({
            start: current.range.start,
            error: new ExtractError(message.kind, message.limitItem, message.limit),
          });
          this.dispatchPages();
        } else if ((current.type === 'load' || current.loading) && message.requestId === undefined) {
          // Worker 0 が開けなければ、抽出の失敗（パスワード、解析、ページ数の上限）にする。
          // ほかの Worker は速くするためだけにあるので、外して残りの Worker で続ける。
          if (slot === this.main) {
            this.finishParallel(new ExtractError(message.kind, message.limitItem, message.limit));
          } else {
            this.leaveExtraction(slot);
          }
        }
        return;
      default:
        return;
    }
  }

  /** ページごとの抽出の間の error と messageerror。 */
  private onParallelError(slot: Slot): void {
    const current = slot.current;
    if (slot !== this.main && current?.type !== 'pages') {
      // load を処理している間か、手の空いている間の、Worker 0 でない Worker の error。外して残りの Worker で続ける。
      this.leaveExtraction(slot);
      return;
    }
    // Worker 0 の error と、かたまりを処理している間の error は、Worker の中の処理されない例外なので、全体を失敗にする。
    this.finishParallel(new ExtractError('parse'));
  }

  /** Worker 0 の loaded で分かったページの数から、使う Worker の数とかたまりの大きさを決める。 */
  private planPages(state: ParallelExtract, numPages: number): void {
    state.numPages = numPages;
    if (numPages === 0) {
      // 逐次の抽出と同じく、ページのない受け渡しの型にする（コアが 13 章の失敗にする）。
      this.finishParallel(mergeExtracted([]));
      return;
    }
    // 先頭の PARALLEL_EXTRACT_THRESHOLD_PAGES ページは、Worker 0 に頼んである。しきい値以下の文書は残りがなく、Worker 0 だけで抽出する。
    state.next = Math.min(PARALLEL_EXTRACT_THRESHOLD_PAGES, numPages);
    const count = extractWorkersForPages(numPages, state.pool.length);
    for (const slot of state.pool.slice(count)) this.leaveExtraction(slot, false);
    for (const slot of state.pool.filter((s) => s.role === 'extra')) this.sendLoad(state, slot);
    // 分けるなら、Worker 0 の最初のかたまりを、ページの数を Worker の数で割った取り分まで縮める（ADR-0022）。
    // 先頭のしきい値ぶんを Worker 0 だけが受け持つと、図の多いページが前半にある文書で、ほかの Worker の手が空くため。
    const main = this.main.current;
    if (count > 1 && main?.type === 'pages') {
      const share = Math.ceil(numPages / count);
      if (share < main.range.end) this.limitPages(this.main, main, share, 'share');
    }
  }

  /**
   * slot をページごとの抽出から外す。抽出だけの Worker は止め、描画の補助は、load を処理し終えれば描画に使うので残す。
   * @param failed load の失敗か error で外すか。描画の補助は、失敗なら止める。
   */
  private leaveExtraction(slot: Slot, failed = true): void {
    if (slot.role === 'extra') this.stopExtra(slot);
    else if (slot.role === 'helper' && failed) this.dropHelper();
    else this.leavePool(slot);
    this.dispatchPages();
  }

  /** slot をページごとの抽出の Worker から外す。頼んでいたかたまりは、ほかの Worker に頼み直す。 */
  private leavePool(slot: Slot): void {
    const state = this.parallel;
    if (state === null || !state.pool.includes(slot)) return;
    state.pool = state.pool.filter((s) => s !== slot);
    state.ready.delete(slot);
    if (slot.current?.type === 'pages') {
      state.retry.push(slot.current.range);
      slot.current = null;
    }
  }

  /** 抽出だけの Worker を止めて外す。 */
  private stopExtra(slot: Slot): void {
    this.leavePool(slot);
    slot.worker.terminate();
    slot.current = null;
    this.extras = this.extras.filter((s) => s !== slot);
  }

  private stopExtras(): void {
    for (const slot of [...this.extras]) this.stopExtra(slot);
  }

  /** 手の空いた Worker にかたまりを頼み、すべてのかたまりがそろうか、失敗した分を待ち終えたら、抽出を終える。 */
  private dispatchPages(): void {
    const state = this.parallel;
    if (state === null || state.numPages === null) return;
    const numPages = state.numPages;
    if (state.failures.length === 0) {
      for (const slot of state.pool) {
        if (!state.ready.has(slot) || slot.current !== null) continue;
        const range = state.retry.shift() ?? this.nextRange(state, numPages);
        if (range === null) break;
        const id = this.nextId;
        this.nextId += 1;
        slot.current = { type: 'pages', id, range, loading: false, progress: range.start, limiting: null };
        if (!this.post(slot, { type: 'extractPages', requestId: id, start: range.start, end: range.end }, [])) {
          this.finishParallel(new ExtractError('parse'));
          return;
        }
      }
      // 頼むページが残っていないのに手の空いた Worker があれば、処理中の Worker の残りを引き取る（ADR-0022）。
      // 引き取りを待っている数を引き、手の空いた Worker 1 つに 1 回だけ頼む。Worker 0 を取り分まで縮める要求は、
      // 手の空いた Worker のためのものではないので数えない（数えると、その応答を待つ間、ほかの Worker から引き取れない）。
      const idle = state.pool.filter((s) => state.ready.has(s) && s.current === null).length;
      const limiting = state.pool.filter((s) => s.current?.type === 'pages' && s.current.limiting === 'steal').length;
      for (let wanted = idle - limiting; wanted > 0 && this.stealPages(); wanted -= 1);
    }
    if (state.pool.some((s) => s.current?.type === 'pages')) return;
    if (state.failures.length > 0) {
      this.finishParallel(this.chooseFailure(state));
      return;
    }
    if (state.done < numPages) {
      // まだ頼んでいないページがあるのに、頼める Worker が残っていない（Worker 0 は外さないので、起きない見込み）。
      if (!state.pool.some((s) => state.ready.has(s) || s.current?.type === 'load')) {
        this.finishParallel(new ExtractError('parse'));
      }
      return;
    }
    const chunks = [...state.chunks.entries()].sort((a, b) => a[0] - b[0]).map(([, c]) => c);
    if (chunks.length === 1 && chunks[0] !== undefined) {
      this.finishParallel(chunks[0]);
      return;
    }
    try {
      this.finishParallel(mergeExtracted(chunks));
    } catch (e) {
      this.finishParallel(e instanceof LimitError ? new ExtractError('limit', e.item, e.limit) : new ExtractError('parse'));
    }
  }

  /**
   * 処理中の Worker のうち、まだ始めていないページがいちばん多いものに、終わりを縮める limitPages を送る（ADR-0022）。
   * 始めていないページは、progress の次の 1 ページを処理中と見なして数え、2 ページ以上あるときだけ、後ろ半分を引き取る。
   * 縮めて空いたページは、pagesLimited を受け取ってから頼む（Worker が先へ進んでいれば、縮める幅は小さくなる）。
   * @returns limitPages を送ったか。
   */
  private stealPages(): boolean {
    const state = this.parallel;
    if (state === null) return false;
    let victim: { slot: Slot; current: PagesPending; left: number } | null = null;
    for (const slot of state.pool) {
      const current = slot.current;
      if (current?.type !== 'pages' || current.loading || current.limiting !== null) continue;
      const left = current.range.end - (Math.max(current.progress, current.range.start) + 1);
      if (left >= 2 && (victim === null || left > victim.left)) victim = { slot, current, left };
    }
    if (victim === null) return false;
    return this.limitPages(victim.slot, victim.current, victim.current.range.end - Math.floor(victim.left / 2), 'steal');
  }

  /** 処理中のかたまりの終わりを end まで縮める limitPages を送る。送れなければ縮めず、そのかたまりの pagesExtracted を待つ。 */
  private limitPages(slot: Slot, current: PagesPending, end: number, reason: 'share' | 'steal'): boolean {
    current.limiting = reason;
    if (!this.post(slot, { type: 'limitPages', requestId: current.id, end }, [])) {
      current.limiting = null;
      return false;
    }
    return true;
  }

  private nextRange(state: ParallelExtract, numPages: number): PageRange | null {
    if (state.next >= numPages) return null;
    const range = { start: state.next, end: Math.min(numPages, state.next + EXTRACT_CHUNK_PAGES) };
    state.next = range.end;
    return range;
  }

  /**
   * かたまりが失敗したときに報告する失敗を決める（設計書 6 章「ページごとの抽出の並列」）。
   * 逐次の抽出に近づけるため、ページの番号のいちばん小さい失敗を選ぶ。
   * ただし、その手前のかたまりをつなぐと全体の上限を超えるなら、その上限の失敗にする（逐次なら先にそこで止まるため）。
   */
  private chooseFailure(state: ParallelExtract): ExtractError {
    const first = state.failures.reduce((a, b) => (b.start < a.start ? b : a));
    const before = [...state.chunks.entries()]
      .filter(([start]) => start < first.start)
      .sort((a, b) => a[0] - b[0])
      .map(([, c]) => c);
    try {
      mergeExtracted(before);
    } catch (e) {
      if (e instanceof LimitError) return new ExtractError('limit', e.item, e.limit);
    }
    return first.error;
  }

  /**
   * ページごとの抽出を終える。描画の補助と Worker 0 は描画に使う。
   * 抽出だけの Worker は、抽出に成功したときは、文書を開き終えて手の空いたものを描画に使い、ほかは止める（ADR-0024）。
   * 新しく起動した Worker は、フォントを読み込み直すので最初の描画が遅い（2026-12-07 の実測で、同じページが 62 ms から 216 ms になった）。
   * 抽出に使った Worker なら、文書とフォントを読み込んであるので、すぐ描ける。
   */
  private finishParallel(result: Extracted | ExtractError): void {
    const state = this.parallel;
    if (state === null) return;
    this.parallel = null;
    this.clearTimer(state.timer);
    const keep =
      result instanceof ExtractError || this.released ? [] : this.extras.filter((s) => state.ready.has(s) && s.current === null);
    for (const slot of this.extras.filter((s) => !keep.includes(s))) this.stopExtra(slot);
    this.extras = [];
    for (const slot of keep) slot.fresh = false;
    this.renderExtras = keep;
    if (this.main.current?.type === 'load' || this.main.current?.type === 'pages') this.main.current = null;
    const helper = this.helper;
    if (helper !== null && helper.current?.type === 'pages') {
      // かたまりの応答を待たずに終えた（失敗）。描画に使う前に、ほかの応答と取り違えないよう作り直す。
      helper.current = null;
      this.recreate(helper);
    }
    if (result instanceof ExtractError) {
      state.reject(result);
    } else {
      state.resolve(result);
    }
    this.pump();
  }

  private pump(): void {
    if (this.released || this.main.current?.type === 'extract' || this.parallel !== null) return;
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
      const jobs = this.takeSamePage();
      if (jobs.length > 0) this.dispatch(slot, jobs);
    }
  }

  /**
   * 列の先頭の要求と、列の中の同じページの要求を、MAX_REGIONS_PER_RENDER 件まで取り出す（ADR-0024）。
   * 同じページをまとめて 1 回描けば、ページの描画の命令の読み込みと実行が 1 回で済むためである。
   */
  private takeSamePage(): RenderJob[] {
    const first = this.queue[0];
    if (first === undefined) return [];
    const taken: RenderJob[] = [];
    const rest: RenderJob[] = [];
    for (const job of this.queue) {
      if (job.request.page === first.request.page && taken.length < MAX_REGIONS_PER_RENDER) taken.push(job);
      else rest.push(job);
    }
    this.queue.splice(0, this.queue.length, ...rest);
    return taken;
  }

  private dispatch(slot: Slot, jobs: RenderJob[]): void {
    const id = this.nextId;
    this.nextId += 1;
    const afterOpen = slot.fresh;
    const timeout = slot.reopened
      ? (this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS)
      : (this.options.renderTimeoutMs ?? RENDER_TIMEOUT_MS);
    slot.reopened = false;
    slot.fresh = false;
    const pending: RenderPending = { type: 'render', id, timer: undefined, jobs, afterOpen };
    slot.current = pending;
    pending.timer = this.setTimer(() => {
      if (slot.current !== pending) return;
      // 1 ページの図の時間切れで、残りの図を描けなくしないよう、その Worker を作り直す（設計書 6 章）。
      this.failAndRecreate(slot, pending, 'timeout');
    }, timeout);
    const page = jobs[0]?.request.page ?? 0;
    const regions = jobs.map(({ request }) => ({ rect: request.rect, width: request.width, height: request.height }));
    if (!this.post(slot, { type: 'renderRegions', requestId: id, page, regions }, [])) {
      this.finishRender(slot, pending, new RenderError('render'));
    }
  }
}

/** まとめた要求に結果を返す。失敗なら全部を、blobs の null はその要求だけを失敗にする。 */
function settleJobs(jobs: readonly RenderJob[], result: (Blob | null)[] | RenderError): void {
  jobs.forEach((job, i) => {
    if (result instanceof RenderError) {
      job.reject(result);
      return;
    }
    const blob = result[i];
    if (blob === undefined || blob === null) job.reject(new RenderError('render'));
    else job.resolve(blob);
  });
}
