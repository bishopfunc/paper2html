// viewer の入口。PDF を取得し、抽出 Worker で受け渡しの型にし、WASM で変換し、KaTeX で数式を描いて差し込む
// （設計書 3 章、7 章「ワンクリック変換」、9 章、13 章）。
//
// 上部のバー、目次、状態の行、エラーの状態の見た目と操作は、設計書 9 章で作り込む（今は最小の形）。
// 図と、画像にする表と数式の描画（renderRegion）は、設計書 7 章「描き方」で実装する。

import 'katex/dist/katex.min.css';
import 'katex/contrib/copy-tex';
import './tokens.css';
import './viewer.css';
import init, { convert } from '../../pkg/pdf2html_wasm.js';
import { parseConvertFailure, type ConvertOutput } from '../shared/convert.ts';
import { FETCH_TIMEOUT_MS } from '../shared/limits.ts';
import { SECTION_ID } from '../shared/html-allowlist.ts';
import type { PdfjsResources } from '../shared/messages.ts';
import { checkHtml } from './check-html.ts';
import { errorMessage, type ViewerError } from './errors.ts';
import { FetchError, fetchPdf } from './fetch-pdf.ts';
import { COPY_TEX_LABEL, renderMath } from './render-math.ts';
import { parseSrc } from './src.ts';
import { ExtractClient, ExtractError } from './worker-client.ts';

function byId<T extends HTMLElement>(id: string, type: new () => T): T {
  const el = document.getElementById(id);
  if (!(el instanceof type)) throw new Error(`viewer の要素がない: ${id}`);
  return el;
}

const ui = {
  title: byId('viewer-title', HTMLElement),
  authors: byId('viewer-authors', HTMLElement),
  openOriginal: byId('viewer-open-original', HTMLButtonElement),
  status: byId('viewer-status', HTMLElement),
  error: byId('viewer-error', HTMLElement),
  errorMessage: byId('viewer-error-message', HTMLElement),
  errorOpenOriginal: byId('viewer-error-open-original', HTMLButtonElement),
  errorOpenDetails: byId('viewer-error-open-details', HTMLButtonElement),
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

function toViewerError(e: unknown): ViewerError {
  if (e instanceof ViewerFailure) return e.error;
  if (e instanceof FetchError) {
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
  if (e instanceof ExtractError) {
    if (e.kind === 'password') return { kind: 'password' };
    if (e.kind === 'limit' && e.limitItem !== undefined && e.limit !== undefined) {
      return { kind: 'limit', item: e.limitItem, limit: e.limit };
    }
    return { kind: 'parse' };
  }
  return { kind: 'wasm' };
}

function runConvert(data: Awaited<ReturnType<ExtractClient['extract']>>): ConvertOutput {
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

function buildToc(output: ConvertOutput): void {
  const list = document.createElement('ol');
  for (const entry of output.toc) {
    if (!SECTION_ID.test(entry.id)) continue;
    const item = document.createElement('li');
    const link = document.createElement('a');
    link.href = `#${entry.id}`;
    link.textContent = entry.number === '' ? entry.text : `${entry.number} ${entry.text}`;
    item.append(link);
    list.append(item);
  }
  ui.toc.replaceChildren(list);
  ui.toc.hidden = list.childElementCount === 0;
}

const copyTimers = new WeakMap<HTMLButtonElement, ReturnType<typeof setTimeout>>();

function copyTex(tex: string, button: HTMLButtonElement): void {
  navigator.clipboard.writeText(tex).then(
    () => {
      // コピーした結果は画面に見えないので、短い間だけ知らせる（設計書 9 章「表示の状態」）。
      // 続けて押されても元の文言に戻すよう、戻す文言は固定にし、前のタイマーを止める。
      const previous = copyTimers.get(button);
      if (previous !== undefined) clearTimeout(previous);
      button.textContent = 'コピーしました';
      copyTimers.set(
        button,
        setTimeout(() => {
          button.textContent = COPY_TEX_LABEL;
        }, 1500),
      );
    },
    () => {
      // クリップボードに書けなかったことは画面の文言では示さず、コンソールにだけ出す（TeX の中身は出さない）。
      console.warn('pdf2html: TeX をクリップボードに書けなかった');
    },
  );
}

/** 本文と数式を差し込んだあと、最初の描画が終わるまで待つ（設計書 7 章「ワンクリック変換」の 9）。 */
function afterFirstPaint(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      setTimeout(resolve, 0);
    });
  });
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
  const client = new ExtractClient({
    createWorker: () => new Worker(new URL('../extract/worker.ts', import.meta.url), { type: 'module' }),
  });
  const wasmReady = init();
  // 取得か抽出が先に失敗したときに、WASM の初期化の失敗が処理されない拒否として残らないようにする。
  wasmReady.catch(() => undefined);
  try {
    if (src.protocol === 'file:' && !(await chrome.extension.isAllowedFileSchemeAccess())) {
      throw new ViewerFailure({ kind: 'file-access' });
    }
    setStatus('PDF を取得しています');
    const abort = new AbortController();
    const timer = setTimeout(() => {
      abort.abort();
    }, FETCH_TIMEOUT_MS);
    let bytes: Uint8Array;
    try {
      bytes = await fetchPdf(src, { fetch: globalThis.fetch.bind(globalThis), signal: abort.signal });
    } finally {
      clearTimeout(timer);
    }
    performance.mark('pdf2html:fetched');

    setStatus('文字を取り出しています');
    // 移した ArrayBuffer は viewer の手元から消えるので、写しを移す（設計書 6 章）。
    const data = await client.extract(bytes.slice().buffer, resources());

    setStatus('HTML を組み立てています');
    await wasmReady;
    const output = runConvert(data);
    const fragment = checkHtml(output.html, document);
    if (fragment === null) throw new ViewerFailure({ kind: 'wasm' });

    setStatus('数式を描画しています');
    const { failed } = renderMath(fragment, output.math, copyTex);

    ui.title.textContent = output.title;
    ui.authors.textContent = output.authors;
    if (output.title !== '') document.title = output.title;
    buildToc(output);
    ui.article.replaceChildren(fragment);
    setStatus(null);
    await afterFirstPaint();
    performance.measure('pdf2html:convert', { start: 0, end: performance.now() });
    performance.measure('pdf2html:after-fetch', { start: 'pdf2html:fetched', end: performance.now() });
    // 図と画像にする数式の描画は、まだない（設計書 7 章「描き方」で実装する）。描くものがなければ Worker を止める。
    if (output.figures.length === 0 && failed.length === 0) client.terminate();
  } catch (e) {
    client.terminate();
    showError(toViewerError(e), src);
  }
}

void run();
