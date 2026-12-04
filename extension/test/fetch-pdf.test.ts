// PDF の取得（設計書 7 章「ワンクリック変換」の 4、7、6 章「上限」、14 章「安全性」）。
// 通信のモックは、応答を順に積み、足りなくなったら失敗する形にする（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { FetchError, fetchPdf, hasPdfHeader } from '../src/viewer/fetch-pdf.ts';

const enc = new TextEncoder();

/** chunks を順に返す ReadableStream と、読まれたチャンクの数（先読みしない）。 */
function streamOf(chunks: Uint8Array[]): { body: ReadableStream<Uint8Array>; pulled: () => number } {
  let i = 0;
  const body = new ReadableStream<Uint8Array>({
    pull(controller) {
      const c = chunks[i];
      i += 1;
      if (c === undefined) controller.close();
      else controller.enqueue(c);
    },
  }, { highWaterMark: 0 }); // 読まれたときだけ pull させ、読んだチャンクの数を数えられるようにする。
  return { body, pulled: () => i };
}

/** 積んだ応答を順に返す fetch。足りなくなったら失敗する。 */
function queuedFetch(responses: Response[]): typeof fetch {
  return (() => {
    const r = responses.shift();
    if (r === undefined) throw new Error('予期しない fetch');
    return Promise.resolve(r);
  }) as typeof fetch;
}

function response(body: ReadableStream<Uint8Array> | null, init: ResponseInit & { url?: string } = {}): Response {
  const r = new Response(body, init);
  if (init.url !== undefined) Object.defineProperty(r, 'url', { value: init.url });
  return r;
}

const SRC = new URL('https://example.com/a.pdf');

describe('hasPdfHeader', () => {
  it('先頭の 1024 バイトの中に %PDF- があれば true にする（前に空白があっても）', () => {
    const bytes = new Uint8Array(2000);
    bytes.set(enc.encode('%PDF-1.5'), 1000);
    expect(hasPdfHeader(bytes)).toBe(true);
  });

  it('%PDF- が 1024 バイトより後ろにしかなければ false にする', () => {
    const bytes = new Uint8Array(2000);
    bytes.set(enc.encode('%PDF-1.5'), 1020);
    expect(hasPdfHeader(bytes)).toBe(false);
  });
});

describe('fetchPdf（セキュリティ）', () => {
  it('PDF の応答を最後まで読んで返す', async () => {
    const { body } = streamOf([enc.encode('%PDF-1.7\n'), enc.encode('rest')]);
    const bytes = await fetchPdf(SRC, { fetch: queuedFetch([response(body, { url: SRC.href })]) });
    expect(new TextDecoder().decode(bytes)).toBe('%PDF-1.7\nrest');
  });

  it('先頭の 1024 バイトに %PDF- がない応答は、1024 バイトを読んだところで取得をやめる', async () => {
    const chunk = new Uint8Array(1024).fill(0x41);
    const { body, pulled } = streamOf([chunk, chunk, chunk, chunk]);
    await expect(fetchPdf(SRC, { fetch: queuedFetch([response(body)]) })).rejects.toMatchObject({
      kind: 'not-pdf',
    });
    expect(pulled()).toBe(1);
  });

  it('Content-Length が上限を超えれば、本体を読まずに too-large にする', async () => {
    const { body, pulled } = streamOf([enc.encode('%PDF-')]);
    const r = response(body, { headers: { 'Content-Length': '2000' } });
    await expect(fetchPdf(SRC, { fetch: queuedFetch([r]), maxBytes: 1000 })).rejects.toMatchObject({
      kind: 'too-large',
    });
    expect(pulled()).toBe(0);
  });

  it('受け取ったバイト数が上限を超えれば too-large にする（Content-Length を偽っても）', async () => {
    const big = new Uint8Array(1500);
    big.set(enc.encode('%PDF-'));
    const { body } = streamOf([big]);
    const r = response(body, { headers: { 'Content-Length': '10' } });
    await expect(fetchPdf(SRC, { fetch: queuedFetch([r]), maxBytes: 1000 })).rejects.toMatchObject({
      kind: 'too-large',
    });
  });

  it('HTTP のエラーはステータスコードを持つ http にする', async () => {
    const r = response(null, { status: 404 });
    const e = await fetchPdf(SRC, { fetch: queuedFetch([r]) }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(FetchError);
    expect(e).toMatchObject({ kind: 'http', status: 404 });
  });

  it('リダイレクトの先が https から http に変わったら downgrade にする', async () => {
    const { body } = streamOf([enc.encode('%PDF-')]);
    const r = response(body, { url: 'http://example.com/a.pdf' });
    await expect(fetchPdf(SRC, { fetch: queuedFetch([r]) })).rejects.toMatchObject({ kind: 'downgrade' });
  });

  it('リダイレクトの先が許さないスキームなら invalid-redirect にし、本体を取り消す', async () => {
    let cancelled = false;
    const body = new ReadableStream<Uint8Array>({
      cancel() {
        cancelled = true;
      },
    });
    const r = response(body, { url: 'ftp://example.com/a.pdf' });
    await expect(fetchPdf(SRC, { fetch: queuedFetch([r]) })).rejects.toMatchObject({ kind: 'invalid-redirect' });
    expect(cancelled).toBe(true);
  });

  it('fetch が投げたら network にする', async () => {
    const failing = (() => Promise.reject(new TypeError('Failed to fetch'))) as typeof fetch;
    await expect(fetchPdf(SRC, { fetch: failing })).rejects.toMatchObject({ kind: 'network' });
  });

  it('リファラーを送らない', async () => {
    let seen: RequestInit | undefined;
    const spy = ((_: string, init?: RequestInit) => {
      seen = init;
      return Promise.resolve(response(streamOf([enc.encode('%PDF-')]).body));
    }) as typeof fetch;
    await fetchPdf(SRC, { fetch: spy });
    expect(seen?.referrerPolicy).toBe('no-referrer');
  });
});
