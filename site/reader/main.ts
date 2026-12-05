// reader の入口（ADR-0008、設計書 6 章「viewer と reader」、9 章「reader」、13 章の reader の行）。
// URL のフラグメントの拡張の ID と鍵で viewer に中身を求め、確かめてから表示する。中身はどのサーバーにも送らない。
// 表示し終えたら viewer に知らせ、viewer のタブを閉じさせる（ADR-0010）。

import 'katex/dist/katex.min.css';
import '../../extension/src/viewer/tokens.css';
import '../../extension/src/viewer/viewer.css';
import './reader.css';
import { createCopyTex } from '../../extension/src/shared/dom/copy-tex.ts';
import { setupTocToggle } from '../../extension/src/shared/dom/toc-toggle.ts';
import {
  parseReaderDocumentResponse,
  parseReaderFragment,
  type ReaderDocument,
} from '../../extension/src/shared/reader-messages.ts';
import { attachImages, buildReaderView } from './render.ts';
import { findSendMessage, notifyShown, readerErrorMessage, requestDocument, type ReaderError } from './request.ts';

function byId<T extends HTMLElement>(id: string, type: new () => T): T {
  const el = document.getElementById(id);
  if (!(el instanceof type)) throw new Error(`reader の要素がない: ${id}`);
  return el;
}

const els = {
  status: byId('reader-status', HTMLParagraphElement),
  error: byId('reader-error', HTMLElement),
  errorMessage: byId('reader-error-message', HTMLParagraphElement),
  title: byId('reader-title', HTMLParagraphElement),
  authors: byId('reader-authors', HTMLParagraphElement),
  docHeader: byId('reader-doc-header', HTMLElement),
  docTitle: byId('reader-doc-title', HTMLHeadingElement),
  docAuthors: byId('reader-doc-authors', HTMLParagraphElement),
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
  els.article.replaceChildren(view.article);
  attachImages(els.article, readerDoc.images, (blob) => URL.createObjectURL(blob));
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
  // ほかのページの枠（iframe）の中では、中身を求めない。meta の CSP では frame-ancestors を使えず枠に入れることは
  // 止められないので、同じオリジン（https://bishopfunc.github.io の別のリポジトリのページ）の親が reader を枠に入れ、
  // 受け取った中身を読むことを、ここで防ぐ（設計書 12 章「reader の公開」）。
  if (window.top !== window) {
    console.warn('reader: 枠の中では中身を求めない');
    showError({ kind: 'unavailable' });
    return;
  }
  if (fragment === null) {
    showError({ kind: 'unavailable' });
    return;
  }
  const send = findSendMessage(globalThis);
  if (send === null) {
    showError({ kind: 'no-extension' });
    return;
  }
  const result = await requestDocument(send, fragment);
  if (result.kind !== 'document') {
    showError(result);
    return;
  }
  const response = parseReaderDocumentResponse(result.data);
  if (response?.type !== 'document') {
    // 理由はコンソールにだけ出し、中身の文字列は出さない（設計書 13 章）。
    console.warn(response === null ? 'reader: 応答が検査を通らなかった' : 'reader: 鍵が期限切れか使用済み');
    showError({ kind: 'unavailable' });
    return;
  }
  if (!showDocument(response.doc)) {
    console.warn('reader: 本文の HTML が許可リストの検査を通らなかった');
    showError({ kind: 'unavailable' });
    return;
  }
  // 表示できたときだけ知らせる。落ちたときに viewer を残し、そこから開き直せるようにするため（ADR-0010）。
  notifyShown(send, fragment);
}

void start();
