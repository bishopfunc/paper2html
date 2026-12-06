// 使い捨ての鍵の発行と、reader からの要求への応答（ADR-0008「渡し方」）と、表示し終えた知らせで閉じること（ADR-0010）。
// 乱数、時刻、タイマーはこのファイルの偽物に差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { DOCUMENT_SHOWN_TTL_MS, KEY_TTL_MS, type ReaderDocument } from '../src/shared/reader-messages.ts';
import { ReaderBridge, isReaderSender, type ReaderSender } from '../src/viewer/reader-bridge.ts';

const READER: ReaderSender = {
  origin: 'https://bishopfunc.github.io',
  url: 'https://bishopfunc.github.io/paper2html/reader/#ext=x&key=y',
};

const DOC: ReaderDocument = {
  title: 't',
  authors: '',
  authorRows: [],
  lang: 'en',
  toc: [],
  html: '<p>x</p>',
  sizes: { body: 16, caption: 0.9375, table: 0.875 },
  images: [],
};

function setup() {
  let now = 1000;
  let seed = 0;
  const timers = new Map<number, () => void>();
  let nextTimer = 0;
  let shown = 0;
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
    onShown: () => {
      shown += 1;
    },
  });
  return {
    bridge,
    shownCount: () => shown,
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
      { origin: READER.origin, url: 'https://bishopfunc.github.io/paper2html/other/' },
      { origin: READER.origin, url: 'https://bishopfunc.github.io/other_repo/reader/' },
      { origin: READER.origin, url: 'https://evil.example/paper2html/reader/' },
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

describe('ReaderBridge の documentShown（ADR-0010）', () => {
  it('document を返した鍵の知らせで onShown を 1 回だけ呼び、応答は返さない', () => {
    const { bridge, shownCount } = setup();
    const key = bridge.issue(DOC);
    bridge.handle({ type: 'getDocument', key }, READER);
    expect(shownCount()).toBe(0);
    expect(bridge.handle({ type: 'documentShown', key }, READER)).toBeNull();
    expect(shownCount()).toBe(1);
    // 2 回目は受け付けない。
    bridge.handle({ type: 'documentShown', key }, READER);
    expect(shownCount()).toBe(1);
  });

  it('getDocument に応答しただけでは onShown を呼ばない', () => {
    const { bridge, shownCount } = setup();
    const key = bridge.issue(DOC);
    expect(bridge.handle({ type: 'getDocument', key }, READER)).toEqual({ type: 'document', doc: DOC });
    expect(shownCount()).toBe(0);
  });

  it('document を返していない鍵（作っただけの鍵、作っていない鍵、期限切れで unavailable を返した鍵）では呼ばない', () => {
    const { bridge, shownCount, advance } = setup();
    const issued = bridge.issue(DOC);
    bridge.handle({ type: 'documentShown', key: issued }, READER);
    bridge.handle({ type: 'documentShown', key: 'f'.repeat(32) }, READER);
    advance(KEY_TTL_MS + 1);
    expect(bridge.handle({ type: 'getDocument', key: issued }, READER)).toEqual({ type: 'unavailable' });
    bridge.handle({ type: 'documentShown', key: issued }, READER);
    expect(shownCount()).toBe(0);
  });

  it('document を返してから期限を過ぎた知らせでは呼ばない', () => {
    const { bridge, shownCount, advance } = setup();
    const key = bridge.issue(DOC);
    bridge.handle({ type: 'getDocument', key }, READER);
    advance(DOCUMENT_SHOWN_TTL_MS + 1);
    bridge.handle({ type: 'documentShown', key }, READER);
    expect(shownCount()).toBe(0);
  });

  it('期限ちょうどの知らせでは呼ぶ', () => {
    const { bridge, shownCount, advance } = setup();
    const key = bridge.issue(DOC);
    bridge.handle({ type: 'getDocument', key }, READER);
    advance(DOCUMENT_SHOWN_TTL_MS);
    bridge.handle({ type: 'documentShown', key }, READER);
    expect(shownCount()).toBe(1);
  });

  it('reader でない送り手と、形の違う知らせでは呼ばず、後の正しい知らせは受け付ける', () => {
    const { bridge, shownCount } = setup();
    const key = bridge.issue(DOC);
    bridge.handle({ type: 'getDocument', key }, READER);
    bridge.handle({ type: 'documentShown', key }, { origin: 'https://evil.example', url: READER.url });
    bridge.handle({ type: 'documentShown', key }, { origin: READER.origin, url: 'https://bishopfunc.github.io/other_repo/reader/' });
    bridge.handle({ type: 'documentShown', key, extra: true }, READER);
    bridge.handle({ type: 'documentShown', key: `F${key.slice(1)}` }, READER);
    expect(shownCount()).toBe(0);
    bridge.handle({ type: 'documentShown', key }, READER);
    expect(shownCount()).toBe(1);
  });

  it('document を返した後に新しい鍵を作ると、前の鍵の知らせでは呼ばず、新しい鍵の知らせで呼ぶ', () => {
    // 前の reader が描いている間に「Web ページとして開く」を押し直したとき、新しい reader が受け取る前に閉じないため。
    const { bridge, shownCount } = setup();
    const first = bridge.issue(DOC);
    bridge.handle({ type: 'getDocument', key: first }, READER);
    const second = bridge.issue(DOC);
    bridge.handle({ type: 'documentShown', key: first }, READER);
    expect(shownCount()).toBe(0);
    expect(bridge.handle({ type: 'getDocument', key: second }, READER)).toEqual({ type: 'document', doc: DOC });
    bridge.handle({ type: 'documentShown', key: second }, READER);
    expect(shownCount()).toBe(1);
  });

  it('listener は documentShown に sendResponse を呼ばない', () => {
    const { bridge, shownCount } = setup();
    const key = bridge.issue(DOC);
    const listener = bridge.listener();
    const sent: unknown[] = [];
    listener({ type: 'getDocument', key }, READER, (r) => sent.push(r));
    expect(listener({ type: 'documentShown', key }, READER, (r) => sent.push(r))).toBe(false);
    expect(sent).toHaveLength(1);
    expect(shownCount()).toBe(1);
  });
});

describe('isReaderSender', () => {
  it('reader のオリジンで、パスが reader の下のときだけ真', () => {
    expect(isReaderSender(READER)).toBe(true);
    expect(isReaderSender({ origin: READER.origin, url: 'https://bishopfunc.github.io/paper2html/reader' })).toBe(false);
    expect(isReaderSender({ origin: 'https://bishopfunc.github.io.evil.example', url: READER.url })).toBe(false);
  });
});
