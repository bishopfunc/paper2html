// エラーの状態の文言（設計書 13 章）。利用者に出す文言は文字列で確かめる（docs/dev/testing.md「期待値」）。

import { describe, expect, it } from 'vitest';
import { errorMessage, regionFailureMessage } from '../src/viewer/errors.ts';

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

describe('errorMessage（file:// の PDF）', () => {
  it('ファイルの URL へのアクセスがオフなら、拡張の詳細でオンにするよう案内する', () => {
    expect(errorMessage({ kind: 'file-access' })).toBe(
      'PC に保存した PDF を読むには、拡張の詳細で『ファイルの URL へのアクセスを許可』をオンにしてください。',
    );
  });

  it('file:///* の権限をまだ許可していなければ、ローカルのファイルの読み込みを許可するよう案内する', () => {
    expect(errorMessage({ kind: 'file-permission' })).toBe(
      'PC に保存した PDF を読むには、ローカルのファイルの読み込みを許可してください。',
    );
  });
});

describe('regionFailureMessage', () => {
  it('図、画像にする表、画像にする数式で、描けなかったものの名前を出す', () => {
    expect(regionFailureMessage('figure')).toBe('図を描けませんでした。');
    expect(regionFailureMessage('table')).toBe('表を描けませんでした。');
    expect(regionFailureMessage('math')).toBe('数式を描けませんでした。');
  });
});

describe('errorMessage（コピーを禁じた PDF）', () => {
  it('作成者がコピーを禁じていることと、元の PDF で読むことを出す', () => {
    expect(errorMessage({ kind: 'copy-protected' })).toBe(
      'この PDF は作成者がコピーを禁じているので、変換できません。元の PDF で読んでください。',
    );
  });
});
