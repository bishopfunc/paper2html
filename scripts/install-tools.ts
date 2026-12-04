// wasm-pack を固定の版で .tools/ に入れる（npm run setup から呼ぶ）。
// npm の wasm-pack は、取得に使う依存（tar）に既知の脆弱性があった（npm audit、2026-12-04）ので、cargo install で入れる。
// 利用者の ~/.cargo/bin を書き換えないよう、--root でリポジトリの中に入れる。
// 使い方：node scripts/install-tools.ts

import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { WASM_PACK_VERSION, repoRoot, toolsRoot, wasmPackPath, which } from './tools.ts';

function installedVersion(): string | null {
  if (!existsSync(wasmPackPath)) return null;
  return execFileSync(wasmPackPath, ['--version'], { encoding: 'utf8' }).trim();
}

if (installedVersion() === `wasm-pack ${WASM_PACK_VERSION}`) {
  process.exit(0);
}
const cargo = which('cargo');
if (cargo === null) {
  console.error('install-tools: cargo が見つかりません。rustup を入れてください。');
  process.exit(1);
}
execFileSync(
  cargo,
  ['install', 'wasm-pack', '--locked', '--version', WASM_PACK_VERSION, '--root', toolsRoot],
  { cwd: repoRoot, stdio: 'inherit' },
);
