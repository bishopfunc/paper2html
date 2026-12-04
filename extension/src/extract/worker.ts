// 抽出 Worker の入口。viewer からのメッセージを確かめ、pdf.js で PDF を開いて受け渡しの型を返す（設計書 3 章、6 章「viewer と抽出 Worker」）。
//
// pdf.js の設定は設計書 5 章「pdf.js の設定」に従う。
// workerSrc を使うか fake worker にするか、useWorkerFetch の値は U11 で決める。今は workerSrc を使い、useWorkerFetch を true にする（仮の決定）。
// renderRegion（図と、画像にする表と数式の描画）は、設計書 7 章「描き方」で実装する（仮の実装では failed を返す）。

import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from 'pdfjs-dist';
import { MAX_IMAGE_PIXELS } from '../shared/limits.ts';
import {
  parseWorkerRequest,
  type FailedResponse,
  type PdfjsResources,
  type WorkerResponse,
} from '../shared/messages.ts';
import { extractDocument } from './extract.ts';
import { LimitError, transferables } from './pack.ts';

declare const self: DedicatedWorkerGlobalScope;

let current: Promise<PDFDocumentProxy> | null = null;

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

self.addEventListener('message', (event: MessageEvent<unknown>) => {
  const request = parseWorkerRequest(event.data, self.location.origin);
  if (request === null) return;
  switch (request.type) {
    case 'extract': {
      current = open(request.pdf, request.resources);
      current
        .then((doc) => extractDocument(doc))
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
      post({ type: 'failed', kind: 'render', requestId: request.requestId });
      break;
    }
  }
});
