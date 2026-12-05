// 狭い画面で、上部のバーの「目次」で目次を開け閉めする（設計書 9 章「表示の状態」の目次、6 章「操作」）。
// 本体は、GitHub Pages の reader と共有するため shared/dom/toc-toggle.ts に置く（ADR-0008）。

export { setupTocToggle, TOC_OPEN_CLASS } from '../shared/dom/toc-toggle.ts';
