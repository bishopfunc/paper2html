// @vitest-environment jsdom
// GitHub Pages の reader の検査、描画、要求（設計書 6 章「viewer と reader」の「reader での検査」、9 章「reader」、
// 12 章「reader の公開」、13 章の reader の行、14 章「reader」、ADR-0008）。

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import { READER_BASE_PATH, READER_URL, type ReaderDocument, type ReaderImage } from '../src/shared/reader-messages.ts';
import { katexOptions } from '../src/viewer/render-math.ts';
import {
  MAX_TEX_BYTES,
  attachImages,
  buildReaderToc,
  buildReaderView,
  checkReaderHtml,
  decodeBase64,
  readerKatexOptions,
  renderReaderMath,
} from '../../site/reader/render.ts';
import {
  RESPONSE_TIMEOUT_MS,
  findSendMessage,
  notifyShown,
  readerErrorMessage,
  receiveAndShow,
  requestDocument,
  type ReceiveDeps,
  type SendMessage,
} from '../../site/reader/request.ts';
import siteConfig from '../../vite.site.config.ts';

const root = resolve(import.meta.dirname, '../..');

/** PNG の先頭 8 バイトと、埋め草 8 バイトの base64。 */
const PNG_DATA = btoa('\x89PNG\r\n\x1a\n' + '\0'.repeat(8));

function image(id: string, width = 300): ReaderImage {
  return { id, type: 'image/png', data: PNG_DATA, width };
}

const FIGURE = '<figure id="fig-a-1"><div class="figure-frame" data-figure="0" data-testid="viewer-figure">';

describe('checkReaderHtml（セキュリティ）', () => {
  it('コアの許可リストの html に、枠の唯一の子の img と、数式の要素の data-tex を足したものを通す', () => {
    const html =
      '<section id="sec-1"><h2 data-testid="viewer-heading">Intro</h2>' +
      '<p>a<span class="math-inline" data-math="0" data-tex="x^2" data-testid="viewer-math"></span>' +
      '<span class="math-inline" data-math="1"><img data-reader-image="img-1" alt="数式"></span></p>' +
      `${FIGURE}<img data-reader-image="img-0" alt="Figure 1"></div></figure></section>`;
    const fragment = checkReaderHtml(html, [image('img-0'), image('img-1')], document);
    expect(fragment?.querySelectorAll('img')).toHaveLength(2);
  });

  it('src か onerror か、ほかの属性を持つ img を拒む', () => {
    const images = [image('img-0')];
    for (const extra of ['src="https://example.com/a.png"', 'onerror="alert(1)"', 'class="region-image"']) {
      const html = `${FIGURE}<img data-reader-image="img-0" alt="a" ${extra}></div></figure>`;
      expect(checkReaderHtml(html, images, document), extra).toBeNull();
    }
  });

  it('alt のない img、id の形が違う img、枠の外か枠の唯一の子でない img を拒む', () => {
    const images = [image('img-0')];
    expect(checkReaderHtml(`${FIGURE}<img data-reader-image="img-0"></div></figure>`, images, document)).toBeNull();
    expect(
      checkReaderHtml(`${FIGURE}<img data-reader-image="img-00000" alt="a"></div></figure>`, images, document),
    ).toBeNull();
    expect(checkReaderHtml('<p><img data-reader-image="img-0" alt="a"></p>', images, document)).toBeNull();
    expect(
      checkReaderHtml(`${FIGURE}<img data-reader-image="img-0" alt="a">x</div></figure>`, images, document),
    ).toBeNull();
  });

  it('data-math のない要素の data-tex と、64 KB を超える data-tex を拒む', () => {
    expect(checkReaderHtml('<p data-tex="x">a</p>', [], document)).toBeNull();
    const ok = 'x'.repeat(MAX_TEX_BYTES);
    expect(checkReaderHtml(`<span class="math-inline" data-math="0" data-tex="${ok}"></span>`, [], document)).not.toBeNull();
    expect(
      checkReaderHtml(`<span class="math-inline" data-math="0" data-tex="${ok}x"></span>`, [], document),
    ).toBeNull();
    // UTF-8 のバイト数で数える（「あ」は 3 バイト）。
    const wide = 'あ'.repeat(MAX_TEX_BYTES / 3 + 1);
    expect(checkReaderHtml(`<span class="math-inline" data-math="0" data-tex="${wide}"></span>`, [], document)).toBeNull();
  });

  it('許可リストの外のタグと属性を拒む（KaTeX の出力の形も通さない）', () => {
    expect(checkReaderHtml('<p>a</p><script>alert(1)</script>', [], document)).toBeNull();
    expect(checkReaderHtml('<p style="color:red">a</p>', [], document)).toBeNull();
    expect(checkReaderHtml('<span class="katex"><math></math></span>', [], document)).toBeNull();
    expect(checkReaderHtml('<svg><image href="https://example.com/a.png"></image></svg>', [], document)).toBeNull();
  });

  it('画像のない参照と、どこからも指されない画像を拒む', () => {
    const html = `${FIGURE}<img data-reader-image="img-0" alt="a"></div></figure>`;
    expect(checkReaderHtml(html, [], document)).toBeNull();
    expect(checkReaderHtml(html, [image('img-0'), image('img-1')], document)).toBeNull();
  });
});

describe('renderReaderMath', () => {
  it('data-tex を KaTeX で描き、描けない TeX は文字のまま出し、数式を訳す対象から外す', () => {
    const fragment = checkReaderHtml(
      '<p><span class="math-inline" data-math="0" data-tex="x^2"></span>' +
        '<span class="math-inline" data-math="1" data-tex="\\frac{"></span></p>' +
        '<div class="math-display" data-math="2" data-tex="\\sum_i i"></div>',
      [],
      document,
    );
    if (fragment === null) throw new Error('検査を通らない html');
    renderReaderMath(fragment, () => undefined);
    const [inline, failed, display] = fragment.querySelectorAll<HTMLElement>('[data-math]');
    expect(inline?.querySelector('.katex')).not.toBeNull();
    expect(inline?.querySelector('.katex-display')).toBeNull();
    expect(failed?.textContent).toBe('\\frac{');
    expect(display?.querySelector('.katex-display')).not.toBeNull();
    expect(inline?.getAttribute('translate')).toBe('no');
    expect(inline?.classList.contains('notranslate')).toBe(true);
  });

  it('描けた別行数式の後ろにだけ「TeX をコピー」を置き、押すとその数式の TeX を渡す（ADR-0010）', () => {
    const fragment = checkReaderHtml(
      '<p><span class="math-inline" data-math="0" data-tex="x^2"></span></p>' +
        '<div class="math-display" data-math="1" data-tex="\\sum_i i"></div>' +
        '<div class="math-display" data-math="2" data-tex="\\frac{"></div>',
      [],
      document,
    );
    if (fragment === null) throw new Error('検査を通らない html');
    const onCopy = vi.fn<(tex: string, button: HTMLButtonElement) => void>();
    renderReaderMath(fragment, onCopy);
    const buttons = [...fragment.querySelectorAll<HTMLButtonElement>('button')];
    expect(buttons.map((b) => b.textContent)).toEqual(['TeX をコピー']);
    const button = buttons[0];
    if (button === undefined) throw new Error('ボタンがない');
    expect(button.previousElementSibling?.getAttribute('data-math')).toBe('1');
    expect(button.type).toBe('button');
    // TeX はボタンの属性に入れない。
    expect([...button.attributes].map((a) => a.name).sort()).toEqual(['class', 'type']);
    button.click();
    expect(onCopy).toHaveBeenCalledWith('\\sum_i i', button);
  });

  it('KaTeX の設定は viewer と同じ', () => {
    expect(readerKatexOptions(true)).toEqual(katexOptions(true));
    expect(readerKatexOptions(false)).toEqual(katexOptions(false));
  });
});

describe('buildReaderToc', () => {
  it('リンク先の ID が本文にある項目だけを、textContent で並べる', () => {
    const article = document.createElement('div');
    article.innerHTML = '<section id="sec-1"></section>';
    const toc = buildReaderToc(
      [
        { id: 'sec-1', level: 1, number: '1', text: '<b>Intro</b>' },
        { id: 'sec-2', level: 1, number: '2', text: 'Missing' },
      ],
      article,
      document,
    );
    expect(toc?.querySelectorAll('a')).toHaveLength(1);
    expect(toc?.querySelector('a')?.getAttribute('href')).toBe('#sec-1');
    expect(toc?.querySelector('a')?.textContent).toBe('1 <b>Intro</b>');
  });

  it('並べる項目がなければ null', () => {
    expect(buildReaderToc([], document.createElement('div'), document)).toBeNull();
  });
});

describe('画像', () => {
  it('base64 をバイト列に戻す', () => {
    expect([...decodeBase64(btoa('\x00\x01\xff'))]).toEqual([0, 1, 255]);
  });

  it('img に、型を付けた Blob の blob: の URL を入れる', () => {
    const article = document.createElement('div');
    article.innerHTML = `${FIGURE}<img data-reader-image="img-0" alt="a"></div></figure>`;
    const blobs: Blob[] = [];
    const urls = attachImages(
      article,
      [image('img-0')],
      (blob) => {
        blobs.push(blob);
        return 'blob:https://bishopfunc.github.io/0';
      },
    );
    expect(urls).toEqual(['blob:https://bishopfunc.github.io/0']);
    expect(blobs[0]?.type).toBe('image/png');
    expect(blobs[0]?.size).toBe(16);
    expect(article.querySelector('img')?.getAttribute('src')).toBe('blob:https://bishopfunc.github.io/0');
  });

  it('図の枠の最大の幅と、画像にした数式の幅を、viewer で表示した幅（width）にし、画素数から逆算しない', () => {
    // 元の画素数で頭打ちにした図は、画素数（ここでは PNG の画素数を読まない jsdom で 0）が表示の幅 × devicePixelRatio より小さい。
    const article = document.createElement('div');
    article.innerHTML =
      `${FIGURE}<img data-reader-image="img-0" alt="a"></div></figure>` +
      '<p><span class="math-inline" data-math="0"><img data-reader-image="img-1" alt="数式"></span></p>';
    attachImages(article, [image('img-0', 600), image('img-1', 42.5)], () => 'blob:https://bishopfunc.github.io/0');
    const frame = article.querySelector<HTMLElement>('[data-figure]');
    const figureImg = frame?.querySelector('img');
    const mathImg = article.querySelector<HTMLImageElement>('[data-math] img');
    expect(frame?.style.maxWidth).toBe('600px');
    expect(figureImg?.className).toBe('region-image');
    expect(figureImg?.style.width).toBe('');
    expect(mathImg?.style.width).toBe('42.5px');
    expect(mathImg?.className).toBe('reader-math-image');
  });
});

describe('buildReaderView', () => {
  const base: ReaderDocument = {
    title: 'T',
    authors: 'A',
    authorRows: [],
    lang: 'en',
    toc: [{ id: 'sec-1', level: 1, number: '1', text: 'Intro' }],
    html: '<section id="sec-1"><p><span class="math-inline" data-math="0" data-tex="x"></span></p></section>',
    sizes: { body: 16, caption: 0.9375, table: 0.875 },
    images: [],
  };

  it('検査を通った本文に数式を描き、目次を作る', () => {
    const view = buildReaderView(base, document, () => undefined);
    expect(view?.article.querySelector('.katex')).not.toBeNull();
    expect(view?.toc?.childElementCount).toBe(1);
  });

  it('本文が検査を通らなければ null', () => {
    expect(buildReaderView({ ...base, html: '<p onclick="x">a</p>' }, document, () => undefined)).toBeNull();
  });
});

describe('requestDocument', () => {
  const target = { ext: 'a'.repeat(32), key: '0'.repeat(32) };

  it('拡張の ID に getDocument と鍵を送り、応答を返す', async () => {
    const send = vi.fn<SendMessage>().mockResolvedValue({ type: 'unavailable' });
    await expect(requestDocument(send, target)).resolves.toEqual({ kind: 'document', data: { type: 'unavailable' } });
    expect(send).toHaveBeenCalledWith(target.ext, { type: 'getDocument', key: target.key });
  });

  it('応答が undefined か、接続できないほかの理由で拒否されたら unavailable', async () => {
    await expect(requestDocument(() => Promise.resolve(undefined), target)).resolves.toEqual({ kind: 'unavailable' });
    const closed = (): Promise<unknown> =>
      Promise.reject(new Error('The message port closed before a response was received.'));
    await expect(requestDocument(closed, target)).resolves.toEqual({ kind: 'unavailable' });
  });

  it('接続できない（受け手がない）と拒否されても、no-extension ではなく unavailable（設計書 13 章）', async () => {
    // Chromium は、viewer のタブを閉じたときと拡張の ID が違うときに、同じこの文言を出す（docs/dev/e2e.md「reader」）。
    const send = (): Promise<unknown> =>
      Promise.reject(new Error('Could not establish connection. Receiving end does not exist.'));
    await expect(requestDocument(send, target)).resolves.toEqual({ kind: 'unavailable' });
  });

  it('同期の例外も unavailable', async () => {
    const send = (): Promise<unknown> => {
      throw new TypeError('Invalid extension id');
    };
    await expect(requestDocument(send, target)).resolves.toEqual({ kind: 'unavailable' });
  });

  it('待つ時間を過ぎたら unavailable', async () => {
    vi.useFakeTimers();
    try {
      const result = requestDocument(() => new Promise(() => undefined), target);
      await vi.advanceTimersByTimeAsync(RESPONSE_TIMEOUT_MS);
      await expect(result).resolves.toEqual({ kind: 'unavailable' });
    } finally {
      vi.useRealTimers();
    }
  });

  it('受け取れないときと拡張に接続できないときは、PDF のタブのアイコンを押し直すよう案内する（設計書 13 章、ADR-0010）', () => {
    expect(readerErrorMessage({ kind: 'unavailable' })).toBe(
      '論文を受け取れませんでした。PDF のタブで pdf2html のアイコンをもう一度押してください。',
    );
    expect(readerErrorMessage({ kind: 'no-extension' })).toBe(
      'pdf2html の拡張に接続できませんでした。pdf2html を入れた Chrome で PDF を開き、pdf2html のアイコンを押してください。',
    );
  });

  it('画面の文言に「viewer」の語を使わない（設計書 9 章「reader」）', () => {
    for (const kind of ['unavailable', 'no-extension'] as const) {
      expect(readerErrorMessage({ kind })).not.toMatch(/viewer/i);
    }
  });
});

describe('notifyShown（ADR-0010）', () => {
  const target = { ext: 'a'.repeat(32), key: '0'.repeat(32) };

  it('拡張の ID に documentShown と鍵を 1 回だけ送る', () => {
    const send = vi.fn<SendMessage>().mockResolvedValue(undefined);
    notifyShown(send, target);
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(target.ext, { type: 'documentShown', key: target.key });
  });

  it('拒否されても、同期の例外が出ても、投げずに終わる', async () => {
    const rejected = vi.fn<SendMessage>().mockRejectedValue(new Error('The message port closed before a response was received.'));
    expect(() => {
      notifyShown(rejected, target);
    }).not.toThrow();
    const throwing: SendMessage = () => {
      throw new TypeError('Invalid extension id');
    };
    expect(() => {
      notifyShown(throwing, target);
    }).not.toThrow();
    // 拒否が処理されない拒否として残らないことを、マイクロタスクを流してから確かめる。
    await Promise.resolve();
    expect(rejected).toHaveBeenCalledTimes(1);
  });
});

describe('receiveAndShow（設計書 13 章の reader の行、ADR-0010「閉じないとき」）', () => {
  const target = { ext: 'a'.repeat(32), key: '0'.repeat(32) };
  const readerDoc: ReaderDocument = {
    title: 't',
    authors: '',
    authorRows: [],
    lang: 'en',
    toc: [],
    html: '<p>x</p>',
    sizes: { body: 16, caption: 0.9375, table: 0.875 },
    images: [],
  };

  function setup(response: unknown, shown: boolean, overrides: Partial<ReceiveDeps> = {}) {
    const send = vi.fn<SendMessage>().mockResolvedValue(response);
    const errors: unknown[] = [];
    const docs: ReaderDocument[] = [];
    const deps: ReceiveDeps = {
      fragment: target,
      inFrame: false,
      send,
      showDocument: (doc) => {
        docs.push(doc);
        return shown;
      },
      showError: (e) => errors.push(e),
      warn: () => undefined,
      ...overrides,
    };
    const sentTypes = (): unknown[] => send.mock.calls.map(([, m]) => m.type);
    return { deps, send, errors, docs, sentTypes };
  }

  it('表示できたら、getDocument の後に documentShown を 1 回だけ送る', async () => {
    const { deps, errors, docs, sentTypes } = setup({ type: 'document', doc: readerDoc }, true);
    await receiveAndShow(deps);
    expect(docs).toEqual([readerDoc]);
    expect(errors).toEqual([]);
    expect(sentTypes()).toEqual(['getDocument', 'documentShown']);
  });

  it('本文が許可リストの検査を通らず表示できなければ、エラーにして documentShown を送らない', async () => {
    const { deps, errors, docs, sentTypes } = setup({ type: 'document', doc: readerDoc }, false);
    await receiveAndShow(deps);
    expect(docs).toHaveLength(1);
    expect(errors).toEqual([{ kind: 'unavailable' }]);
    expect(sentTypes()).toEqual(['getDocument']);
  });

  it('応答が形の検査を通らないか unavailable なら、表示せず documentShown を送らない', async () => {
    for (const response of [{ type: 'document', doc: { ...readerDoc, extra: 1 } }, { type: 'unavailable' }, undefined]) {
      const { deps, errors, docs, sentTypes } = setup(response, true);
      await receiveAndShow(deps);
      expect(docs).toEqual([]);
      expect(errors).toEqual([{ kind: 'unavailable' }]);
      expect(sentTypes()).toEqual(['getDocument']);
    }
  });

  it('枠の中、フラグメントがない、拡張に接続できないときは、何も送らない', async () => {
    const inFrame = setup({ type: 'document', doc: readerDoc }, true, { inFrame: true });
    await receiveAndShow(inFrame.deps);
    expect(inFrame.errors).toEqual([{ kind: 'unavailable' }]);
    expect(inFrame.send).not.toHaveBeenCalled();

    const noFragment = setup({ type: 'document', doc: readerDoc }, true, { fragment: null });
    await receiveAndShow(noFragment.deps);
    expect(noFragment.errors).toEqual([{ kind: 'unavailable' }]);
    expect(noFragment.send).not.toHaveBeenCalled();

    const noSend = setup({ type: 'document', doc: readerDoc }, true, { send: null });
    await receiveAndShow(noSend.deps);
    expect(noSend.errors).toEqual([{ kind: 'no-extension' }]);
    expect(noSend.docs).toEqual([]);
  });
});

describe('reader の公開（設計書 12 章「reader の公開」）', () => {
  const html = readFileSync(resolve(root, 'site/reader/index.html'), 'utf8');

  it('CSP の meta を head の最初の要素に置き、connect-src を none にし、資源を reader のパスに絞る', () => {
    const parsed = new DOMParser().parseFromString(html, 'text/html');
    const first = parsed.head.firstElementChild;
    expect(first?.getAttribute('http-equiv')).toBe('Content-Security-Policy');
    const csp = first?.getAttribute('content') ?? '';
    const directives = new Map(
      csp.split(';').map((d) => {
        const [name = '', ...values] = d.trim().split(/\s+/);
        return [name, values] as const;
      }),
    );
    expect(directives.get('default-src')).toEqual(["'none'"]);
    expect(directives.get('connect-src')).toEqual(["'none'"]);
    expect(directives.get('img-src')).toEqual(['blob:']);
    for (const name of ['script-src', 'style-src-elem', 'font-src']) {
      expect(directives.get(name), name).toEqual([READER_URL]);
    }
  });

  it('ビルドの base が reader のパスと同じ', () => {
    expect(siteConfig.base).toBe(READER_BASE_PATH);
  });
});

describe('findSendMessage', () => {
  const target = { ext: 'a'.repeat(32), key: '0'.repeat(32) };

  it('chrome、chrome.runtime、chrome.runtime.sendMessage のどれかがなければ null（no-extension にする）', () => {
    expect(findSendMessage({})).toBeNull();
    expect(findSendMessage({ chrome: {} })).toBeNull();
    expect(findSendMessage({ chrome: { runtime: {} } })).toBeNull();
    expect(findSendMessage({ chrome: { runtime: { sendMessage: 'x' } } })).toBeNull();
  });

  it('sendMessage をコールバックの形で呼び、応答で解決する', async () => {
    const runtime = {
      lastError: undefined as { message: string } | undefined,
      sendMessage(extId: string, message: unknown, callback: (r: unknown) => void): void {
        callback({ extId, message });
      },
    };
    const send = findSendMessage({ chrome: { runtime } });
    if (send === null) throw new Error('sendMessage が見つからない');
    await expect(send(target.ext, { type: 'getDocument', key: target.key })).resolves.toEqual({
      extId: target.ext,
      message: { type: 'getDocument', key: target.key },
    });
  });

  it('chrome.runtime.lastError があれば、その文言で拒否する', async () => {
    const runtime = {
      lastError: undefined as { message: string } | undefined,
      sendMessage(_extId: string, _message: unknown, callback: (r: unknown) => void): void {
        runtime.lastError = { message: 'Could not establish connection. Receiving end does not exist.' };
        callback(undefined);
        runtime.lastError = undefined;
      },
    };
    const send = findSendMessage({ chrome: { runtime } });
    if (send === null) throw new Error('sendMessage が見つからない');
    await expect(send(target.ext, { type: 'getDocument', key: target.key })).rejects.toThrow('Could not establish connection');
  });
});
