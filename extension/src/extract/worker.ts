// 抽出 Worker の入口。viewer からのメッセージを確かめ、pdf.js で PDF を開いて受け渡しの型を返し、
// 頼まれた図の範囲を描く（設計書 3 章、6 章「viewer と抽出 Worker」、7 章「描き方」）。
//
// pdf.js の設定は設計書 5 章「pdf.js の設定」に従う。
// pdfjs-dist 6.5.438 は、Worker の中では自分の Worker を作れず（window.location を参照して例外になる）、
// workerSrc の pdf.worker.mjs をこの Worker に読み込んで同じ Worker の中で解析する（fake worker。15 章 U11）。
// そのため workerSrc は指定し、useWorkerFetch は true にする。
// pdf.worker.mjs は読み込まれると、この Worker の self に `ready` のメッセージを送る。
// viewer は type のないメッセージとして捨てる（shared/messages.ts の parseWorkerResponse）。

import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from 'pdfjs-dist';
import { MAX_IMAGE_PIXELS } from '../shared/limits.ts';
import {
  parseWorkerRequest,
  type FailedResponse,
  type PdfjsResources,
  type RenderRegionRequest,
  type WorkerResponse,
} from '../shared/messages.ts';
import { NoFilterFactory, OffscreenCanvasFactory } from './canvas.ts';
import { extractDocument } from './extract.ts';
import { LimitError, transferables } from './pack.ts';
import { renderRegion } from './render.ts';

declare const self: DedicatedWorkerGlobalScope;

/** 開いている文書。open と extract が差し替え、renderRegion はこれを待ってから描く。 */
let current: Promise<PDFDocumentProxy> | null = null;
/** renderRegion を 1 つずつ処理するための列（前の描画を待ってから次を描く）。 */
let queue: Promise<void> = Promise.resolve();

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

function failure(e: unknown): FailedResponse {
  if (e instanceof LimitError) {
    return { type: 'failed', kind: 'limit', limitItem: e.item, limit: e.limit };
  }
  if (e instanceof Error && e.name === 'PasswordException') {
    return { type: 'failed', kind: 'password' };
  }
  return { type: 'failed', kind: 'parse' };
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
    case 'open': {
      current = open(request.pdf, request.resources);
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
