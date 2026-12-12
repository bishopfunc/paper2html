// cases/cases.json（うまくいかないケースの一覧）の型と検査（cases/README.md）。
// 一覧の各ケースは、見た目のベンチマーク（ADR-0016）のケースを指し、npm run cases がそのケースだけを流す。

import { ID_PATTERN } from './case-types.ts';

/** 一覧のケースの ID の形：報告した日（YYYYMMDD）と、英小文字、数字、`-` の名前（ディレクトリの名前に使う）。 */
export const KNOWN_CASE_ID = /^[0-9]{8}-[a-z0-9]+(?:-[a-z0-9]+)*$/;
/** ケースの状態。open は直していない、fixed は直した（ベンチマークのケースは回帰の確認に残す）。 */
export const KNOWN_CASE_STATUSES = ['open', 'fixed'] as const;
export type KnownCaseStatus = (typeof KNOWN_CASE_STATUSES)[number];

export interface KnownCase {
  /** ID（cases/<ID>/ のディレクトリの名前）。 */
  id: string;
  /** 一言の説明。 */
  title: string;
  status: KnownCaseStatus;
  /** 報告した日（YYYY-MM-DD）。 */
  reported: string;
  /** 崩れを捉えるベンチマークの名前（bench/quality/benchmarks/<名前>.json）。 */
  benchmark: string;
  /** そのベンチマークのケースの ID。 */
  benchCases: string[];
}

function fail(path: string, message: string): never {
  throw new Error(`cases.json の ${path}：${message}`);
}

function str(v: unknown, path: string): string {
  if (typeof v !== 'string' || v === '') fail(path, '空でない文字列にしてください');
  return v;
}

/** cases.json を読んで検査する。形が違えば例外を投げる。 */
export function parseKnownCases(json: unknown): KnownCase[] {
  if (typeof json !== 'object' || json === null || !('cases' in json)) fail('(全体)', '{ "cases": [...] } にしてください');
  const list = (json as { cases: unknown }).cases;
  if (!Array.isArray(list)) fail('cases', '配列にしてください');
  const seen = new Set<string>();
  return list.map((raw: unknown, i) => {
    const path = `cases[${String(i)}]`;
    if (typeof raw !== 'object' || raw === null) fail(path, 'オブジェクトにしてください');
    const c = raw as Record<string, unknown>;
    const id = str(c['id'], `${path}.id`);
    if (!KNOWN_CASE_ID.test(id)) fail(`${path}.id`, `YYYYMMDD-名前 の形にしてください: ${id}`);
    if (seen.has(id)) fail(`${path}.id`, `ID が重なっています: ${id}`);
    seen.add(id);
    const status = str(c['status'], `${path}.status`);
    if (!(KNOWN_CASE_STATUSES as readonly string[]).includes(status)) fail(`${path}.status`, `open か fixed にしてください: ${status}`);
    const reported = str(c['reported'], `${path}.reported`);
    if (!/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(reported)) fail(`${path}.reported`, `YYYY-MM-DD にしてください: ${reported}`);
    if (reported.replaceAll('-', '') !== id.slice(0, 8)) fail(`${path}.reported`, 'ID の日付と同じ日にしてください');
    const benchmark = str(c['benchmark'], `${path}.benchmark`);
    if (!ID_PATTERN.test(benchmark)) fail(`${path}.benchmark`, `ベンチマークの名前の形が違います: ${benchmark}`);
    const benchCases = c['benchCases'];
    if (!Array.isArray(benchCases) || benchCases.length === 0) fail(`${path}.benchCases`, '1 つ以上のケースの ID の配列にしてください');
    const ids = benchCases.map((v: unknown, k) => {
      const s = str(v, `${path}.benchCases[${String(k)}]`);
      if (!ID_PATTERN.test(s)) fail(`${path}.benchCases[${String(k)}]`, `ケースの ID の形が違います: ${s}`);
      return s;
    });
    return {
      id,
      title: str(c['title'], `${path}.title`),
      status: status as KnownCaseStatus,
      reported,
      benchmark,
      benchCases: ids,
    };
  });
}
