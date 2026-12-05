// 「Web ページとして開く」で作る使い捨ての鍵を持ち、GitHub Pages の reader からの要求に 1 回だけ中身を返す（ADR-0008「渡し方」）。
// 中身を返した reader から表示し終えた知らせを受けたら、注入した onShown で viewer のタブを閉じさせる（ADR-0010）。
// chrome の API は呼び出し側から渡し、鍵の発行、期限、送り手の確かめ方を単体テストで確かめる。

import {
  DOCUMENT_SHOWN_TTL_MS,
  KEY_TTL_MS,
  READER_BASE_PATH,
  READER_ORIGIN,
  parseReaderToViewerMessage,
  type GetDocumentResponse,
  type ReaderDocument,
} from '../shared/reader-messages.ts';

/** 鍵のバイト数（128 ビット）。 */
const KEY_BYTES = 16;
/** 同時に持つ鍵の数。押すたびに新しい鍵を作り、前の鍵と中身は捨てる（設計書 6 章「viewer と reader」の 2）。 */
const MAX_PENDING_KEYS = 1;
/** 使い終えたか期限の切れた鍵を覚えておく数（unavailable を返すため）。 */
const MAX_SPENT_KEYS = 64;

/** chrome.runtime.MessageSender のうち、確かめに使う部分。 */
export interface ReaderSender {
  origin?: string | undefined;
  url?: string | undefined;
}

export interface ReaderBridgeDeps {
  /** 乱数でバイト列を埋める（本物は crypto.getRandomValues）。 */
  fillRandom: (bytes: Uint8Array<ArrayBuffer>) => void;
  now: () => number;
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
  /** document を返した reader が表示し終えたと知らせたときに呼ぶ（本物は viewer のタブを閉じる。ADR-0010）。 */
  onShown: () => void;
}

interface Pending {
  doc: ReaderDocument;
  expiresAt: number;
  timer: unknown;
}

function toHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

/**
 * 送り手が reader か。オリジンと、URL のオリジンとパスを確かめる。
 * externally_connectable で受け付けるのも reader のパスの下（/pdf2html_chrome_extension/reader/*）だけだが、
 * manifest の誤りや Chrome の照合の違いに備えて、ここでも reader のパスの外のページには渡さない。
 */
export function isReaderSender(sender: ReaderSender): boolean {
  if (sender.origin !== READER_ORIGIN || sender.url === undefined) return false;
  let url: URL;
  try {
    url = new URL(sender.url);
  } catch {
    return false;
  }
  return url.origin === READER_ORIGIN && url.pathname.startsWith(READER_BASE_PATH);
}

/** 鍵と中身を持ち、reader からの要求に答える。 */
export class ReaderBridge {
  private readonly deps: ReaderBridgeDeps;
  private readonly pending = new Map<string, Pending>();
  private readonly spent: string[] = [];
  /**
   * document を返した鍵と、返した時刻。documentShown を 1 回だけ受け付けるために覚える。
   * 鍵は同時に 1 つだけ持つので、覚えるのも直近の 1 つだけにする。
   */
  private delivered: { key: string; at: number } | null = null;

  constructor(deps: ReaderBridgeDeps) {
    this.deps = deps;
  }

  /** 中身を預け、使い捨ての鍵を返す。期限を過ぎたら中身を手放す。 */
  issue(doc: ReaderDocument): string {
    const bytes = new Uint8Array(KEY_BYTES);
    this.deps.fillRandom(bytes);
    const key = toHex(bytes);
    // 前の鍵の document を受け取った reader が描いている間に押し直したとき、その reader の知らせで閉じると、
    // 新しい鍵の reader が中身を求める相手がいなくなる。新しい鍵を作ったら、前の鍵の知らせでは閉じない（設計書 6 章）。
    this.delivered = null;
    while (this.pending.size >= MAX_PENDING_KEYS) {
      const oldest = this.pending.keys().next();
      if (oldest.done === true) break;
      this.expire(oldest.value);
    }
    const timer = this.deps.setTimeout(() => {
      this.expire(key);
    }, KEY_TTL_MS);
    this.pending.set(key, { doc, expiresAt: this.deps.now() + KEY_TTL_MS, timer });
    return key;
  }

  /** 鍵と中身を捨てる（reader のタブを開けなかったとき。設計書 13 章）。 */
  revoke(key: string): void {
    this.expire(key);
  }

  /**
   * reader からのメッセージに答える。答えるべきでなければ null（応答しない）。
   * 送り手が reader でないか、形が違うか、知らない鍵なら応答しない。
   * viewer のタブが複数あるとき、鍵を持たない viewer が先に応答すると、鍵を持つ viewer の応答が捨てられるため。
   * documentShown には応答せず、受け付けたときだけ onShown を呼ぶ（ADR-0010）。
   */
  handle(message: unknown, sender: ReaderSender): GetDocumentResponse | null {
    if (!isReaderSender(sender)) return null;
    const request = parseReaderToViewerMessage(message);
    if (request === null) return null;
    if (request.type === 'documentShown') {
      this.acceptShown(request.key);
      return null;
    }
    const entry = this.pending.get(request.key);
    if (entry === undefined) return this.spent.includes(request.key) ? { type: 'unavailable' } : null;
    // タイマーが遅れても、期限を過ぎた鍵では渡さない。
    const now = this.deps.now();
    const expired = now > entry.expiresAt;
    this.expire(request.key);
    if (expired) return { type: 'unavailable' };
    this.delivered = { key: request.key, at: now };
    return { type: 'document', doc: entry.doc };
  }

  /**
   * document を返した鍵の知らせで、返してから期限の内の最初の 1 回だけ onShown を呼ぶ。
   * ほかの鍵（作っていない鍵、返していない鍵、ほかの viewer のタブの鍵）では閉じない。
   */
  private acceptShown(key: string): void {
    const delivered = this.delivered;
    if (delivered?.key !== key) return;
    this.delivered = null;
    if (this.deps.now() - delivered.at > DOCUMENT_SHOWN_TTL_MS) return;
    this.deps.onShown();
  }

  /** chrome.runtime.onMessageExternal に渡す関数。応答は同期で返すので false を返す。 */
  listener(): (message: unknown, sender: ReaderSender, sendResponse: (response: GetDocumentResponse) => void) => false {
    return (message, sender, sendResponse) => {
      const response = this.handle(message, sender);
      if (response !== null) sendResponse(response);
      return false;
    };
  }

  private expire(key: string): void {
    const entry = this.pending.get(key);
    if (entry === undefined) return;
    this.deps.clearTimeout(entry.timer);
    this.pending.delete(key);
    this.spent.push(key);
    if (this.spent.length > MAX_SPENT_KEYS) this.spent.shift();
  }
}
