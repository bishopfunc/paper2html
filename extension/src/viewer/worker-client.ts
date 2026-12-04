// viewer から抽出 Worker を呼ぶ（設計書 6 章「viewer と抽出 Worker」）。
// Worker からの応答は shared/messages.ts で確かめ、形の違うものは捨てる。
// renderRegion の送り方（1 つずつ送る、時間切れで作り直して open で開き直す）は、設計書 7 章「描き方」とあわせて実装する。

import type { Extracted } from '../shared/layout.ts';
import { EXTRACT_TIMEOUT_MS } from '../shared/limits.ts';
import { parseWorkerResponse, type FailureKind, type PdfjsResources } from '../shared/messages.ts';

export class ExtractError extends Error {
  readonly kind: FailureKind | 'timeout';
  readonly limitItem: string | undefined;
  readonly limit: number | undefined;
  constructor(kind: FailureKind | 'timeout', limitItem?: string, limit?: number) {
    super(`抽出に失敗した: ${kind}`);
    this.kind = kind;
    this.limitItem = limitItem;
    this.limit = limit;
  }
}

export interface ExtractClientOptions {
  createWorker: () => Worker;
  timeoutMs?: number;
  setTimeout?: (fn: () => void, ms: number) => unknown;
  clearTimeout?: (handle: unknown) => void;
}

/** 抽出 Worker を 1 つ持ち、extract を送って extracted を待つ。 */
export class ExtractClient {
  private readonly worker: Worker;
  private readonly options: ExtractClientOptions;

  constructor(options: ExtractClientOptions) {
    this.options = options;
    // PDF の取得と並行して Worker と pdf.js の読み込みを始めるため、作った時点で Worker を起動する（設計書 7 章の 8）。
    this.worker = options.createWorker();
  }

  /** PDF を抽出する。pdf は transfer で移すので、呼び出し側は写しを渡す。 */
  extract(pdf: ArrayBuffer, resources: PdfjsResources): Promise<Extracted> {
    const setTimer = this.options.setTimeout ?? ((fn: () => void, ms: number) => globalThis.setTimeout(fn, ms));
    const clearTimer =
      this.options.clearTimeout ??
      ((h: unknown) => {
        globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
      });
    return new Promise<Extracted>((resolve, reject) => {
      let timer: unknown;
      let settled = false;
      const finish = (result: { ok: Extracted } | { error: ExtractError }): void => {
        if (settled) return;
        settled = true;
        if (timer !== undefined) clearTimer(timer);
        this.worker.removeEventListener('message', onMessage);
        this.worker.removeEventListener('messageerror', onError);
        this.worker.removeEventListener('error', onError);
        if ('ok' in result) resolve(result.ok);
        else reject(result.error);
      };
      const onMessage = (event: MessageEvent<unknown>): void => {
        const message = parseWorkerResponse(event.data, new Set());
        if (message === null) return;
        if (message.type === 'extracted') {
          finish({ ok: message.data });
        } else if (message.type === 'failed') {
          finish({ error: new ExtractError(message.kind, message.limitItem, message.limit) });
        }
      };
      const onError = (): void => {
        finish({ error: new ExtractError('parse') });
      };
      this.worker.addEventListener('message', onMessage);
      this.worker.addEventListener('messageerror', onError);
      this.worker.addEventListener('error', onError);
      timer = setTimer(() => {
        if (settled) return;
        // 応答を返さなくなった Worker を止める（設計書 6 章：圧縮爆弾や重い path への備え）。
        this.worker.terminate();
        finish({ error: new ExtractError('timeout') });
      }, this.options.timeoutMs ?? EXTRACT_TIMEOUT_MS);
      try {
        this.worker.postMessage({ type: 'extract', pdf, resources }, [pdf]);
      } catch {
        finish({ error: new ExtractError('parse') });
      }
    });
  }

  /** Worker を止める（描いていない図と画像にする数式がなくなったとき）。 */
  terminate(): void {
    this.worker.terminate();
  }
}
