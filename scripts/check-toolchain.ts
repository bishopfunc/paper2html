// npm run check と build の前に、PATH の cargo と rustc が rust-toolchain.toml の版か、wasm-pack が固定の版かを確かめる。
// Homebrew の rustc（/opt/homebrew/bin）が rustup の代理（~/.cargo/bin）より先に見つかると、
// rust-toolchain.toml が無視され、clippy の結果と wasm32 のターゲットの有無が手元ごとに変わるため。
// 使い方：node scripts/check-toolchain.ts

import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { WASM_PACK_VERSION, repoRoot, rustChannel, wasmPackPath, which } from './tools.ts';

function fail(message: string): never {
  console.error(`check-toolchain: ${message}`);
  process.exit(1);
}

const channel = rustChannel();
const rustc = which('rustc');
if (rustc === null) fail('rustc が見つかりません。rustup を入れてから npm run setup を流してください。');
const version = execFileSync(rustc, ['--version'], { cwd: repoRoot, encoding: 'utf8' }).trim();
if (!version.startsWith(`rustc ${channel} `)) {
  fail(
    [
      `PATH の rustc（${rustc}）が rust-toolchain.toml の ${channel} ではありません：${version}`,
      'Homebrew の rustc が rustup の代理より先に見つかっている可能性があります。',
      'シェルの設定で、PATH の先頭に $HOME/.cargo/bin を置いてください（例：export PATH="$HOME/.cargo/bin:$PATH"）。',
    ].join('\n'),
  );
}

if (!existsSync(wasmPackPath)) {
  fail(`wasm-pack がありません（${wasmPackPath}）。npm run setup を流してください。`);
}
const wasmPack = execFileSync(wasmPackPath, ['--version'], { cwd: repoRoot, encoding: 'utf8' }).trim();
if (wasmPack !== `wasm-pack ${WASM_PACK_VERSION}`) {
  fail(`wasm-pack の版が ${WASM_PACK_VERSION} ではありません：${wasmPack}。npm run setup を流してください。`);
}
