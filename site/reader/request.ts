// reader が viewer に中身を求め、結果を分け、画面の文言を決める（設計書 6 章「viewer と reader」、13 章の reader の行）。
// chrome.runtime.sendMessage は呼び出し側から渡し、単体テストで偽物に差し替える。

import type { GetDocumentRequest } from '../../extension/src/shared/reader-messages.ts';

/** reader が応答を待つ時間（ミリ秒。設計書 6 章「上限」）。 */
export const RESPONSE_TIMEOUT_MS = 10_000;

/** chrome.runtime.sendMessage を Promise で包んだもの。chrome.runtime.lastError は拒否にする。 */
export type SendMessage = (extId: string, message: GetDocumentRequest) => Promise<unknown>;

/** reader のエラーの状態にする理由（設計書 13 章）。 */
export type ReaderError = { kind: 'unavailable' } | { kind: 'no-extension' };

export type RequestResult = { kind: 'document'; data: unknown } | ReaderError;

/**
 * ページに chrome.runtime.sendMessage があれば、Promise で包んで返す。なければ null（13 章「reader から拡張に届かない」）。
 * Web のページの chrome.runtime は、externally_connectable で受け付ける拡張が入っているときだけある。
 * 返り値の Promise の形ではなく、どの版の Chrome でも動くコールバックの形で呼ぶ。
 * @param globalObj ページの globalThis（単体テストで偽物に差し替える）。
 */
export function findSendMessage(globalObj: object): SendMessage | null {
  const chromeObj: unknown = Reflect.get(globalObj, 'chrome');
  if (typeof chromeObj !== 'object' || chromeObj === null) return null;
  const runtime: unknown = Reflect.get(chromeObj, 'runtime');
  if (typeof runtime !== 'object' || runtime === null) return null;
  const send: unknown = Reflect.get(runtime, 'sendMessage');
  if (typeof send !== 'function') return null;
  return (extId: string, message: GetDocumentRequest) =>
    new Promise((resolve, reject) => {
      Reflect.apply(send, runtime, [
        extId,
        message,
        (response: unknown) => {
          const lastError: unknown = Reflect.get(runtime, 'lastError');
          if (typeof lastError === 'object' && lastError !== null) {
            const text: unknown = Reflect.get(lastError, 'message');
            reject(new Error(typeof text === 'string' ? text : ''));
            return;
          }
          resolve(response);
        },
      ]);
    });
}

/** 利用者に見せる文言（設計書 13 章。画面では「viewer」の語を使わない）。 */
export function readerErrorMessage(e: ReaderError): string {
  switch (e.kind) {
    case 'unavailable':
      return '論文を受け取れませんでした。変換したタブで『Web ページとして開く』をもう一度押してください。';
    case 'no-extension':
      return 'pdf2html の拡張に接続できませんでした。pdf2html を入れた Chrome で、変換したタブの『Web ページとして開く』を押してください。';
  }
}

/**
 * viewer に 1 回だけ中身を求める。応答の形はここでは確かめず、呼び出し側が parseReaderDocumentResponse で確かめる。
 * 応答が undefined（どの受け手も応答しない）、拒否、待つ時間を過ぎたときは unavailable にする。
 * 拒否には、chrome.runtime.lastError の「Could not establish connection. Receiving end does not exist.」も入れる。
 * Chromium はこの文言を、viewer のタブがない（閉じた、再読み込みして受け手がまだない）ときと、拡張の ID が違うときの
 * どちらにも出し、2 つを区別できない（Playwright の Chromium で 2026-12-04 に確かめた。docs/dev/e2e.md「reader」）。
 * 拡張を入れている利用者に入れ直しを促さないよう、no-extension は chrome.runtime.sendMessage がないとき
 * （呼び出し側の findSendMessage が null）だけにする（設計書 13 章）。
 */
export async function requestDocument(
  send: SendMessage,
  target: { ext: string; key: string },
  timeoutMs: number = RESPONSE_TIMEOUT_MS,
): Promise<RequestResult> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<RequestResult>((resolve) => {
    timer = setTimeout(() => {
      resolve({ kind: 'unavailable' });
    }, timeoutMs);
  });
  const request = (async (): Promise<RequestResult> => {
    try {
      const data = await send(target.ext, { type: 'getDocument', key: target.key });
      return data === undefined ? { kind: 'unavailable' } : { kind: 'document', data };
    } catch {
      return { kind: 'unavailable' };
    }
  })();
  try {
    return await Promise.race([request, timeout]);
  } finally {
    clearTimeout(timer);
  }
}
