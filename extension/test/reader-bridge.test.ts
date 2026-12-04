// 使い捨ての鍵の発行と、reader からの要求への応答（ADR-0008「渡し方」）。
// 乱数、時刻、タイマーはこのファイルの偽物に差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { KEY_TTL_MS, type ReaderDocument } from '../src/shared/reader-messages.ts';
import { ReaderBridge, isReaderSender, type ReaderSender } from '../src/viewer/reader-bridge.ts';

const READER: ReaderSender = {
  origin: 'https://bishopfunc.github.io',
  url: 'https://bishopfunc.github.io/pdf2html_chrome_extension/reader/#ext=x&key=y',
};

const DOC: ReaderDocument = { title: 't', authors: '', lang: 'en', toc: [], html: '<p>x</p>', images: [] };

function setup() {
  let now = 1000;
  let seed = 0;
  const timers = new Map<number, () => void>();
  let nextTimer = 0;
  const bridge = new ReaderBridge({
    fillRandom: (bytes) => {
      seed += 1;
      bytes.fill(seed);
    },
    now: () => now,
    setTimeout: (fn) => {
      nextTimer += 1;
      timers.set(nextTimer, fn);
      return nextTimer;
    },
    clearTimeout: (h) => {
      timers.delete(h as number);
    },
  });
  return {
    bridge,
    advance: (ms: number) => {
      now += ms;
    },
    fireTimers: () => {
      for (const fn of [...timers.values()]) fn();
    },
    timers,
  };
}

describe('ReaderBridge', () => {
  it('鍵は 128 ビットを小文字の 16 進 32 文字にしたもの', () => {
    const { bridge } = setup();
    expect(bridge.issue(DOC)).toBe('01'.repeat(16));
  });

  it('reader から正しい鍵で求められたら、1 回だけ中身を返し、2 回目は unavailable', () => {
    const { bridge, timers } = setup();
    const key = bridge.issue(DOC);
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'document', doc: DOC });
    expect(timers.size).toBe(0);
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'unavailable' });
  });

  it('期限を過ぎた鍵では渡さない（タイマーが遅れても）', () => {
    const { bridge, advance } = setup();
    const key = bridge.issue(DOC);
    advance(KEY_TTL_MS + 1);
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'unavailable' });
  });

  it('期限のタイマーで中身を手放す', () => {
    const { bridge, fireTimers } = setup();
    const key = bridge.issue(DOC);
    fireTimers();
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'unavailable' });
  });

  it('知らない鍵には応答しない（ほかの viewer のタブが持つ鍵かもしれないため）', () => {
    const { bridge } = setup();
    bridge.issue(DOC);
    expect(bridge.handle({ type: 'getDocument', key: 'f'.repeat(32) }, READER)).toBeNull();
  });

  it('reader でない送り手と、形の違うメッセージには応答せず、鍵を使い終えたことにもしない', () => {
    const { bridge } = setup();
    const key = bridge.issue(DOC);
    const others: ReaderSender[] = [
      { origin: 'https://evil.example', url: READER.url },
      { origin: READER.origin, url: 'https://bishopfunc.github.io/pdf2html_chrome_extension/other/' },
      { origin: READER.origin, url: 'https://bishopfunc.github.io/other_repo/reader/' },
      { origin: READER.origin, url: 'https://evil.example/pdf2html_chrome_extension/reader/' },
      { origin: READER.origin },
      { origin: READER.origin, url: 'not a url' },
      {},
    ];
    for (const sender of others) expect(bridge.handle({ type: 'getDocument', key }, sender)).toBeNull();
    expect(bridge.handle({ type: 'getDocument', key: `F${key.slice(1)}` }, READER)).toBeNull();
    expect(bridge.handle({ type: 'getDocument', key, extra: true }, READER)).toBeNull();
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'document', doc: DOC });
  });

  it('押し直して新しい鍵を作ると、前の鍵と中身は捨てる', () => {
    const { bridge } = setup();
    const keys = [0, 1].map(() => bridge.issue(DOC));
    expect(bridge.handle({ type: 'getDocument', key: keys[0] }, READER)).toEqual({ type: 'unavailable' });
    expect(bridge.handle({ type: 'getDocument', key: keys[1] }, READER)).toEqual({ type: 'document', doc: DOC });
  });

  it('listener は応答を同期で送り、応答しないときは sendResponse を呼ばない', () => {
    const { bridge } = setup();
    const key = bridge.issue(DOC);
    const listener = bridge.listener();
    const sent: unknown[] = [];
    expect(listener({ type: 'getDocument', key: 'e'.repeat(32) }, READER, (r) => sent.push(r))).toBe(false);
    expect(sent).toEqual([]);
    listener({ type: 'getDocument', key }, READER, (r) => sent.push(r));
    expect(sent).toEqual([{ type: 'document', doc: DOC }]);
  });
});

describe('isReaderSender', () => {
  it('reader のオリジンで、パスが reader の下のときだけ真', () => {
    expect(isReaderSender(READER)).toBe(true);
    expect(isReaderSender({ origin: READER.origin, url: 'https://bishopfunc.github.io/pdf2html_chrome_extension/reader' })).toBe(false);
    expect(isReaderSender({ origin: 'https://bishopfunc.github.io.evil.example', url: READER.url })).toBe(false);
  });
});
