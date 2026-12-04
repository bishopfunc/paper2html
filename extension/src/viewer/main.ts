// viewer の入口。PDF を取得し、抽出 Worker で受け渡しの型にし、WASM で変換し、KaTeX で数式を描いて差し込み、
// 図と画像にする表と数式を画面に近づいたときに描く（設計書 3 章、7 章「ワンクリック変換」「描き方」、9 章、13 章）。
// 画面に依らない処理は、各モジュール（fetch-pdf、worker-client、document-view、regions、copy-tex、toc-toggle）に分け、単体テストで確かめる。

import 'katex/dist/katex.min.css';
import 'katex/contrib/copy-tex';
import './tokens.css';
import './viewer.css';
import init, { convert } from '../../pkg/pdf2html_wasm.js';
import { parseConvertFailure, type ConvertOutput } from '../shared/convert.ts';
import type { Extracted } from '../shared/layout.ts';
import type { PdfjsResources } from '../shared/messages.ts';
import { createCopyTex } from './copy-tex.ts';
import { buildArticle, buildToc } from './document-view.ts';
import { errorMessage, type ViewerError } from './errors.ts';
import { FetchError, fetchPdf } from './fetch-pdf.ts';
import { createViewportObserver, RegionRenderer, type RegionTarget } from './regions.ts';
import { figureDisplayWidth } from './render-size.ts';
import { parseSrc } from './src.ts';
import { setupTocToggle } from './toc-toggle.ts';
import { ExtractClient, ExtractError } from './worker-client.ts';

function byId<T extends HTMLElement>(id: string, type: new () => T): T {
  const el = document.getElementById(id);
  if (!(el instanceof type)) throw new Error(`viewer の要素がない: ${id}`);
  return el;
}

const ui = {
  topbar: byId('viewer-topbar', HTMLElement),
  title: byId('viewer-title', HTMLElement),
  authors: byId('viewer-authors', HTMLElement),
  tocToggle: byId('viewer-toc-toggle', HTMLButtonElement),
  openOriginal: byId('viewer-open-original', HTMLButtonElement),
  status: byId('viewer-status', HTMLElement),
  error: byId('viewer-error', HTMLElement),
  errorMessage: byId('viewer-error-message', HTMLElement),
  errorOpenOriginal: byId('viewer-error-open-original', HTMLButtonElement),
  errorOpenDetails: byId('viewer-error-open-details', HTMLButtonElement),
  layout: byId('viewer-layout', HTMLElement),
  toc: byId('viewer-toc', HTMLElement),
  article: byId('viewer-article', HTMLElement),
};

class ViewerFailure extends Error {
  readonly error: ViewerError;
  constructor(error: ViewerError) {
    super(error.kind);
    this.error = error;
  }
}

function setStatus(text: string | null): void {
  ui.status.hidden = text === null;
  ui.status.textContent = text ?? '';
}

function openInNewTab(url: URL): void {
  // 確かめた URL の href を chrome.tabs.create に渡し、<a href> には入れない（設計書 6 章「操作」）。
  void chrome.tabs.create({ url: url.href });
}

function showError(error: ViewerError, src: URL | null): void {
  setStatus(null);
  // エラーの状態では上部のバーと本文の場所を出さない（設計書 9 章「エラーの状態」）。
  ui.topbar.hidden = true;
  ui.layout.hidden = true;
  ui.error.hidden = false;
  ui.errorMessage.textContent = errorMessage(error);
  ui.errorOpenOriginal.hidden = src === null;
  ui.errorOpenDetails.hidden = error.kind !== 'file-access';
}

function resources(): PdfjsResources {
  return {
    cMapUrl: chrome.runtime.getURL('pdfjs/cmaps/'),
    standardFontDataUrl: chrome.runtime.getURL('pdfjs/standard_fonts/'),
    wasmUrl: chrome.runtime.getURL('pdfjs/wasm/'),
    workerSrc: chrome.runtime.getURL('pdfjs/pdf.worker.mjs'),
  };
}

function fromFetchError(e: FetchError): ViewerError {
  switch (e.kind) {
    case 'http':
      return { kind: 'http', status: e.status ?? 0 };
    case 'too-large':
      return { kind: 'too-large' };
    case 'not-pdf':
      return { kind: 'not-pdf' };
    case 'downgrade':
      return { kind: 'downgrade' };
    case 'invalid-redirect':
    case 'network':
      return { kind: 'network' };
  }
}

function fromExtractError(e: ExtractError): ViewerError {
  // 失敗の種類を足したら、ここで tsc が漏れを知らせる（default を書かない）。
  switch (e.kind) {
    case 'password':
      return { kind: 'password' };
    case 'limit':
      return e.limitItem !== undefined && e.limit !== undefined
        ? { kind: 'limit', item: e.limitItem, limit: e.limit }
        : { kind: 'parse' };
    case 'parse':
    case 'render':
    case 'timeout':
      return { kind: 'parse' };
  }
}

function toViewerError(e: unknown): ViewerError {
  if (e instanceof ViewerFailure) return e.error;
  if (e instanceof FetchError) return fromFetchError(e);
  if (e instanceof ExtractError) return fromExtractError(e);
  return { kind: 'wasm' };
}

function runConvert(data: Extracted): ConvertOutput {
  try {
    return convert(
      data.pages,
      data.glyphs,
      data.rules,
      data.paths,
      data.images,
      data.fonts,
      data.strings,
      data.offsets,
    ) as ConvertOutput;
  } catch (e) {
    const failure = parseConvertFailure(e);
    if (failure?.kind === 'limit') {
      throw new ViewerFailure({ kind: 'limit', item: failure.item, limit: failure.limit });
    }
    if (failure?.kind === 'no-text') throw new ViewerFailure({ kind: 'no-text' });
    // panic と入力の検査の失敗の詳しいことはコンソールにだけ出す（設計書 13 章）。
    console.error('pdf2html: 変換に失敗した', failure ?? e);
    throw new ViewerFailure({ kind: 'wasm' });
  }
}

/** 本文と数式を差し込んだあと、最初の描画が終わるまで待つ（設計書 7 章「ワンクリック変換」の 9）。 */
function afterFirstPaint(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      setTimeout(resolve, 0);
    });
  });
}

/** 図と画像にする表と数式を、画面に近づいたときに描き始める。描くものがなくなったら Worker を止める。 */
function startRegions(targets: RegionTarget[], client: ExtractClient): RegionRenderer {
  const renderer = new RegionRenderer(targets, {
    render: (request) => client.renderRegion(request),
    createObserver: createViewportObserver,
    createObjectURL: (blob) => URL.createObjectURL(blob),
    revokeObjectURL: (url) => {
      URL.revokeObjectURL(url);
    },
    displayWidth: (target) =>
      target.kind === 'figure'
        ? figureDisplayWidth(target.rect.w, ui.article.clientWidth)
        : target.frame.getBoundingClientRect().width,
    devicePixelRatio: () => window.devicePixelRatio,
    onIdle: () => {
      // 描いていない図と画像にする数式がなくなったら、Worker を止めて PDF の写しを手放す（設計書 6 章）。
      client.release();
    },
  });
  window.addEventListener('pagehide', () => {
    renderer.dispose();
    client.release();
  });
  // 抽出のあと、ここまでの待ちの間に開き直しが失敗していたら、onUnavailable は renderer がないので届いていない。
  if (client.isUnavailable()) renderer.failAll();
  else renderer.start();
  return renderer;
}

async function run(): Promise<void> {
  const params = new URLSearchParams(location.search);
  ui.errorOpenDetails.addEventListener('click', () => {
    void chrome.tabs.create({ url: `chrome://extensions/?id=${chrome.runtime.id}` });
  });
  if (params.get('reason') === 'file-access') {
    showError({ kind: 'file-access' }, null);
    return;
  }
  const src = parseSrc(params.get('src'));
  if (src === null) {
    showError({ kind: 'invalid-src' }, null);
    return;
  }
  ui.openOriginal.hidden = false;
  ui.openOriginal.addEventListener('click', () => {
    openInNewTab(src);
  });
  ui.errorOpenOriginal.addEventListener('click', () => {
    openInNewTab(src);
  });

  // PDF の取得と並行して、抽出 Worker の起動とコアの WASM の初期化を始める（設計書 7 章の 8）。
  let renderer: RegionRenderer | null = null;
  const client = new ExtractClient({
    createWorker: () => new Worker(new URL('../extract/worker.ts', import.meta.url), { type: 'module' }),
    // 作り直した Worker が開き直せなければ、まだ描いていない図をすべて失敗の文言にする（設計書 6 章）。
    onUnavailable: () => {
      renderer?.failAll();
    },
  });
  const wasmReady = init();
  // 取得か抽出が先に失敗したときに、WASM の初期化の失敗が処理されない拒否として残らないようにする。
  wasmReady.catch(() => undefined);
  const copyTex = createCopyTex({ writeText: (text) => navigator.clipboard.writeText(text) });
  try {
    if (src.protocol === 'file:' && !(await chrome.extension.isAllowedFileSchemeAccess())) {
      throw new ViewerFailure({ kind: 'file-access' });
    }
    setStatus('PDF を取得しています');
    const bytes = await fetchPdf(src, { fetch: globalThis.fetch.bind(globalThis) });
    performance.mark('pdf2html:fetched');
    performance.measure('pdf2html:fetch', { start: 0, end: 'pdf2html:fetched' });

    setStatus('文字を取り出しています');
    const data = await client.extract(bytes, resources());

    setStatus('HTML を組み立てています');
    await wasmReady;
    const output = runConvert(data);

    setStatus('数式を描画しています');
    const article = buildArticle(output, document, (tex, button) => {
      void copyTex(tex, button);
    });
    if (article === null) throw new ViewerFailure({ kind: 'wasm' });

    // 題名、著者、目次は PDF から来た生の文字列なので、textContent と DOM のプロパティで入れる（設計書 5 章）。
    ui.title.textContent = output.title;
    ui.authors.textContent = output.authors;
    ui.authors.hidden = output.authors === '';
    if (output.title !== '') document.title = output.title;
    const toc = buildToc(output.toc, document);
    if (toc !== null) {
      ui.toc.replaceChildren(toc);
      ui.toc.hidden = false;
      ui.tocToggle.hidden = false;
      setupTocToggle(ui.tocToggle, ui.toc);
    }
    ui.article.replaceChildren(article.fragment);
    setStatus(null);
    await afterFirstPaint();
    performance.measure('pdf2html:convert', { start: 0, end: performance.now() });
    performance.measure('pdf2html:after-fetch', { start: 'pdf2html:fetched', end: performance.now() });
    // 図と画像にする数式の描画は、変換の 1 秒に含めない（設計書 7 章「描き方」、U4）。
    renderer = startRegions(article.targets, client);
  } catch (e) {
    client.release();
    showError(toViewerError(e), src);
  }
}

void run();
