// 開発の scripts が共有する、外部のコマンドの探し方と版の固定（docs/dev/security.md「プロセスとビルド」）。
// 外部のコマンドは、PATH の絶対パスのディレクトリだけから探し、絶対パスで呼ぶ。
// 作業フォルダに置かれた同じ名前の実行ファイルを先に実行しないため。

import { accessSync, constants, readFileSync, statSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';

export const repoRoot = join(import.meta.dirname, '..');

/** wasm-pack の版（cargo install --root .tools で入れる）。 */
export const WASM_PACK_VERSION = '0.15.1';
/** wasm-pack を入れる場所（.gitignore に入れる）。 */
export const toolsRoot = join(repoRoot, '.tools');
export const wasmPackPath = join(toolsRoot, 'bin', 'wasm-pack');

/** PATH の絶対パスのディレクトリから、実行できる name を探して絶対パスを返す。なければ null。 */
export function which(name: string): string | null {
  const dirs = (process.env['PATH'] ?? '').split(':').filter((d) => d !== '' && isAbsolute(d));
  for (const dir of dirs) {
    const candidate = join(dir, name);
    try {
      accessSync(candidate, constants.X_OK);
      // 同じ名前のディレクトリは実行の権限（検索の権限）を持つので、ファイルに限る。
      if (statSync(candidate).isFile()) return candidate;
    } catch {
      // 次のディレクトリを探す。
    }
  }
  return null;
}

/** rust-toolchain.toml の channel（Rust の版）。 */
export function rustChannel(): string {
  const text = readFileSync(join(repoRoot, 'rust-toolchain.toml'), 'utf8');
  const m = /^channel\s*=\s*"([^"]+)"/m.exec(text);
  if (m?.[1] === undefined) throw new Error('rust-toolchain.toml に channel がない');
  return m[1];
}
