// 結合テストで、npm run build:wasm が作った extension/pkg/ の WASM を Node で読み込む（docs/dev/testing.md「テストの層」）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { initSync } from '../../pkg/pdf2html_wasm.js';

let ready = false;

/** WASM を 1 度だけ初期化する。 */
export function loadWasm(): void {
  if (ready) return;
  const bytes = readFileSync(join(import.meta.dirname, '..', '..', 'pkg', 'pdf2html_wasm_bg.wasm'));
  initSync({ module: bytes });
  ready = true;
}
