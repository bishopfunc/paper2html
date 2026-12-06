// リリースのタグ（v<版>）が、manifest.json、package.json、package-lock.json の version と一致するかを確かめる
// （docs/dev/git-workflow.md「リリース」、設計書 12 章「拡張のリリース」）。
// 使い方：node scripts/release-version.ts <タグ>（一致すれば版を標準出力に書き、食い違えば理由を書いて 1 で終わる）

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { repoRoot } from './tools.ts';

/** リリースのタグと比べる version の出どころ。 */
export interface ReleaseVersions {
  manifest: unknown;
  packageJson: unknown;
  packageLock: unknown;
  packageLockRoot: unknown;
}

// タグは major.minor.patch の 3 つの整数に限る。
// manifest の version は 1〜4 個の 0〜65535 の整数で、0 でない整数は 0 で始められず（Chrome の manifest の version の文書、2026-12-07 に読んだ）、
// package.json の version は semver なので 3 つの整数が要る。両方を満たす形に絞る。
const TAG_PATTERN = /^v(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})$/;

/** タグが正しい形なら版（先頭の v を除いたもの）を、そうでなければ null を返す。 */
export function versionFromTag(tag: string): string | null {
  const m = TAG_PATTERN.exec(tag);
  if (m === null) return null;
  if (m.slice(1).some((part) => Number(part) > 65535)) return null;
  return tag.slice(1);
}

/** 食い違いの理由の一覧を返す。空なら一致している。 */
export function releaseVersionErrors(tag: string, versions: ReleaseVersions): string[] {
  const version = versionFromTag(tag);
  if (version === null) {
    return [`タグ ${JSON.stringify(tag)} が v<major>.<minor>.<patch>（各 0〜65535、先頭に 0 を付けない）の形でない`];
  }
  const sources: [string, unknown][] = [
    ['extension/public/manifest.json の version', versions.manifest],
    ['package.json の version', versions.packageJson],
    ['package-lock.json の version', versions.packageLock],
    ['package-lock.json の packages[""].version', versions.packageLockRoot],
  ];
  return sources
    .filter(([, actual]) => actual !== version)
    .map(([name, actual]) => `${name}（${JSON.stringify(actual)}）がタグの版（${version}）と食い違う`);
}

function field(value: unknown, ...path: string[]): unknown {
  let cur = value;
  for (const key of path) {
    if (typeof cur !== 'object' || cur === null) return undefined;
    cur = Reflect.get(cur, key);
  }
  return cur;
}

function readJson(path: string): unknown {
  return JSON.parse(readFileSync(join(repoRoot, path), 'utf8'));
}

if (import.meta.main) {
  const tag = process.argv[2] ?? '';
  const lock = readJson('package-lock.json');
  const errors = releaseVersionErrors(tag, {
    manifest: field(readJson('extension/public/manifest.json'), 'version'),
    packageJson: field(readJson('package.json'), 'version'),
    packageLock: field(lock, 'version'),
    packageLockRoot: field(lock, 'packages', '', 'version'),
  });
  if (errors.length > 0) {
    for (const e of errors) console.error(`release-version: ${e}`);
    process.exit(1);
  }
  console.log(tag.slice(1));
}
