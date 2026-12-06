// viewer の入口。PDF を取得し、抽出 Worker で受け渡しの型にし、WASM で変換し、KaTeX で数式を描いて差し込み、
// 図と画像にする表と数式を画面に近づいたときに描く（設計書 3 章、7 章「ワンクリック変換」「描き方」、9 章、13 章）。
// 変換を終えたら、変換した論文を GitHub Pages の reader に自動で渡して開く。「Web ページとして開く」で開き直せる（ADR-0008、ADR-0009）。
// reader が表示し終えたと知らせたら、viewer のタブを自分で閉じる（ADR-0010）。
// 画面に依らない処理は、各モジュール（fetch-pdf、worker-client、document-view、regions、shared/dom/copy-tex、toc-toggle、
// export-reader、reader-bridge）に分け、単体テストで確かめる。

import 'katex/dist/katex.min.css';
import 'katex/contrib/copy-tex';
import './tokens.css';
import './viewer.css';
import './progress.css';
import './reference-card.css';
import init, { convert } from '../../pkg/pdf2html_wasm.js';
import { parseConvertFailure, type ConvertOutput } from '../shared/convert.ts';
import type { Extracted } from '../shared/layout.ts';
import type { PdfjsResources } from '../shared/messages.ts';
import { createCopyTex } from '../shared/dom/copy-tex.ts';
import { setupReferenceCards } from '../shared/dom/reference-card.ts';
import { linkAuthorMarks } from '../shared/dom/author-notes.ts';
import { buildArticle, buildToc } from './document-view.ts';
import { errorMessage, type ViewerError } from './errors.ts';
import { buildReaderDocument } from './export-reader.ts';
import { FetchError, fetchPdf } from './fetch-pdf.ts';
import { ConversionProgress, type ConversionStage } from './progress.ts';
import { createViewportObserver, RegionRenderer, type RegionTarget } from './regions.ts';
import { figureDisplayWidth } from './render-size.ts';
import { paperSizes } from '../shared/paper-sizes.ts';
import { applyPaperSizes } from '../shared/dom/paper-sizes.ts';
import { withDisplayName } from './display-name.ts';
import { clickToViewerMs } from './click-time.ts';
import { chromeTabFetchDeps, fetchFromOpenerTab } from './fetch-in-tab.ts';
import { ReaderBridge } from './reader-bridge.ts';
import { buildReaderUrl } from '../shared/reader-messages.ts';
import { parseSrc } from './src.ts';
import { setupTocToggle } from './toc-toggle.ts';
import { canStartRenderHelper, ExtractClient, ExtractError, maxExtractWorkers } from './worker-client.ts';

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
  openReader: byId('viewer-open-reader', HTMLButtonElement),
  openReaderMessage: byId('viewer-open-reader-message', HTMLElement),
  progressArea: byId('viewer-progress-area', HTMLElement),
  progress: byId('viewer-progress', HTMLElement),
  progressBar: byId('viewer-progress-bar', HTMLElement),
  status: byId('viewer-status', HTMLElement),
  error: byId('viewer-error', HTMLElement),
  errorMessage: byId('viewer-error-message', HTMLElement),
  errorOpenOriginal: byId('viewer-error-open-original', HTMLButtonElement),
  errorOpenDetails: byId('viewer-error-open-details', HTMLButtonElement),
  errorGrantFile: byId('viewer-error-grant-file', HTMLButtonElement),
  layout: byId('viewer-layout', HTMLElement),
  docHeader: byId('viewer-doc-header', HTMLElement),
  docTitle: byId('viewer-doc-title', HTMLElement),
  docAuthors: byId('viewer-doc-authors', HTMLElement),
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

const progress = new ConversionProgress();
/** 最後に画面に反映した百分率。同じ値なら DOM に書かない（取得の途中経過はチャンクごとに届くため）。 */
let shownPercent: number | null | undefined;

/** 進捗バーに、段階と段階の中の割合を反映する。百分率が分からないときは、動き続ける表示にする。 */
function setProgress(stage: ConversionStage, fraction?: number | null): void {
  const percent = progress.set(stage, fraction);
  if (percent === shownPercent) return;
  shownPercent = percent;
  ui.progress.classList.toggle('is-indeterminate', percent === null);
  if (percent === null) {
    ui.progress.removeAttribute('aria-valuenow');
    ui.progressBar.style.removeProperty('transform');
  } else {
    ui.progress.setAttribute('aria-valuenow', String(percent));
    ui.progressBar.style.transform = `scaleX(${String(percent / 100)})`;
  }
}

/** 変換を終えたか失敗したら、進捗バーと状態の文言をまとめて隠す。 */
function hideProgress(): void {
  setStatus(null);
  ui.progressArea.hidden = true;
}

function openInNewTab(url: URL): void {
  // 確かめた URL の href を chrome.tabs.create に渡し、<a href> には入れない（設計書 6 章「操作」）。
  void chrome.tabs.create({ url: url.href });
}

function showError(error: ViewerError, src: URL | null): void {
  hideProgress();
  // エラーの状態では上部のバーと本文の場所を出さない（設計書 9 章「エラーの状態」）。
  ui.topbar.hidden = true;
  ui.layout.hidden = true;
  ui.error.hidden = false;
  ui.errorMessage.textContent = errorMessage(error);
  ui.errorOpenOriginal.hidden = src === null;
  ui.errorOpenDetails.hidden = error.kind !== 'file-access';
  ui.errorGrantFile.hidden = error.kind !== 'file-permission';
}

/** エラーの状態を閉じ、変換中の状態（上部のバー、進捗バー、本文の場所）に戻す。 */
function showRunning(): void {
  ui.error.hidden = true;
  ui.errorGrantFile.hidden = true;
  ui.topbar.hidden = false;
  ui.layout.hidden = false;
  ui.progressArea.hidden = false;
}

/** file:// の PDF を読むために求めるホストの権限（ADR-0007）。manifest の optional_host_permissions と同じ値にする。 */
const FILE_ORIGINS = ['file:///*'];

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
  // 描く対象が 1 つ以下なら、同時に描くものがないので、描画の補助の Worker を止める（ADR-0011）。
  if (targets.length < 2) client.stopHelper();
  const renderer = new RegionRenderer(targets, {
    render: (requests) => client.renderRegions(requests),
    createObserver: createViewportObserver,
    createObjectURL: (blob) => URL.createObjectURL(blob),
    revokeObjectURL: (url) => {
      URL.revokeObjectURL(url);
    },
    // 幅は、どの画像も差し込む前にまとめて読む。読むたびに layout を待たないため（ADR-0011）。
    displayWidths: (list) => {
      const column = ui.article.clientWidth;
      return list.map((target) =>
        target.kind === 'figure'
          ? figureDisplayWidth(target.rect.w, column)
          : target.frame.getBoundingClientRect().width,
      );
    },
    devicePixelRatio: () => window.devicePixelRatio,
    requestFrame: (fn) => {
      requestAnimationFrame(fn);
    },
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

/**
 * 「Web ページとして開く」のボタンの文言と、開けなかったときの文言（設計書 9 章「Web ページとして開く」、13 章）。
 * 自動で開けなかったときにも出すので、「もう一度」とは書かず、ボタンを名指しする（ADR-0009）。
 */
const READER_BUTTON_LABEL = 'Web ページとして開く';
const READER_OPENING_LABEL = '開いています';
const READER_TOO_LARGE = '論文が大きすぎて Web ページとして開けません。';
const READER_TAB_FAILED = '新しいタブを開けませんでした。『Web ページとして開く』を押して開き直してください。';
// コアの html は表示の前に同じ検査を通っているので、ここに来るのは想定の外の失敗（invalid-html と例外）だけである（13 章の reader の行）。
const READER_FAILED = 'Web ページとして開けませんでした。『Web ページとして開く』を押して開き直してください。';

let readerBridge: ReaderBridge | null = null;

/**
 * reader が表示し終えたら、viewer のタブを閉じる（ADR-0010）。chrome.tabs.getCurrent と chrome.tabs.remove は
 * tabs の権限なしで呼べる。window.close() は、閲覧文脈の履歴によって閉じられるかが変わるので使わない。
 * 閉じられなくても viewer が残るだけで、論文は reader で読めるので、画面は変えずコンソールにだけ出す。
 */
function closeViewerTab(): void {
  void (async () => {
    try {
      const current = await chrome.tabs.getCurrent();
      if (current?.id === undefined) return;
      await chrome.tabs.remove(current.id);
    } catch (e) {
      console.warn('pdf2html: viewer のタブを閉じられなかった', e instanceof Error ? e.name : typeof e);
    }
  })();
}

/** reader からの要求を受け付ける。初めて reader を開くときに 1 回だけ登録し、それまでは外からのメッセージを受けない。 */
function getReaderBridge(): ReaderBridge {
  if (readerBridge !== null) return readerBridge;
  const bridge = new ReaderBridge({
    fillRandom: (bytes) => {
      crypto.getRandomValues(bytes);
    },
    now: () => Date.now(),
    setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
    clearTimeout: (h) => {
      globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
    },
    onShown: closeViewerTab,
  });
  chrome.runtime.onMessageExternal.addListener(bridge.listener());
  readerBridge = bridge;
  return bridge;
}

/** ボタンの右の文言を出す。null なら消す（設計書 9 章「Web ページとして開く」）。 */
function setReaderMessage(text: string | null): void {
  ui.openReaderMessage.textContent = text ?? '';
  ui.openReaderMessage.hidden = text === null;
}

/** reader のタブを開く場所。viewer のタブのすぐ右にする（ADR-0009「開く場所」）。viewer がタブでなければ指定しない。 */
async function readerTabPlacement(): Promise<Pick<chrome.tabs.CreateProperties, 'index' | 'openerTabId'>> {
  const current = await chrome.tabs.getCurrent();
  if (current?.id === undefined) return {};
  return { index: current.index + 1, openerTabId: current.id };
}

/**
 * 「Web ページとして開く」：図と画像にする表と数式をすべて描いてから中身を組み立て、鍵を付けて reader を開く
 * （ADR-0008、設計書 9 章「Web ページとして開く」）。
 * 変換を終えたら 1 回だけ自動で開き（ADR-0009）、ボタンは開き直すために残す。
 * 自動で開けなかったときも自動では開き直さず、ボタンの右に文言を出す（タブを開き続けないため。ADR-0009）。
 */
function setupOpenReader(output: ConvertOutput, renderer: RegionRenderer, onFirstRendered: (end: number) => void): void {
  // bench が読む時間は、自動で開く 1 回目だけ記録する（押して開き直したときの時間を混ぜないため。設計書 14 章「速さ」）。
  let measured = false;
  const open = (): void => {
    if (ui.openReader.disabled) return;
    ui.openReader.disabled = true;
    setReaderMessage(null);
    const measure = !measured;
    measured = true;
    void (async () => {
      try {
        const renderStart = performance.now();
        const regions = await renderer.renderAll((done, total) => {
          if (total > 0) ui.openReader.textContent = `図を描いています（${String(done)}/${String(total)}）`;
        });
        if (measure) {
          const renderEnd = performance.now();
          performance.measure('pdf2html:render-all', { start: renderStart, end: renderEnd });
          onFirstRendered(renderEnd);
        }
        ui.openReader.textContent = READER_OPENING_LABEL;
        const result = await buildReaderDocument(output, regions, document);
        if (measure) performance.measure('pdf2html:reader-document', { start: 'pdf2html:fetched', end: performance.now() });
        if (!result.ok) {
          setReaderMessage(result.reason === 'too-large' ? READER_TOO_LARGE : READER_FAILED);
          return;
        }
        const bridge = getReaderBridge();
        const key = bridge.issue(result.doc);
        try {
          await chrome.tabs.create({ url: buildReaderUrl(chrome.runtime.id, key), ...(await readerTabPlacement()) });
        } catch (e) {
          bridge.revoke(key);
          console.error('pdf2html: reader のタブを開けなかった', e instanceof Error ? e.name : typeof e);
          setReaderMessage(READER_TAB_FAILED);
        }
      } catch (e) {
        // 詳しいことはコンソールにだけ出す（論文の中身は出さない。docs/dev/security.md「秘密情報」）。
        console.error('pdf2html: Web ページとして開けなかった', e instanceof Error ? e.name : typeof e);
        setReaderMessage(READER_FAILED);
      } finally {
        ui.openReader.textContent = READER_BUTTON_LABEL;
        ui.openReader.disabled = false;
      }
    })();
  };
  ui.openReader.hidden = false;
  ui.openReader.addEventListener('click', open);
  open();
}

/**
 * PDF を取得し、抽出し、変換して差し込む（設計書 7 章「ワンクリック変換」の 5〜9）。
 * file:// の PDF で権限を求めたときは、許可されたあとにここから始める（ADR-0007）。
 */
/**
 * アイコンを押してから viewer の読み込みの開始までの ms（URL の clicked から求める。ADR-0020）。
 * service worker を通らずに開いたときと、値を使えないときは null。
 */
let clickToViewer: number | null = null;

/**
 * 段階ごとの時間を performance.measure で記録する（設計書 7 章「ワンクリック変換」の 9、14 章「速さ」の bench が読む）。
 * start から今までを name として記録し、今の時刻を返す（次の段階の start にする）。
 */
function measureSince(name: string, start: number): number {
  const now = performance.now();
  performance.measure(name, { start, end: now });
  return now;
}

async function convertPdf(src: URL): Promise<void> {
  // PDF の取得と並行して、抽出 Worker の起動とコアの WASM の初期化を始める（設計書 7 章の 8）。
  let renderer: RegionRenderer | null = null;
  // navigator.deviceMemory は Chromium だけにあり、TypeScript の型にないので、あるときだけ読む。
  const env = {
    deviceMemory: (navigator as Navigator & { deviceMemory?: number }).deviceMemory,
    hardwareConcurrency: navigator.hardwareConcurrency,
  };
  const client = new ExtractClient({
    createWorker: () => new Worker(new URL('../extract/worker.ts', import.meta.url), { type: 'module' }),
    // 作り直した Worker が開き直せなければ、まだ描いていない図をすべて失敗の文言にする（設計書 6 章）。
    onUnavailable: () => {
      renderer?.failAll();
    },
    // 描画の補助の Worker を足して、抽出のあとは図を 2 件ずつ描く（ADR-0011）。
    renderHelper: canStartRenderHelper(env),
    // 長い PDF では、ページの抽出を複数の Worker に分ける（ADR-0011）。
    extractWorkers: maxExtractWorkers(env),
  });
  const wasmReady = init();
  // 取得か抽出が先に失敗したときに、WASM の初期化の失敗が処理されない拒否として残らないようにする。
  wasmReady.catch(() => undefined);
  const copyTex = createCopyTex({ writeText: (text) => navigator.clipboard.writeText(text) });
  try {
    setStatus('PDF を取得しています');
    setProgress('fetch');
    // viewer の読み込みの開始から取得を始めるまで（スクリプトの読み込みと Worker、WASM の起動の開始）。
    const fetchStart = measureSince('pdf2html:boot', 0);
    // まず、アイコンを押したタブの中で読む。タブはもう PDF を取得しているので、ネットワークに出ずに読める（ADR-0021）。
    // 使えなければ、これまでどおり viewer から取得する。
    const fromTab = await fetchFromOpenerTab(src, chromeTabFetchDeps());
    const bytes =
      fromTab.bytes ??
      (await fetchPdf(src, {
        fetch: globalThis.fetch.bind(globalThis),
        onProgress: (received, total) => {
          setProgress('fetch', total === null ? null : received / total);
        },
      }));
    // どちらで取得したか。bench が表に出す（ADR-0021）。タブで読めなかった理由はコンソールにだけ出す（URL を含めない）。
    performance.mark('pdf2html:fetch-source', { detail: fromTab.bytes === null ? 'network' : 'tab' });
    if (fromTab.bytes === null && fromTab.reason !== 'scheme') console.info(`pdf2html: タブの中で読めなかった（${fromTab.reason}）`);
    performance.mark('pdf2html:fetched');
    performance.measure('pdf2html:fetch', { start: 0, end: 'pdf2html:fetched' });
    // 取得を始めてから本体を読み終えるまで（本物の URL では回線の時間がほとんどを占める）。
    performance.measure('pdf2html:download', { start: fetchStart, end: 'pdf2html:fetched' });

    setStatus('文字を取り出しています');
    setProgress('extract');
    const data = await client.extract(bytes, resources(), (done, total) => {
      setProgress('extract', done / total);
    });
    // 取得を終えてから抽出を終えるまで。bench が出す段階ごとの時間の 1 つ（設計書 14 章「速さ」）。
    const extractEnd = performance.now();
    performance.measure('pdf2html:extract', { start: 'pdf2html:fetched', end: extractEnd });

    setStatus('HTML を組み立てています');
    setProgress('convert');
    await wasmReady;
    // 抽出を終えてから WASM の初期化を待ち終えるまで（取得と並行して始めた初期化が、抽出より遅れたときだけ 0 より長くなる）。
    const wasmEnd = measureSince('pdf2html:wasm-wait', extractEnd);
    const output = runConvert(data);
    const coreEnd = measureSince('pdf2html:core', wasmEnd);

    setStatus('数式を描画しています');
    setProgress('math');
    const article = buildArticle(output, document, (tex, button) => {
      void copyTex(tex, button);
    });
    if (article === null) throw new ViewerFailure({ kind: 'wasm' });
    // 本文の HTML の組み立てと KaTeX での数式の描画（差し込む前まで）。
    const buildEnd = measureSince('pdf2html:build', coreEnd);

    // 題名、著者、目次は PDF から来た生の文字列なので、textContent と DOM のプロパティで入れる（設計書 5 章）。
    ui.title.textContent = output.title;
    ui.authors.textContent = output.authors;
    ui.authors.hidden = output.authors === '';
    ui.docTitle.textContent = output.title;
    ui.docAuthors.textContent = output.authors;
    ui.docAuthors.hidden = output.authors === '';
    ui.docHeader.hidden = output.title === '';
    if (output.title !== '') document.title = output.title;
    const toc = buildToc(output.toc, document);
    if (toc !== null) {
      ui.toc.replaceChildren(toc);
      ui.toc.hidden = false;
      ui.tocToggle.hidden = false;
      setupTocToggle(ui.tocToggle, ui.toc);
    }
    // 字の大きさは、図と画像にする数式の枠の幅を測る前に決める（設計書 9 章「字と図の大きさ」）。
    applyPaperSizes(ui.layout, paperSizes(output.fontSizes));
    ui.article.replaceChildren(article.fragment);
    // 題名の見出しの著者名の右肩の記号を、題名の脚注へのリンクにする（上部のバーの著者はリンクにしない）。
    linkAuthorMarks(ui.docAuthors, ui.article);
    // 写す項目の中の画像にする数式は、項目が画面から遠くても、カードを開いたときに描き始める。
    setupReferenceCards(ui.article, { prefix: 'viewer', onOpen: (item) => renderer?.renderWithin(item) });
    setProgress('done');
    hideProgress();
    // 図と画像にする表と数式は、最初の描画を待たずに描き始める。抽出 Worker が描く間に、viewer は最初の描画を進められるため（ADR-0024）。
    // 変換を終えたら reader に渡すので（ADR-0009）、ここで図と画像にする数式をすべて描き始める。
    // 1 秒の目標の終わりは、本文と数式を表示し終えた時点と、すべて描き終えた時点の遅いほうにする（設計書 2 章「速さの基準」、ADR-0024）。
    let paintEnd: number | null = null;
    let renderEnd: number | null = null;
    const measureComplete = (): void => {
      if (paintEnd === null || renderEnd === null) return;
      const end = Math.max(paintEnd, renderEnd);
      performance.measure('pdf2html:complete', { start: 0, end });
      // 押した時点は viewer の読み込みより前なので、start 0 からの長さとして記録する（duration だけを読む）。
      if (clickToViewer !== null) performance.measure('pdf2html:complete-since-click', { start: 0, duration: clickToViewer + end });
    };
    renderer = startRegions(article.targets, client);
    setupOpenReader(output, renderer, (end) => {
      renderEnd = end;
      measureComplete();
    });
    await afterFirstPaint();
    // 題名、目次、本文を差し込み、最初に描き終えるまで。
    const done = measureSince('pdf2html:paint', buildEnd);
    performance.measure('pdf2html:convert', { start: 0, end: done });
    performance.measure('pdf2html:after-fetch', { start: 'pdf2html:fetched', end: done });
    // アイコンを押してから本文と数式を表示し終えるまで（ADR-0020）。目標は図の描画も含めた pdf2html:complete-since-click と比べる（ADR-0024）。
    if (clickToViewer !== null) performance.measure('pdf2html:since-click', { start: 0, duration: clickToViewer + done });
    paintEnd = done;
    measureComplete();
  } catch (e) {
    client.release();
    showError(toViewerError(e), src);
  }
}

/**
 * file:// の PDF を読めるかを、取得の前に確かめる（設計書 7 章「ワンクリック変換」の 4、ADR-0007）。
 * 読めないときはエラーの状態にして false を返す。
 */
async function checkFileAccess(src: URL): Promise<boolean> {
  // ホストの権限を許可しても、ファイルの URL へのアクセスがオフなら読めないので、先に確かめる（ADR-0007）。
  if (!(await chrome.extension.isAllowedFileSchemeAccess())) {
    showError({ kind: 'file-access' }, src);
    return false;
  }
  if (!(await chrome.permissions.contains({ origins: FILE_ORIGINS }))) {
    showError({ kind: 'file-permission' }, src);
    return false;
  }
  return true;
}

/** 「ローカルのファイルの読み込みを許可」を押したら file:///* を求め、許可されたら変換を始める（ADR-0007）。 */
function setupGrantFile(src: URL): void {
  let requesting = false;
  ui.errorGrantFile.addEventListener('click', () => {
    if (requesting) return;
    requesting = true;
    ui.errorGrantFile.disabled = true;
    // chrome.permissions.request は利用者の操作を起点にした処理の中でしか呼べないので、
    // クリックの処理の中で、await を挟まずに呼ぶ（ADR-0007）。
    chrome.permissions.request({ origins: FILE_ORIGINS }).then(
      (granted) => {
        requesting = false;
        ui.errorGrantFile.disabled = false;
        // 許可されなければ、同じ文言とボタンを出したままにする（設計書 13 章）。
        if (!granted) return;
        showRunning();
        void convertPdf(src);
      },
      (e: unknown) => {
        requesting = false;
        ui.errorGrantFile.disabled = false;
        // 詳しいことはコンソールにだけ出し、画面は同じ文言とボタンのままにする（設計書 13 章）。
        console.error('pdf2html: file:///* の権限を求められなかった', e);
      },
    );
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
  clickToViewer = clickToViewerMs(params.get('clicked'), performance.timeOrigin);
  if (clickToViewer !== null) {
    // アイコンを押してから viewer の読み込みの開始まで。start 0 からの長さとして記録する（duration だけを読む）。
    performance.measure('pdf2html:click-to-viewer', { start: 0, duration: clickToViewer });
  }
  // タブの URL が .pdf で終わって見えないよう、末尾に name=<名前>.html を付ける（設計書 6 章「service worker から viewer へ」）。
  // 押した時刻は再読み込みで使わないよう、タブの URL から消す。
  const shown = new URL(location.href);
  shown.searchParams.delete('clicked');
  history.replaceState(history.state, '', withDisplayName(shown, src).href);
  ui.openOriginal.hidden = false;
  ui.openOriginal.addEventListener('click', () => {
    openInNewTab(src);
  });
  ui.errorOpenOriginal.addEventListener('click', () => {
    openInNewTab(src);
  });
  if (src.protocol === 'file:') {
    setupGrantFile(src);
    let readable: boolean;
    try {
      readable = await checkFileAccess(src);
    } catch (e) {
      console.error('pdf2html: file:// の PDF を読めるかを確かめられなかった', e);
      showError({ kind: 'wasm' }, src);
      return;
    }
    if (!readable) return;
  }
  // 権限を求めてから変換したときも、pdf2html:fetch と pdf2html:convert と pdf2html:since-click は viewer を開いた時刻（押した時刻）から測るので、
  // ボタンを押すまでの待ちを含む。ローカルのファイルを初めて開くときだけのことなので、そのまま記録する。
  await convertPdf(src);
}

void run();
