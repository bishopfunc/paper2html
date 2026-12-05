// エラーの状態に出す文言（設計書 13 章、9 章「エラーの状態」、10 章「用語」）。文言は敬体で書く。

import { LIMIT_LABELS } from '../shared/convert.ts';
import { MAX_PDF_BYTES } from '../shared/limits.ts';

/** viewer がエラーの状態にする理由。 */
export type ViewerError =
  | { kind: 'invalid-src' }
  | { kind: 'not-pdf' }
  | { kind: 'network' }
  | { kind: 'downgrade' }
  | { kind: 'http'; status: number }
  | { kind: 'file-access' }
  | { kind: 'file-permission' }
  | { kind: 'too-large' }
  | { kind: 'limit'; item: string; limit: number }
  | { kind: 'password' }
  | { kind: 'copy-protected' }
  | { kind: 'no-text' }
  | { kind: 'parse' }
  | { kind: 'wasm' };

/** 利用者に見せる文言。 */
export function errorMessage(e: ViewerError): string {
  switch (e.kind) {
    case 'invalid-src':
      return 'このタブの URL は変換できません。PDF を開いたタブでアイコンを押してください。';
    case 'not-pdf':
      return 'このタブの内容は PDF ではありません。PDF を開いたタブでアイコンを押してください。';
    case 'network':
      return 'PDF を取得できませんでした。ネットワークの接続を確かめるか、元の PDF のタブでもう一度アイコンを押してください。';
    case 'downgrade':
      return 'PDF の取得先が安全でない接続（http）に変わったので、取得をやめました。';
    case 'http':
      return `PDF を取得できませんでした（HTTP ${String(e.status)}）。元の PDF が開けるかを確かめてください。`;
    case 'file-access':
      return 'PC に保存した PDF を読むには、拡張の詳細で『ファイルの URL へのアクセスを許可』をオンにしてください。';
    case 'file-permission':
      return 'PC に保存した PDF を読むには、ローカルのファイルの読み込みを許可してください。';
    case 'too-large':
      return `PDF が大きすぎて変換できません（上限は ${String(MAX_PDF_BYTES / 1024 / 1024)} MB）。`;
    case 'limit': {
      const label = Object.hasOwn(LIMIT_LABELS, e.item) ? LIMIT_LABELS[e.item] : undefined;
      const detail = label === undefined ? '' : `（${label}が上限の ${String(e.limit)} を超えています）`;
      return `PDF の中身が多すぎて変換できません${detail}。`;
    }
    case 'password':
      return 'パスワードのかかった PDF は変換できません。';
    case 'copy-protected':
      return 'この PDF は作成者がコピーを禁じているので、変換できません。元の PDF で読んでください。';
    case 'no-text':
      return 'この PDF には文字の情報がありません（スキャンした PDF など）。元の PDF で読んでください。';
    case 'parse':
      return 'PDF を読み取れませんでした。元の PDF で読んでください。';
    case 'wasm':
      return '変換に失敗しました。再読み込みしても直らなければ、拡張を入れ直してください。';
  }
}

/** 描けなかった図、表、数式の枠に出す文言（設計書 13 章「図の描画の失敗」）。 */
export function regionFailureMessage(label: 'figure' | 'table' | 'math'): string {
  switch (label) {
    case 'figure':
      return '図を描けませんでした。';
    case 'table':
      return '表を描けませんでした。';
    case 'math':
      return '数式を描けませんでした。';
  }
}
