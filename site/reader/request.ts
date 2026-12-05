// reader が viewer に中身を求め、結果を分け、画面の文言を決める（設計書 6 章「viewer と reader」、13 章の reader の行）。
// 表示し終えたら viewer に知らせ、viewer のタブを閉じさせる（ADR-0010）。
// chrome.runtime.sendMessage は呼び出し側から渡し、単体テストで偽物に差し替える。

import {
  parseReaderDocumentResponse,
  type ReaderDocument,
  type ReaderToViewerMessage,
} from '../../extension/src/shared/reader-messages.ts';

/** reader が応答を待つ時間（ミリ秒。設計書 6 章「上限」）。 */
export const RESPONSE_TIMEOUT_MS = 10_000;

/** chrome.runtime.sendMessage を Promise で包んだもの。chrome.runtime.lastError は拒否にする。 */
export type SendMessage = (extId: string, message: ReaderToViewerMessage) => Promise<unknown>;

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
  return (extId: string, message: ReaderToViewerMessage) =>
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

/**
 * 利用者に見せる文言（設計書 13 章。画面では「viewer」の語を使わない）。
 * 表示できた後は変換したタブが閉じているので、「Web ページとして開く」ではなく、元の PDF のタブのアイコンを案内する（ADR-0010）。
 */
export function readerErrorMessage(e: ReaderError): string {
  switch (e.kind) {
    case 'unavailable':
      return '論文を受け取れませんでした。PDF のタブで pdf2html のアイコンをもう一度押してください。';
    case 'no-extension':
      return 'pdf2html の拡張に接続できませんでした。pdf2html を入れた Chrome で PDF を開き、pdf2html のアイコンを押してください。';
  }
}

/**
 * 表示し終えたことを viewer に 1 回だけ知らせる（設計書 6 章「viewer と reader」の 7、ADR-0010）。
 * viewer は応答しないので、応答は待たない。viewer がもうない、応答がないまま閉じたなどの拒否と同期の例外は捨てる。
 * findSendMessage の包みはコールバックで chrome.runtime.lastError を読むので、「Unchecked runtime.lastError」も出ない。
 */
export function notifyShown(send: SendMessage, target: { ext: string; key: string }): void {
  try {
    send(target.ext, { type: 'documentShown', key: target.key }).catch(() => undefined);
  } catch {
    // 知らせが届かなくても viewer が残るだけで、表示は続けられる。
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

/** receiveAndShow に渡す、ページの状態と画面の操作（単体テストで偽物に差し替える）。 */
export interface ReceiveDeps {
  /** URL のフラグメントから読んだ拡張の ID と鍵。読めなければ null。 */
  fragment: { ext: string; key: string } | null;
  /** ほかのページの枠（iframe）の中で開かれたか。 */
  inFrame: boolean;
  /** findSendMessage の結果。 */
  send: SendMessage | null;
  /** 検査を通った中身を表示する。本文の HTML が許可リストの検査を通らなければ、表示せずに false を返す。 */
  showDocument: (doc: ReaderDocument) => boolean;
  showError: (e: ReaderError) => void;
  /** 理由をコンソールにだけ出す。中身の文字列は渡さない（設計書 13 章）。 */
  warn: (message: string) => void;
  timeoutMs?: number;
}

/**
 * viewer に中身を求め、確かめて表示し、表示できたときだけ documentShown を送る（設計書 6 章「viewer と reader」、ADR-0010）。
 * 13 章の reader の行のどれになっても documentShown を送らない。
 * 落ちたときに viewer のタブを残し、そこから開き直せるようにするため。
 */
export async function receiveAndShow(deps: ReceiveDeps): Promise<void> {
  // ほかのページの枠（iframe）の中では、中身を求めない。meta の CSP では frame-ancestors を使えず枠に入れることは
  // 止められないので、同じオリジン（https://bishopfunc.github.io の別のリポジトリのページ）の親が reader を枠に入れ、
  // 受け取った中身を読むことを、ここで防ぐ（設計書 12 章「reader の公開」）。
  if (deps.inFrame) {
    deps.warn('reader: 枠の中では中身を求めない');
    deps.showError({ kind: 'unavailable' });
    return;
  }
  const fragment = deps.fragment;
  if (fragment === null) {
    deps.showError({ kind: 'unavailable' });
    return;
  }
  const send = deps.send;
  if (send === null) {
    deps.showError({ kind: 'no-extension' });
    return;
  }
  const result = await requestDocument(send, fragment, deps.timeoutMs);
  if (result.kind !== 'document') {
    deps.showError(result);
    return;
  }
  const response = parseReaderDocumentResponse(result.data);
  if (response?.type !== 'document') {
    deps.warn(response === null ? 'reader: 応答が検査を通らなかった' : 'reader: 鍵が期限切れか使用済み');
    deps.showError({ kind: 'unavailable' });
    return;
  }
  if (!deps.showDocument(response.doc)) {
    deps.warn('reader: 本文の HTML が許可リストの検査を通らなかった');
    deps.showError({ kind: 'unavailable' });
    return;
  }
  notifyShown(send, fragment);
}
