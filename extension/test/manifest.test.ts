// manifest の権限が ADR-0003、ADR-0007、ADR-0008 で決めたものから広がっていないこと（設計書 12 章「manifest の権限」）。
// 権限を広げる変更は ADR を書いてから行うので、ここの期待値も ADR と一緒に直す。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { READER_URL } from '../src/shared/reader-messages.ts';

const manifestPath = join(import.meta.dirname, '..', 'public', 'manifest.json');

function readManifest(): Record<string, unknown> {
  const value: unknown = JSON.parse(readFileSync(manifestPath, 'utf8'));
  if (typeof value !== 'object' || value === null) throw new Error('manifest がオブジェクトでない');
  return value as Record<string, unknown>;
}

describe('manifest の権限', () => {
  it('インストールの時点で求める権限は activeTab と scripting（押したタブの中で PDF を読む、ADR-0021）だけで、host_permissions を書かない', () => {
    const manifest = readManifest();
    expect(manifest['permissions']).toEqual(['activeTab', 'scripting']);
    expect(manifest['host_permissions']).toBeUndefined();
  });

  it('optional_host_permissions は、file:// の PDF を読むための file:///* だけ（ADR-0007）', () => {
    expect(readManifest()['optional_host_permissions']).toEqual(['file:///*']);
  });

  it('web_accessible_resources を書かない（Web のページから viewer を開けないようにする）', () => {
    expect(readManifest()['web_accessible_resources']).toBeUndefined();
  });

  it('externally_connectable は、GitHub Pages の reader のパス（/paper2html/reader/*）だけを受け付け、ほかの拡張の ID を書かない（ADR-0008）', () => {
    expect(readManifest()['externally_connectable']).toEqual({
      matches: ['https://bishopfunc.github.io/paper2html/reader/*'],
    });
  });

  it('externally_connectable の matches は、reader の URL の定数（READER_URL）の下だけを指す（設計書 12 章「reader の公開」）', () => {
    expect(readManifest()['externally_connectable']).toEqual({ matches: [`${READER_URL}*`] });
  });
});

describe('manifest のアイコンの題名', () => {
  it('アイコンに載せたときの題名は、Chrome が下に足す「このサイトへのアクセス許可が必要です」に続けて読める文にする（設計書 9 章「アイコン」）', () => {
    expect(readManifest()['action']).toMatchObject({ default_title: 'この PDF を HTML で読む' });
  });
});
