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

  it('取得を終えたら制限時間の時計を止める', async () => {
    const clock = new FakeClock();
    const { body } = streamOf([enc.encode('%PDF-1.7')]);
    await fetchPdf(SRC, { fetch: queuedFetch([response(body)]), ...clock.options() });
    expect(clock.cleared).toBe(1);
  });
});

/** setTimeout を記録し、テストが fire() で進める時計。 */
class FakeClock {
  pending: (() => void)[] = [];
  delays: number[] = [];
  cleared = 0;
  options() {
    return {
      setTimeout: (fn: () => void, ms: number): unknown => {
        this.pending.push(fn);
        this.delays.push(ms);
        return this.pending.length;
      },
      clearTimeout: (): void => {
        this.cleared += 1;
      },
    };
  }
  fire(): void {
    for (const fn of this.pending.splice(0)) fn();
  }
}

/** 中断の signal を受けたら拒否する fetch（ブラウザの fetch と同じく、AbortError で拒否する）。 */
function hangingFetch(): typeof fetch {
  return ((_: string, init?: RequestInit) =>
    new Promise<Response>((_resolve, reject) => {
      init?.signal?.addEventListener('abort', () => {
        reject(new DOMException('aborted', 'AbortError'));
      });
    })) as typeof fetch;
}

describe('fetchPdf（制限時間）', () => {
  it('既定の制限時間は 60 秒にする', async () => {
    const clock = new FakeClock();
    const promise = fetchPdf(SRC, { fetch: hangingFetch(), ...clock.options() });
    expect(clock.delays).toEqual([60_000]);
    clock.fire();
    await expect(promise).rejects.toMatchObject({ kind: 'network' });
  });

  it('応答が届く前に制限時間を過ぎたら、取得をやめて network にする', async () => {
    const clock = new FakeClock();
    const promise = fetchPdf(SRC, { fetch: hangingFetch(), timeoutMs: 5, ...clock.options() });
    clock.fire();
    await expect(promise).rejects.toMatchObject({ kind: 'network' });
  });

  it('本体を読む途中で制限時間を過ぎたら、取得をやめて network にする', async () => {
    const clock = new FakeClock();
    let first = true;
    const slow = ((_: string, init?: RequestInit) => {
      const body = new ReadableStream<Uint8Array>(
        {
          pull(controller) {
            if (first) {
              first = false;
              controller.enqueue(enc.encode('%PDF-1.7'));
              return undefined;
            }
            // 2 つ目のチャンクは届かず、中断されたらストリームを失敗させる（ブラウザの fetch の本体と同じ）。
            return new Promise<void>((resolve) => {
              const fail = (): void => {
                controller.error(new DOMException('aborted', 'AbortError'));
                resolve();
              };
              if (init?.signal?.aborted === true) fail();
              else init?.signal?.addEventListener('abort', fail);
            });
          },
        },
        { highWaterMark: 0 },
      );
      return Promise.resolve(response(body));
    }) as typeof fetch;
    const promise = fetchPdf(SRC, { fetch: slow, ...clock.options() });
    await Promise.resolve();
    clock.fire();
    await expect(promise).rejects.toMatchObject({ kind: 'network' });
  });
});

describe('fetchPdf（進み具合）', () => {
  it('チャンクを受け取るたびに、受け取ったバイト数と Content-Length の全体のバイト数で onProgress を呼ぶ', async () => {
    const { body } = streamOf([enc.encode('%PDF-1.7\n'), enc.encode('rest')]);
    const r = response(body, { headers: { 'Content-Length': '13' } });
    const calls: [number, number | null][] = [];
    await fetchPdf(SRC, {
      fetch: queuedFetch([r]),
      onProgress: (received, total) => {
        calls.push([received, total]);
      },
    });
    expect(calls).toEqual([
      [9, 13],
      [13, 13],
    ]);
  });

  it('Content-Length がないか、整数でないか、0 のときは、全体のバイト数を null にする', async () => {
    // 上限を超える Content-Length は、本体を読む前に too-large になる（上の「セキュリティ」のテスト）。
    for (const length of [null, 'abc', '1.5', '0']) {
      const { body } = streamOf([enc.encode('%PDF-1.7\n')]);
      const headers: Record<string, string> = length === null ? {} : { 'Content-Length': length };
      const calls: [number, number | null][] = [];
      await fetchPdf(SRC, {
        fetch: queuedFetch([response(body, { headers })]),
        onProgress: (received, total) => {
          calls.push([received, total]);
        },
      });
      expect(calls).toEqual([[9, null]]);
    }
  });

  it('Content-Encoding のある応答では、Content-Length を全体のバイト数にせず null にする', async () => {
    // gzip の応答の Content-Length は圧縮した大きさで、受け取る本体（展開したあと）より小さい。
    const { body } = streamOf([enc.encode('%PDF-1.7\n'), enc.encode('rest')]);
    const r = response(body, { headers: { 'Content-Length': '5', 'Content-Encoding': 'gzip' } });
    const calls: [number, number | null][] = [];
    await fetchPdf(SRC, {
      fetch: queuedFetch([r]),
      onProgress: (received, total) => {
        calls.push([received, total]);
      },
    });
    expect(calls).toEqual([
      [9, null],
      [13, null],
    ]);
  });

  it('受け取ったバイト数が Content-Length を超えたら、全体のバイト数を null にする', async () => {
    const { body } = streamOf([enc.encode('%PDF-1.7\n'), enc.encode('rest')]);
    const r = response(body, { headers: { 'Content-Length': '10' } });
    const calls: [number, number | null][] = [];
    await fetchPdf(SRC, {
      fetch: queuedFetch([r]),
      onProgress: (received, total) => {
        calls.push([received, total]);
      },
    });
    expect(calls).toEqual([
      [9, 10],
      [13, null],
    ]);
  });

  it('受け取ったバイト数が上限を超えたチャンクでは onProgress を呼ばない', async () => {
    const { body } = streamOf([enc.encode('%PDF-1.7\n'), new Uint8Array(1500)]);
    const calls: number[] = [];
    await expect(
      fetchPdf(SRC, {
        fetch: queuedFetch([response(body)]),
        maxBytes: 1000,
        onProgress: (received) => {
          calls.push(received);
        },
      }),
    ).rejects.toMatchObject({ kind: 'too-large' });
    expect(calls).toEqual([9]);
  });
});
