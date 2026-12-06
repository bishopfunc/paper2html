// リリースのタグと manifest、package.json、package-lock.json の version を突き合わせる検査（scripts/release-version.ts、docs/dev/git-workflow.md「リリース」）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { releaseVersionErrors, versionFromTag } from '../../scripts/release-version.ts';
import { repoRoot } from '../../scripts/tools.ts';

const same = (v: string) => ({ manifest: v, packageJson: v, packageLock: v, packageLockRoot: v });

describe('versionFromTag', () => {
  it.each([
    ['v0.1.0', '0.1.0'],
    ['v1.2.3', '1.2.3'],
    ['v65535.0.10', '65535.0.10'],
  ])('%s から版 %s を取り出す', (tag, version) => {
    expect(versionFromTag(tag)).toBe(version);
  });

  it.each([
    '0.1.0',
    'v0.1',
    'v0.1.0.0',
    'v01.0.0',
    'v0.1.0-beta',
    'v65536.0.0',
    'v0.1.0\n',
    'v1.2.3; rm -rf /',
    '',
  ])('%j は v<major>.<minor>.<patch> の形でないので拒む', (tag) => {
    expect(versionFromTag(tag)).toBeNull();
  });
});

describe('releaseVersionErrors', () => {
  it('すべての version がタグの版と一致すれば、理由を返さない', () => {
    expect(releaseVersionErrors('v0.1.0', same('0.1.0'))).toEqual([]);
  });

  it('manifest の version だけが食い違えば、manifest の理由だけを返す', () => {
    const errors = releaseVersionErrors('v0.2.0', { ...same('0.2.0'), manifest: '0.1.0' });
    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain('manifest.json');
  });

  it('package.json と package-lock.json の version の食い違いも、それぞれ理由に出す', () => {
    const errors = releaseVersionErrors('v0.2.0', {
      manifest: '0.2.0',
      packageJson: '0.1.0',
      packageLock: undefined,
      packageLockRoot: 2,
    });
    expect(errors).toHaveLength(3);
  });

  it('タグの形が正しくなければ、version を比べずに形の理由だけを返す', () => {
    const errors = releaseVersionErrors('release-1', same('0.1.0'));
    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain('v<major>.<minor>.<patch>');
  });
});

describe('リポジトリの version', () => {
  it('manifest.json、package.json、package-lock.json の version がそろっている（版を上げ忘れたファイルを、タグを付ける前に見つける）', () => {
    const read = (path: string): unknown => JSON.parse(readFileSync(join(repoRoot, path), 'utf8'));
    const manifest = read('extension/public/manifest.json') as { version: string };
    const pkg = read('package.json') as { version: string };
    const lock = read('package-lock.json') as { version: string; packages: Record<string, { version?: string }> };
    expect(
      releaseVersionErrors(`v${manifest.version}`, {
        manifest: manifest.version,
        packageJson: pkg.version,
        packageLock: lock.version,
        packageLockRoot: lock.packages['']?.version,
      }),
    ).toEqual([]);
  });
});
