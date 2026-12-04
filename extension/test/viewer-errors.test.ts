// エラーの状態の文言（設計書 13 章）。利用者に出す文言は文字列で確かめる（docs/dev/testing.md「期待値」）。

import { describe, expect, it } from 'vitest';
import { errorMessage } from '../src/viewer/errors.ts';

describe('errorMessage', () => {
  it('上限を超えた項目と値を括弧の中に出す', () => {
    expect(errorMessage({ kind: 'limit', item: 'pages', limit: 500 })).toBe(
      'PDF の中身が多すぎて変換できません（ページ数が上限の 500 を超えています）。',
    );
  });

  it('知らない項目の名前は出さない', () => {
    expect(errorMessage({ kind: 'limit', item: '__proto__', limit: 1 })).toBe('PDF の中身が多すぎて変換できません。');
  });

  it('HTTP のエラーはステータスコードを出す', () => {
    expect(errorMessage({ kind: 'http', status: 404 })).toBe(
      'PDF を取得できませんでした（HTTP 404）。元の PDF が開けるかを確かめてください。',
    );
  });

  it('PDF のバイト数の上限を MB で出す', () => {
    expect(errorMessage({ kind: 'too-large' })).toBe('PDF が大きすぎて変換できません（上限は 100 MB）。');
  });
});
