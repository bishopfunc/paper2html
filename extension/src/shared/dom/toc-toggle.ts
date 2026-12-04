// 狭い画面で、上部のバーの「目次」で目次を開け閉めする（設計書 9 章「表示の状態」の目次と「reader」、6 章「操作」）。
// viewer と GitHub Pages の reader が同じ動きにするため、shared/dom に置く（ADR-0008）。
// 広い画面では CSS が目次を本文の左に常に出し、「目次」のボタンを隠すので、ここでは開いているかだけを持つ。

/** 開いた目次を表す、body のクラス名。 */
export const TOC_OPEN_CLASS = 'toc-open';

/** 「目次」のボタンと目次をつなぐ。返す関数は目次を閉じ、つないだリスナーを外す。 */
export function setupTocToggle(button: HTMLButtonElement, nav: HTMLElement): () => void {
  const doc = button.ownerDocument;
  const abort = new AbortController();
  const { signal } = abort;
  const setOpen = (open: boolean): void => {
    doc.body.classList.toggle(TOC_OPEN_CLASS, open);
    button.setAttribute('aria-expanded', String(open));
  };
  const isOpen = (): boolean => button.getAttribute('aria-expanded') === 'true';

  button.addEventListener(
    'click',
    () => {
      setOpen(!isOpen());
    },
    { signal },
  );
  nav.addEventListener(
    'click',
    (event) => {
      // 項目のリンクを押したら、移った先の本文が目次に隠れないよう閉じる。
      if (event.target instanceof Element && event.target.closest('a') !== null) setOpen(false);
    },
    { signal },
  );
  doc.addEventListener(
    'keydown',
    (event) => {
      if (event.key !== 'Escape' || !isOpen()) return;
      setOpen(false);
      button.focus();
    },
    { signal },
  );
  return () => {
    setOpen(false);
    abort.abort();
  };
}
