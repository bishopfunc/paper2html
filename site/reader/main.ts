// reader の入口（ADR-0008、設計書 6 章「viewer と reader」、9 章「reader」、13 章の reader の行）。
// URL のフラグメントの拡張の ID と鍵で viewer に中身を求め、確かめてから表示する。中身はどのサーバーにも送らない。
// 表示し終えたら viewer に知らせ、viewer のタブを閉じさせる（ADR-0010）。

import 'katex/dist/katex.min.css';
import '../../extension/src/viewer/tokens.css';
import '../../extension/src/viewer/viewer.css';
import '../../extension/src/viewer/reference-card.css';
import './reader.css';
import { createCopyTex } from '../../extension/src/shared/dom/copy-tex.ts';
import { setupTocToggle } from '../../extension/src/shared/dom/toc-toggle.ts';
import { setupReferenceCards } from '../../extension/src/shared/dom/reference-card.ts';
import { linkAuthorMarks, placeAuthorGrid } from '../../extension/src/shared/dom/author-notes.ts';
import { applyPaperSizes } from '../../extension/src/shared/dom/paper-sizes.ts';
import { createPixelGrid } from '../../extension/src/shared/dom/pixel-grid.ts';
import { parseReaderFragment, type ReaderDocument } from '../../extension/src/shared/reader-messages.ts';
import { attachImages, buildReaderView } from './render.ts';
import { findSendMessage, readerErrorMessage, receiveAndShow, type ReaderError } from './request.ts';

function byId<T extends HTMLElement>(id: string, type: new () => T): T {
  const el = document.getElementById(id);
  if (!(el instanceof type)) throw new Error(`reader の要素がない: ${id}`);
  return el;
}

const els = {
  status: byId('reader-status', HTMLParagraphElement),
  layout: byId('reader-layout', HTMLElement),
  error: byId('reader-error', HTMLElement),
  errorMessage: byId('reader-error-message', HTMLParagraphElement),
  title: byId('reader-title', HTMLParagraphElement),
  authors: byId('reader-authors', HTMLParagraphElement),
  docHeader: byId('reader-doc-header', HTMLElement),
  docTitle: byId('reader-doc-title', HTMLHeadingElement),
  docAuthors: byId('reader-doc-authors', HTMLDivElement),
  toc: byId('reader-toc', HTMLElement),
  tocToggle: byId('reader-toc-toggle', HTMLButtonElement),
  article: byId('reader-article', HTMLElement),
};

function showError(e: ReaderError): void {
  els.status.hidden = true;
  els.errorMessage.textContent = readerErrorMessage(e);
  els.error.hidden = false;
}

function showDocument(readerDoc: ReaderDocument): boolean {
  // クリップボードに書くのは「TeX をコピー」を押したとき（利用者の操作の中）だけ（ADR-0010）。
  const copyTex = createCopyTex({ writeText: (text) => navigator.clipboard.writeText(text) });
  const view = buildReaderView(readerDoc, document, (tex, button) => {
    void copyTex(tex, button);
  });
  if (view === null) return false;
  document.documentElement.lang = readerDoc.lang;
  document.title = readerDoc.title === '' ? 'pdf2html' : readerDoc.title;
  els.title.textContent = readerDoc.title;
  els.authors.textContent = readerDoc.authors;
  els.docTitle.textContent = readerDoc.title;
  els.docAuthors.textContent = readerDoc.authors;
  els.docHeader.hidden = readerDoc.title === '' && readerDoc.authors === '';
  applyPaperSizes(els.layout, readerDoc.sizes);
  els.article.replaceChildren(view.article);
  attachImages(els.article, readerDoc.images, (blob) => URL.createObjectURL(blob));
  // 図の画像を画面の画素の格子に合わせる。画像が読み込まれて本文の高さが変わるたびに合わせ直す（設計書 7 章「描く画素数」）。
  createPixelGrid(els.article).add([...els.article.querySelectorAll<HTMLImageElement>('.figure-frame > .region-image')]);
  // 本文の先頭の著者の格子を題名の見出しへ移し、著者名の右肩の記号を、題名の脚注へのリンクにする（上部のバーの著者はリンクにしない）。
  placeAuthorGrid(els.docAuthors, els.article);
  linkAuthorMarks(els.docAuthors, els.article);
  setupReferenceCards(els.article, { prefix: 'reader' });
  if (view.toc !== null) {
    els.toc.replaceChildren(view.toc);
    els.toc.hidden = false;
    els.tocToggle.hidden = false;
    setupTocToggle(els.tocToggle, els.toc);
  }
  els.status.hidden = true;
  return true;
}

async function start(): Promise<void> {
  const fragment = parseReaderFragment(location.hash);
  // 鍵を含む URL が、コピーや履歴から別の場所に渡らないよう、読んだらすぐにフラグメントを消す（設計書 6 章）。
  if (location.hash !== '') history.replaceState(null, '', location.pathname + location.search);
  await receiveAndShow({
    fragment,
    inFrame: window.top !== window,
    send: findSendMessage(globalThis),
    showDocument,
    showError,
    warn: (message) => {
      console.warn(message);
    },
  });
}

void start();
