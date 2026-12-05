// 別行数式の「TeX をコピー」のボタンを作り、押されたら数式の TeX をクリップボードに書き、結果をボタンの文言で短い間だけ知らせる
// （設計書 7 章「KaTeX での描画とコピー」、9 章「表示の状態」の数式と「reader」、docs/dev/ui.md「文言」）。
// viewer のタブは reader が表示し終えると閉じるので、reader にも同じボタンを置く。そのため shared/dom に置く（ADR-0010）。

/** 「TeX をコピー」のボタンの文言（設計書 10 章「用語」）。 */
export const COPY_TEX_LABEL = 'TeX をコピー';

/** 結果を出しておく時間（ミリ秒）。 */
export const COPY_FEEDBACK_MS = 1500;
export const COPIED_LABEL = 'コピーしました';
export const COPY_FAILED_LABEL = 'コピーできませんでした';

export interface CopyTexDeps {
  writeText: (text: string) => Promise<void>;
  setTimeout?: (fn: () => void, ms: number) => unknown;
  clearTimeout?: (handle: unknown) => void;
}

/** onCopy（renderMath に渡す関数）を作る。 */
export function createCopyTex(deps: CopyTexDeps): (tex: string, button: HTMLButtonElement) => Promise<void> {
  const setTimer = deps.setTimeout ?? ((fn: () => void, ms: number) => globalThis.setTimeout(fn, ms));
  const clearTimer =
    deps.clearTimeout ??
    ((h: unknown) => {
      globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
    });
  const timers = new WeakMap<HTMLButtonElement, unknown>();

  const show = (button: HTMLButtonElement, label: string): void => {
    // 続けて押されても元の文言に戻すよう、戻す文言は固定にし、前のタイマーを止める。
    const previous = timers.get(button);
    if (previous !== undefined) clearTimer(previous);
    button.textContent = label;
    timers.set(
      button,
      setTimer(() => {
        button.textContent = COPY_TEX_LABEL;
        timers.delete(button);
      }, COPY_FEEDBACK_MS),
    );
  };

  return async (tex, button) => {
    try {
      await deps.writeText(tex);
    } catch {
      // 失敗の理由はコンソールにだけ出す（TeX の中身は出さない。docs/dev/security.md「秘密情報」）。
      console.warn('pdf2html: TeX をクリップボードに書けなかった');
      show(button, COPY_FAILED_LABEL);
      return;
    }
    show(button, COPIED_LABEL);
  };
}

/**
 * 別行数式の後ろに置く「TeX をコピー」のボタンを作る。TeX はボタンの属性に入れず、クリックの処理の中だけで持つ。
 * @param onCopy 押されたときに呼ぶ関数（createCopyTex で作ったもの）。
 */
export function createCopyTexButton(
  doc: Document,
  tex: string,
  onCopy: (tex: string, button: HTMLButtonElement) => void,
): HTMLButtonElement {
  const button = doc.createElement('button');
  button.type = 'button';
  button.className = 'copy-tex';
  button.textContent = COPY_TEX_LABEL;
  button.addEventListener('click', () => {
    onCopy(tex, button);
  });
  return button;
}
