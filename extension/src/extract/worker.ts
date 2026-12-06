// 抽出 Worker の入口。viewer からのメッセージを確かめ、pdf.js で PDF を開いて受け渡しの型を返し、
// 頼まれた図の範囲を描く（設計書 3 章、6 章「viewer と抽出 Worker」、7 章「描き方」）。
// 長い PDF では、load で開いて extractPages で頼まれたページの範囲ずつ返す（6 章「ページごとの抽出の並列」、ADR-0011）。
//
// pdf.js の設定は設計書 5 章「pdf.js の設定」に従う。
// pdfjs-dist 6.5.438 は、Worker の中では自分の Worker を作れず（window.location を参照して例外になる）、
// workerSrc の pdf.worker.mjs をこの Worker に読み込んで同じ Worker の中で解析する（fake worker。15 章 U11）。
// そのため workerSrc は指定し、useWorkerFetch は true にする。
// pdf.worker.mjs は読み込まれると、この Worker の self に `ready` のメッセージを送る。
// viewer は type のないメッセージとして捨てる（shared/messages.ts の parseWorkerResponse）。

import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from 'pdfjs-dist';
import { MAX_IMAGE_PIXELS, MAX_PAGES } from '../shared/limits.ts';
import {
  parseWorkerRequest,
  type ExtractPagesRequest,
  type FailedResponse,
  type PdfjsResources,
  type RenderRegionRequest,
  type WorkerResponse,
} from '../shared/messages.ts';
import { NoFilterFactory, OffscreenCanvasFactory } from './canvas.ts';
import { extractDocument, extractPages, limitEnd, newExtractCache, type ExtractCache, type PagesControl } from './extract.ts';
import { LimitError, transferables } from './pack.ts';
import { renderRegion } from './render.ts';

declare const self: DedicatedWorkerGlobalScope;

/** 開いている文書。open と extract が差し替え、renderRegion はこれを待ってから描く。 */
let current: Promise<PDFDocumentProxy> | null = null;
/** 開いている文書で、かたまりをまたいで持つフォントと画像の画素数（extract.ts の ExtractCache）。文書を開き直したら作り直す。 */
let cache: ExtractCache = newExtractCache();
/** renderRegion と extractPages を 1 つずつ処理するための列（前の処理を待ってから次を始める）。 */
let queue: Promise<void> = Promise.resolve();
/** 処理中の extractPages。limitPages が終わりを縮める（ADR-0022）。 */
let active: { requestId: number; start: number; control: PagesControl } | null = null;

/**
 * いったんタスクを譲り、待っている viewer からのメッセージを先に処理させる。
 * pdf.js の fake worker の受け渡しはマイクロタスクで進むので、譲らないと、かたまりを終えるまで limitPages を受け取れない。
 * setTimeout は入れ子で 4 ms 以上に丸められうるので、MessageChannel で次のタスクを待つ。
 */
function yieldTask(): Promise<void> {
  return new Promise((resolve) => {
    const channel = new MessageChannel();
    channel.port1.onmessage = () => {
      channel.port1.close();
      resolve();
    };
    channel.port2.postMessage(null);
  });
}

function post(message: WorkerResponse, transfer: Transferable[] = []): void {
  self.postMessage(message, transfer);
}

function open(pdf: ArrayBuffer, resources: PdfjsResources): Promise<PDFDocumentProxy> {
  GlobalWorkerOptions.workerSrc = resources.workerSrc;
  const task = getDocument({
    data: new Uint8Array(pdf),
    cMapUrl: resources.cMapUrl,
    cMapPacked: true,
    standardFontDataUrl: resources.standardFontDataUrl,
    wasmUrl: resources.wasmUrl,
    fontExtraProperties: true,
    disableFontFace: true,
    enableXfa: false,
    maxImageSize: MAX_IMAGE_PIXELS,
    useWorkerFetch: true,
    CanvasFactory: OffscreenCanvasFactory,
    FilterFactory: NoFilterFactory,
    verbosity: 0,
  });
  return task.promise;
}

/** 例外を failed にする。requestId は extractPages の失敗のときだけ入れる。 */
function failure(e: unknown, requestId?: number): FailedResponse {
  const id = requestId === undefined ? {} : { requestId };
  if (e instanceof LimitError) {
    return { type: 'failed', kind: 'limit', limitItem: e.item, limit: e.limit, ...id };
  }
  if (e instanceof Error && e.name === 'PasswordException' && requestId === undefined) {
    return { type: 'failed', kind: 'password' };
  }
  return { type: 'failed', kind: 'parse', ...id };
}

/** load で開いた文書の、start 以上 end 未満のページを抽出して返す（設計書 6 章「ページごとの抽出の並列」）。 */
async function pages(request: ExtractPagesRequest): Promise<void> {
  const control: PagesControl = { end: request.end, started: request.start, pause: yieldTask };
  active = { requestId: request.requestId, start: request.start, control };
  try {
    if (current === null) throw new Error('文書を開いていない');
    const doc = await current;
    // end は文書のページの数で頭打ちにする（viewer は、ページの数を知る前に Worker 0 に先頭のページを頼む）。
    // start がページの数以上なら、extractPages が例外にし、parse の failed を返す。
    const end = Math.min(request.end, doc.numPages);
    if (request.start >= end) throw new Error('ページの範囲が範囲外');
    control.end = Math.min(control.end, end);
    // 進み具合はページごとに送る。viewer は、全ページを 1 回で頼んだときの表示と、残りのページを引き取るときの見積もりに使う。
    const data = await extractPages(
      doc,
      request.start,
      end,
      cache,
      (done, total) => {
        post({ type: 'progress', done, total });
      },
      control,
    );
    post({ type: 'pagesExtracted', requestId: request.requestId, data }, transferables(data));
  } catch (e) {
    // 例外の文言には PDF の中身が入りうるので、viewer には種類だけを返す（docs/dev/security.md「秘密情報」）。
    post(failure(e, request.requestId));
  } finally {
    active = null;
  }
}

/**
 * 処理中の extractPages の終わりを縮め、実際の終わりを返す（設計書 6 章「ページごとの抽出の並列」、ADR-0022）。
 * 処理中でない要求（終えたか、知らない ID）には答えない。viewer は、そのかたまりの pagesExtracted を受け取る。
 */
function limit(requestId: number, end: number): void {
  if (active === null || active.requestId !== requestId) return;
  post({ type: 'pagesLimited', requestId, end: limitEnd(active.control, active.start, end) });
}

async function render(request: RenderRegionRequest): Promise<void> {
  const fail = (): void => {
    post({ type: 'failed', kind: 'render', requestId: request.requestId });
  };
  if (current === null) {
    fail();
    return;
  }
  let doc: PDFDocumentProxy;
  try {
    doc = await current;
  } catch {
    // open の失敗は、open の応答（要求の ID のない failed）で返している。
    fail();
    return;
  }
  try {
    if (request.page < 0 || request.page >= doc.numPages) throw new Error('ページの番号が範囲外');
    const page = await doc.getPage(request.page + 1);
    // pdf.js の型は描画先を HTMLCanvasElement としているが、Worker の中では OffscreenCanvas に描く（15 章 U11）。
    const blob = await renderRegion(page, request.rect, request.width, request.height);
    post({
      type: 'regionRendered',
      requestId: request.requestId,
      kind: request.kind,
      index: request.index,
      blob,
    });
  } catch {
    // 例外の文言には PDF の中身が入りうるので、viewer には種類だけを返す（docs/dev/security.md「秘密情報」）。
    fail();
  }
}

self.addEventListener('message', (event: MessageEvent<unknown>) => {
  const request = parseWorkerRequest(event.data, self.location.origin);
  if (request === null) return;
  switch (request.type) {
    case 'extract': {
      current = open(request.pdf, request.resources);
      cache = newExtractCache();
      current
        .then((doc) =>
          // 進み具合はページごとに送る。open（作り直した Worker の開き直し）では送らない。
          extractDocument(doc, (done, total) => {
            post({ type: 'progress', done, total });
          }),
        )
        .then((data) => {
          post({ type: 'extracted', data }, transferables(data));
        })
        .catch((e: unknown) => {
          // 例外の文言には PDF の中身が入りうるので、viewer には種類だけを返す（docs/dev/security.md「秘密情報」）。
          post(failure(e));
        });
      break;
    }
    case 'load': {
      // ページの数だけを返し、抽出は extractPages で頼まれた範囲ずつ行う（設計書 6 章「ページごとの抽出の並列」）。
      current = open(request.pdf, request.resources);
      cache = newExtractCache();
      current
        .then((doc) => {
          if (doc.numPages > MAX_PAGES) throw new LimitError('pages', MAX_PAGES);
          post({ type: 'loaded', numPages: doc.numPages });
        })
        .catch((e: unknown) => {
          post(failure(e));
        });
      break;
    }
    case 'extractPages': {
      // load を処理し終えてから抽出する（pages の中で current を待つ）。
      queue = queue.then(() => pages(request));
      break;
    }
    case 'limitPages': {
      // 列には入れない。処理中の extractPages の合間（yieldTask）に受け取って、すぐに縮める。
      limit(request.requestId, request.end);
      break;
    }
    case 'open': {
      current = open(request.pdf, request.resources);
      cache = newExtractCache();
      current.catch((e: unknown) => {
        post(failure(e));
      });
      break;
    }
    case 'renderRegion': {
      // open を処理し終えてから描く（render の中で current を待つ）。描画は 1 つずつにする。
      queue = queue.then(() => render(request));
      break;
    }
  }
});
