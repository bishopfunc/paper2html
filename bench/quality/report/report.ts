// 見た目のベンチマークの報告。ケースごとのルールの点と VLM の点から総合の点と評価を求め、results.csv と report.html を書く（ADR-0016、RUBRIC.md「総合の点と評価」）。
// 使い方：node bench/quality/report/report.ts --out <出力先> --benchmark <benchmarks/*.json のパス> [--speed <speed.json のパス> ...]
// --speed を渡すと、変換の速さのベンチマーク（npm run bench -- --out）の結果も同じ report.html と summary.md に載せる。

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import {
  CATEGORIES,
  caseDir,
  parseBenchmark,
  type Benchmark,
  type Case,
  type Metrics,
  type RunInfo,
  type Vlm,
} from '../shared/case-types.ts';
import { printable } from '../shared/options.ts';
import { buildSpeedMarkdown, parseSpeedData, type SpeedData } from '../../speed/options.ts';

export type Grade = 'A' | 'B' | 'C' | 'D';

/** 1 ケースの集計の結果。CSV の 1 行と、HTML の 1 節になる。 */
export interface CaseRow {
  c: Case;
  found: boolean;
  ruleScore: number;
  /** VLM の点。VLM を使わなかったケースは null。表示で見つからないケースは 0。 */
  vlmScore: number | null;
  finalScore: number;
  grade: Grade;
  /** 'ok'、または 'skipped: 理由'、'error: 理由'。 */
  vlmStatus: string;
  metrics: Record<string, number>;
  vlm: Vlm | null;
  notes: string[];
}

/** 指標の列の順（RUBRIC.md の表の順）。ここにない指標は、名前の順で後ろに足す。 */
const METRIC_ORDER = [
  'text_sim',
  'word_f1',
  'font_score',
  'symbol_sim',
  'shape_sim',
  'aspect_score',
  'structure',
  'visual',
  'ssim',
  'diff_area',
  'caption_sim',
];

const CATEGORY_LABELS: Record<string, string> = { text: '文字', math: '数式', table: '表', figure: '図' };
const CRITERIA_LABELS = [
  ['content', '内容'],
  ['structure', '構造'],
  ['typography', '字の形'],
  ['fidelity', '細部'],
] as const;

/**
 * 表示と CSV のための、小数第 1 位への丸め。
 * 点の計算と評価は丸めない値で行い、丸めるのは書き出すときだけにする。
 * 途中で丸めると、たとえば 89.955 点が 90.0 点になって A に上がり、RUBRIC.md の境目とずれるため。
 * そのため、表示が 90.0 でも評価が B のことがある。
 */
const round1 = (n: number | null): number | null => (n === null ? null : Math.round(n * 10) / 10);

/**
 * 評価：90 点以上を A、75 点以上を B、60 点以上を C、それより下を D（RUBRIC.md）。
 * RUBRIC.md はケースの評価だけを定めるが、報告ではカテゴリの平均と全体の点にも同じ境目で評価を付ける。
 */
export function gradeOf(score: number): Grade {
  if (score >= 90) return 'A';
  if (score >= 75) return 'B';
  if (score >= 60) return 'C';
  return 'D';
}

/**
 * 総合の点（RUBRIC.md「総合の点と評価」）。表示で見つからなければ 0。
 * VLM の点がなければ（--no-vlm、VLM の失敗）ルールの点だけを使う。
 */
export function finalScoreOf(found: boolean, ruleScore: number, vlmScore: number | null): number {
  if (!found) return 0;
  return vlmScore === null ? ruleScore : 0.5 * ruleScore + 0.5 * vlmScore;
}

export interface CategoryMean {
  category: string;
  count: number;
  mean: number;
}

/** カテゴリごとの総合の点の平均。CATEGORIES の順で、ケースのあるカテゴリだけを返す。 */
export function categoryMeans(rows: readonly { category: string; finalScore: number }[]): CategoryMean[] {
  const known = CATEGORIES as readonly string[];
  const order = [...known, ...[...new Set(rows.map((r) => r.category))].filter((c) => !known.includes(c)).sort()];
  const result: CategoryMean[] = [];
  for (const category of order) {
    const scores = rows.filter((r) => r.category === category).map((r) => r.finalScore);
    if (scores.length === 0) continue;
    result.push({ category, count: scores.length, mean: scores.reduce((a, b) => a + b, 0) / scores.length });
  }
  return result;
}

/** ベンチマーク全体の点：カテゴリの平均の平均（ケースの多いカテゴリに偏らないため。RUBRIC.md）。 */
export function overallScore(means: readonly CategoryMean[]): number | null {
  if (means.length === 0) return null;
  return means.reduce((a, m) => a + m.mean, 0) / means.length;
}

/** RFC 4180 の欄。カンマ、二重引用符、改行を含むときだけ二重引用符で囲む。 */
export function csvField(value: string | number | boolean | null | undefined): string {
  if (value === null || value === undefined) return '';
  const text = String(value);
  return /[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
}

/**
 * 表計算ソフトが式として読む先頭の文字（=、+、-、@、タブ、CR）で始まる文字列の欄に ' を前に付ける。
 * VLM の講評は外から来る文字列なので、CSV を開いたときに式として動かさないため。
 */
export function csvText(value: string | null | undefined): string {
  if (value === null || value === undefined) return '';
  return csvField(/^[=+\-@\t\r]/.test(value) ? `'${value}` : value);
}

/** 行の並びを CSV にする。Excel が UTF-8 と分かるように BOM を付け、行末は CRLF（RFC 4180）。 */
export function toCsv(lines: readonly (readonly string[])[]): string {
  return `﻿${lines.map((l) => l.join(',')).join('\r\n')}\r\n`;
}

export function metricKeys(rows: readonly { metrics: Record<string, number> }[]): string[] {
  const all = new Set(rows.flatMap((r) => Object.keys(r.metrics)));
  return [...METRIC_ORDER.filter((k) => all.has(k)), ...[...all].filter((k) => !METRIC_ORDER.includes(k)).sort()];
}

export function buildCsv(rows: readonly CaseRow[]): string {
  const keys = metricKeys(rows);
  const header = [
    'id', 'category', 'subcategory', 'mode', 'found', 'rule_score', 'vlm_score', 'final_score', 'grade', 'vlm_status',
    ...keys,
    'vlm_content', 'vlm_structure', 'vlm_typography', 'vlm_fidelity', 'vlm_comment',
  ];
  const lines = rows.map((r) => [
    csvField(r.c.id),
    csvField(r.c.category),
    csvText(r.c.subcategory),
    csvField(r.c.mode),
    csvField(r.found),
    csvField(round1(r.ruleScore)),
    csvField(round1(r.vlmScore)),
    csvField(round1(r.finalScore)),
    csvField(r.grade),
    csvText(r.vlmStatus),
    ...keys.map((k) => csvField(r.metrics[k])),
    csvField(r.vlm?.scores?.content),
    csvField(r.vlm?.scores?.structure),
    csvField(r.vlm?.scores?.typography),
    csvField(r.vlm?.scores?.fidelity),
    csvText(r.vlm?.comment),
  ]);
  return toCsv([header, ...lines]);
}

/** ケースの集計。metrics.json がないケースは、採点できなかったものとして 0 点にする。 */
export function buildRow(c: Case, metrics: Metrics | null, vlm: Vlm | null): CaseRow {
  const notes = [...(metrics?.notes ?? [])];
  if (metrics === null) notes.push('metrics.json がない（ルールの採点が走っていない）');
  const found = metrics?.found ?? false;
  const ruleScore = found ? (metrics?.ruleScore ?? 0) : 0;
  let vlmScore: number | null;
  let vlmStatus: string;
  if (vlm === null) {
    vlmScore = null;
    vlmStatus = 'skipped: VLM を流していない';
  } else if (vlm.status === 'ok' && vlm.vlmScore !== undefined) {
    vlmScore = vlm.vlmScore;
    vlmStatus = 'ok';
  } else {
    vlmScore = null;
    vlmStatus = `${vlm.status === 'ok' ? 'error' : vlm.status}: ${vlm.error ?? '理由が書かれていない'}`;
  }
  // 表示で見つからないケースは VLM の点も 0 にする（RUBRIC.md「ルールの採点」）。
  if (!found) vlmScore = 0;
  const finalScore = finalScoreOf(found, ruleScore, vlmScore);
  return {
    c,
    found,
    ruleScore,
    vlmScore,
    finalScore,
    grade: gradeOf(finalScore),
    vlmStatus,
    metrics: metrics?.metrics ?? {},
    vlm,
    notes,
  };
}

function readJson<T>(path: string): T | null {
  if (!existsSync(path)) return null;
  try {
    return JSON.parse(readFileSync(path, 'utf8')) as T;
  } catch {
    return null;
  }
}

export function escapeHtml(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

const fmt = (n: number | null | undefined, digits = 1): string =>
  n === null || n === undefined || !Number.isFinite(n) ? '—' : n.toFixed(digits);

const seconds = (ms: number | null | undefined): string =>
  ms === null || ms === undefined ? '—' : `${(ms / 1000).toFixed(1)} 秒`;

const categoryLabel = (c: string): string => CATEGORY_LABELS[c] ?? c;

/** 画像の相対パス（report.html から cases/<id>/<name>）。ファイルがなければ null。 */
function image(out: string, id: string, name: string): string | null {
  return existsSync(join(caseDir(out, id), name)) ? `cases/${id}/${name}` : null;
}

function figure(label: string, annotated: string | null, clean: string | null, missing: string): string {
  const img = (src: string | null, cls: string): string =>
    src === null ? '' : `<img class="${cls}" src="${escapeHtml(src)}" alt="${escapeHtml(label)}" loading="lazy">`;
  const body =
    annotated === null && clean === null
      ? `<p class="placeholder">${escapeHtml(missing)}</p>`
      : img(annotated ?? clean, 'annotated') + img(clean ?? annotated, 'clean');
  return `<figure><figcaption>${escapeHtml(label)}</figcaption>${body}</figure>`;
}

function caseSection(out: string, r: CaseRow): string {
  const id = r.c.id;
  const scores = r.vlm?.scores;
  const criteria =
    scores === undefined
      ? ''
      : `<dl class="criteria">${CRITERIA_LABELS.map(([k, label]) => `<div><dt>${label}</dt><dd>${String(scores[k])}</dd></div>`).join('')}</dl>`;
  const comment =
    r.vlm?.status === 'ok' && r.vlm.comment !== undefined
      ? `<p class="comment">${escapeHtml(r.vlm.comment)}</p>`
      : `<p class="status">VLM：${escapeHtml(r.vlmStatus)}</p>`;
  const notes =
    r.notes.length === 0 ? '' : `<ul class="notes">${r.notes.map((n) => `<li>${escapeHtml(n)}</li>`).join('')}</ul>`;
  const keys = Object.keys(r.metrics);
  const metricRows = metricKeys([r])
    .filter((k) => keys.includes(k))
    .map((k) => `<tr><th scope="row">${escapeHtml(k)}</th><td>${fmt(r.metrics[k], 3)}</td></tr>`)
    .join('');
  const metricTable = metricRows === '' ? '' : `<table class="metrics"><tbody>${metricRows}</tbody></table>`;
  return `
<section class="case" id="case-${escapeHtml(id)}">
  <header>
    <h3><span class="grade grade-${r.grade}">${r.grade}</span> ${escapeHtml(id)}</h3>
    <p class="sub">${escapeHtml(r.c.subcategory)}（${escapeHtml(r.c.mode)}、${String(r.c.page)} ページ）</p>
  </header>
  <div class="facts">
    <dl class="scores">
      <div><dt>総合</dt><dd>${fmt(r.finalScore)}</dd></div>
      <div><dt>ルール</dt><dd>${fmt(r.ruleScore)}</dd></div>
      <div><dt>VLM</dt><dd>${fmt(r.vlmScore)}</dd></div>
    </dl>
    ${criteria}
    ${metricTable}
  </div>
  ${comment}
  ${notes}
  <div class="pair">
    ${figure('PDF', image(out, id, 'pdf-annotated.png'), image(out, id, 'pdf.png'), 'PDF の切り抜きがない')}
    ${figure('表示', image(out, id, 'render-annotated.png'), image(out, id, 'render.png'), '表示に見つからない')}
  </div>
</section>`;
}

const STYLE = `
:root {
  --bg: #fbfaf8; --surface: #ffffff; --ink: #1d1c1a; --muted: #67645e; --line: #dedbd4;
  --accent: #1f5f8b; --grade-a: #2f6b3a; --grade-b: #4f6b2f; --grade-c: #8a5a12; --grade-d: #9b2c22;
  --mark-missing: #d62728; --mark-changed: #ff7f0e; --mark-pixel: #9467bd;
  --font: system-ui, -apple-system, "Hiragino Sans", "Noto Sans JP", sans-serif;
  --space: 8px; --radius: 4px;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--ink); font: 14px/1.6 var(--font); }
main { max-width: 1400px; margin: 0 auto; padding: calc(var(--space) * 3); }
h1 { font-size: 22px; margin: 0 0 var(--space); }
h2 { font-size: 18px; margin: calc(var(--space) * 4) 0 var(--space); padding-bottom: 4px; border-bottom: 1px solid var(--line); }
h3 { font-size: 15px; margin: 0; }
table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
th, td { padding: 2px 10px; text-align: left; border-bottom: 1px solid var(--line); }
td.num, .metrics td { text-align: right; }
.meta { display: grid; grid-template-columns: max-content 1fr; gap: 0 calc(var(--space) * 2); margin: 0 0 calc(var(--space) * 2); color: var(--muted); }
.meta dt { color: var(--muted); } .meta dd { margin: 0; color: var(--ink); }
.overall { font-size: 28px; font-weight: 700; font-variant-numeric: tabular-nums; }
.controls { position: sticky; top: 0; z-index: 1; display: flex; flex-wrap: wrap; gap: calc(var(--space) * 2); align-items: center;
  padding: var(--space) 0; background: var(--bg); border-bottom: 1px solid var(--line); }
.legend { display: flex; gap: calc(var(--space) * 2); color: var(--muted); }
.legend span::before { content: ""; display: inline-block; width: 12px; height: 10px; margin-right: 4px; border: 2px solid; vertical-align: -1px; }
.legend .mark-missing::before { border-color: var(--mark-missing); }
.legend .mark-changed::before { border-color: var(--mark-changed); }
.legend .mark-pixel::before { border-color: var(--mark-pixel); }
label { cursor: pointer; }
input:focus-visible, a:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
a { color: var(--accent); }
/* 上に貼り付く切り替えの帯に、リンクで飛んだ先の見出しが隠れないようにする。 */
.case, h2 { scroll-margin-top: 48px; }
.case { background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); padding: calc(var(--space) * 2); margin: calc(var(--space) * 2) 0; }
.case header { display: flex; flex-wrap: wrap; gap: var(--space); align-items: baseline; }
.sub { margin: 0; color: var(--muted); }
.grade { display: inline-block; min-width: 1.6em; text-align: center; font-weight: 700; color: var(--surface); border-radius: var(--radius); }
.grade-A { background: var(--grade-a); } .grade-B { background: var(--grade-b); } .grade-C { background: var(--grade-c); } .grade-D { background: var(--grade-d); }
.grade-text-A { color: var(--grade-a); } .grade-text-B { color: var(--grade-b); } .grade-text-C { color: var(--grade-c); } .grade-text-D { color: var(--grade-d); }
.facts { display: flex; flex-wrap: wrap; gap: calc(var(--space) * 3); align-items: flex-start; margin: var(--space) 0; }
dl.scores, dl.criteria { display: flex; gap: calc(var(--space) * 2); margin: 0; }
dl.scores dt, dl.criteria dt { color: var(--muted); font-size: 12px; }
dl.scores dd, dl.criteria dd { margin: 0; font-variant-numeric: tabular-nums; }
dl.scores dd { font-size: 20px; font-weight: 600; }
dl.criteria dd { font-size: 16px; }
.metrics { font-size: 12px; } .metrics th { font-weight: 400; color: var(--muted); }
.comment { margin: var(--space) 0; }
.status { margin: var(--space) 0; color: var(--muted); }
.notes { margin: var(--space) 0; padding-left: 1.2em; color: var(--grade-d); }
.pair { display: grid; grid-template-columns: 1fr 1fr; gap: calc(var(--space) * 2); align-items: start; }
.pair figure { margin: 0; min-width: 0; }
.pair figcaption { color: var(--muted); font-size: 12px; margin-bottom: 4px; }
.pair img { display: block; max-width: 100%; height: auto; border: 1px solid var(--line); }
.placeholder { margin: 0; padding: calc(var(--space) * 4) var(--space); border: 1px dashed var(--line); color: var(--muted); text-align: center; }
.pair img.clean { display: none; }
body.clean-mode .pair img.annotated { display: none; }
body.clean-mode .pair img.clean { display: block; }
`;

export interface ReportInput {
  out: string;
  benchmark: Benchmark;
  run: RunInfo | null;
  rows: CaseRow[];
  /** 変換の速さのベンチマークの結果（--speed、いくつでも）。なければ節を出さない。 */
  speed?: readonly SpeedData[];
}

/**
 * 変換の速さの節。speed.json の種類（論文ごとの総合か、fixtures の個別ケースか）ごとに 1 つずつ出す。
 * 表の中身は summary.md と同じ（buildSpeedMarkdown）にし、Markdown の表を HTML の表に直して載せる。
 */
function speedSection(speed: SpeedData): string {
  const md = buildSpeedMarkdown(speed.meta, speed.results).trimEnd().split('\n');
  const heading = (md[0] ?? '').replace(/^### /, '');
  const paragraphs = md.slice(1).filter((l) => l !== '' && !l.startsWith('|'));
  const table = md.filter((l) => l.startsWith('|'));
  const cells = (line: string): string[] =>
    line
      .slice(1, -1)
      .split(/(?<!\\)\|/)
      .map((c) => c.trim().replaceAll('\\|', '|').replace(/^\*\*(.*)\*\*$/, '$1'));
  const head = table[0] === undefined ? [] : cells(table[0]);
  const body = table.slice(2).map(cells);
  const id = speed.meta.kind === 'papers' ? 'speed' : 'speed-cases';
  return `<h2 id="${id}">${escapeHtml(heading)}</h2>
${paragraphs.map((p) => `<p>${escapeHtml(p)}</p>`).join('\n')}
<table>
<thead><tr>${head.map((h) => `<th>${escapeHtml(h)}</th>`).join('')}</tr></thead>
<tbody>${body.map((r) => `<tr>${r.map((c) => `<td class="${c === '超過' ? 'grade-text-D' : c === '以内' ? 'grade-text-A' : ''}">${escapeHtml(c)}</td>`).join('')}</tr>`).join('')}</tbody>
</table>`;
}

export function buildHtml({ out, benchmark, run, rows, speed = [] }: ReportInput): string {
  const means = categoryMeans(rows.map((r) => ({ category: r.c.category, finalScore: r.finalScore })));
  const overall = overallScore(means);
  const t = run?.timingsMs;
  const sha =
    run?.gitSha === null || run?.gitSha === undefined
      ? '—'
      : `${run.gitSha.slice(0, 12)}${run.gitDirty === true ? '（未コミットの変更あり）' : ''}`;
  const vlmOk = rows.filter((r) => r.vlmStatus === 'ok').length;
  const meta: [string, string][] = [
    ['実行', run?.startedAt ?? '—'],
    ['git', sha],
    ['VLM のモデル', run?.model ?? 'なし（ルールの点だけ）'],
    ['rubric の版', run?.rubricVersion === null || run?.rubricVersion === undefined ? '—' : String(run.rubricVersion)],
    ['VLM で採点したケース', `${String(vlmOk)} / ${String(rows.length)}`],
    // report.html は報告の段の中で書くので、報告の段の時間はまだ分からない。
    // 合計は報告の段の前までのもので、報告の段を含む時間は run.json の timingsMs にある。
    [
      '時間',
      t === undefined
        ? '—'
        : `切り抜き ${seconds(t.prepare)}、撮影 ${seconds(t.capture)}、ルール ${seconds(t.score)}、VLM ${seconds(t.judge)}、報告の前までの合計 ${seconds(t.total)}（報告を含む時間は run.json）`,
    ],
    ['PDF の sha256', run?.pdfSha256 ?? '—'],
    ['Node / Chromium', `${run?.node ?? '—'} / ${run?.chromium ?? '—'}`],
  ];
  const summaryRows = means
    .map(
      (m) =>
        `<tr><th scope="row"><a href="#cat-${escapeHtml(m.category)}">${escapeHtml(categoryLabel(m.category))}</a></th><td class="num">${String(m.count)}</td><td class="num grade-text-${gradeOf(m.mean)}">${fmt(m.mean)}</td><td>${gradeOf(m.mean)}</td></tr>`,
    )
    .join('');
  const caseIndex = rows
    .map(
      (r) =>
        `<tr><td><a href="#case-${escapeHtml(r.c.id)}">${escapeHtml(r.c.id)}</a></td><td>${escapeHtml(categoryLabel(r.c.category))}</td><td class="num">${fmt(r.ruleScore)}</td><td class="num">${fmt(r.vlmScore)}</td><td class="num">${fmt(r.finalScore)}</td><td class="grade-text-${r.grade}"><b>${r.grade}</b></td></tr>`,
    )
    .join('');
  const sections = means
    .map((m) => {
      const inCategory = rows.filter((r) => r.c.category === m.category);
      return `<h2 id="cat-${escapeHtml(m.category)}">${escapeHtml(categoryLabel(m.category))}（平均 ${fmt(m.mean)}）</h2>${inCategory.map((r) => caseSection(out, r)).join('')}`;
    })
    .join('');
  return `<!DOCTYPE html>
<html lang="ja">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>見た目のベンチマーク：${escapeHtml(benchmark.title)}</title>
<style>${STYLE}</style>
</head>
<body>
<main>
<h1>見た目のベンチマーク：${escapeHtml(benchmark.title)}</h1>
<p>全体の点 <span class="overall ${overall === null ? '' : `grade-text-${gradeOf(overall)}`}">${fmt(overall)}</span>${overall === null ? '' : `（${gradeOf(overall)}）`}</p>
<dl class="meta">${meta.map(([k, v]) => `<dt>${escapeHtml(k)}</dt><dd>${escapeHtml(v)}</dd>`).join('')}</dl>
<h2>カテゴリごと</h2>
<table>
<thead><tr><th>カテゴリ</th><th>ケース</th><th>平均</th><th>評価</th></tr></thead>
<tbody>${summaryRows}</tbody>
</table>
<h2>ケースの一覧</h2>
<table>
<thead><tr><th>ID</th><th>カテゴリ</th><th>ルール</th><th>VLM</th><th>総合</th><th>評価</th></tr></thead>
<tbody>${caseIndex}</tbody>
</table>
${speed.map(speedSection).join('\n')}
<div class="controls">
  <label><input type="checkbox" id="toggle-marks" checked> 違う部分の印を表示</label>
  <span class="legend"><span class="mark-missing">もう片方にない語</span><span class="mark-changed">違う語</span><span class="mark-pixel">画素の差</span></span>
</div>
${sections}
</main>
<script>
document.getElementById('toggle-marks').addEventListener('change', function (e) {
  document.body.classList.toggle('clean-mode', !e.target.checked);
});
</script>
</body>
</html>
`;
}

/** Markdown の表のセルに入れる文字列。| と改行で表が崩れないようにする。 */
export function mdCell(text: string): string {
  return text.replace(/[\r\n]+/g, ' ').replaceAll('|', '\\|');
}

/** 点の低いケースとして summary.md に挙げる数。 */
const LOWEST_COUNT = 5;

/** CI が $GITHUB_STEP_SUMMARY に足す summary.md。全体の点、4 つのカテゴリの平均と件数、点の低いケースを書く。 */
export function buildSummaryMd(
  benchmark: Benchmark,
  run: RunInfo | null,
  rows: readonly CaseRow[],
  speed: readonly SpeedData[] = [],
): string {
  const means = categoryMeans(rows.map((r) => ({ category: r.c.category, finalScore: r.finalScore })));
  const overall = overallScore(means);
  const lines = [
    `## 見た目のベンチマーク：${mdCell(benchmark.title)}`,
    '',
    `全体の点：**${fmt(overall)}**${overall === null ? '' : `（${gradeOf(overall)}）`}` +
      `、VLM：${run?.model === null || run?.model === undefined ? 'なし（ルールの点だけ）' : mdCell(run.model)}` +
      `、rubric の版：${run?.rubricVersion === null || run?.rubricVersion === undefined ? '—' : String(run.rubricVersion)}`,
    '',
    '| カテゴリ | 平均 | 評価 | ケース |',
    '|---|---:|:---:|---:|',
    ...CATEGORIES.map((category) => {
      const m = means.find((x) => x.category === category);
      return m === undefined
        ? `| ${categoryLabel(category)} | — | — | 0 |`
        : `| ${categoryLabel(category)} | ${fmt(m.mean)} | ${gradeOf(m.mean)} | ${String(m.count)} |`;
    }),
  ];
  const lowest = [...rows].sort((a, b) => a.finalScore - b.finalScore || a.c.id.localeCompare(b.c.id)).slice(0, LOWEST_COUNT);
  if (lowest.length > 0) {
    lines.push('', `点の低い ${String(lowest.length)} ケース：`, '');
    for (const r of lowest) {
      lines.push(`- \`${r.c.id}\`（${mdCell(r.c.subcategory)}）：${fmt(r.finalScore)}（${r.grade}）`);
    }
  }
  // 論文ごとの総合は表をそのまま載せ、fixtures の個別ケースは件数の 1 行だけにする（表は report.html にある）。
  for (const sp of speed) {
    if (sp.meta.kind === 'papers') {
      lines.push('', buildSpeedMarkdown(sp.meta, sp.results).trimEnd());
    } else {
      const over = sp.results.filter((r) => !r.ok);
      lines.push(
        '',
        `変換の速さ（個別ケース：fixtures/pdf/ の ${String(sp.results.length)} 件）：` +
          (over.length === 0 ? 'すべて目標以内。' : `目標を超えたもの ${over.map((r) => mdCell(r.title)).join('、')}。`) +
          '表は report.html にある。',
      );
    }
  }
  return `${lines.join('\n')}\n`;
}

export function report(
  out: string,
  benchmarkPath: string,
  speedPaths: readonly string[] = [],
): { rows: CaseRow[]; overall: number | null } {
  const benchmark = parseBenchmark(JSON.parse(readFileSync(benchmarkPath, 'utf8')));
  // 論文ごとの総合を先に、個別ケースを後に並べる。
  const speed = speedPaths
    .map((p) => parseSpeedData(JSON.parse(readFileSync(p, 'utf8'))))
    .sort((a, b) => (a.meta.kind === b.meta.kind ? 0 : a.meta.kind === 'papers' ? -1 : 1));
  const run = readJson<RunInfo>(join(out, 'run.json'));
  // 流したケース（cases/<id> があるもの）だけを、ベンチマークの順に並べる。
  const cases = benchmark.cases.filter((c) => existsSync(caseDir(out, c.id)));
  const rows = cases.map((c) => {
    const dir = caseDir(out, c.id);
    return buildRow(c, readJson<Metrics>(join(dir, 'metrics.json')), readJson<Vlm>(join(dir, 'vlm.json')));
  });
  writeFileSync(join(out, 'results.csv'), buildCsv(rows));
  writeFileSync(join(out, 'report.html'), buildHtml({ out, benchmark, run, rows, speed }));
  writeFileSync(join(out, 'summary.md'), buildSummaryMd(benchmark, run, rows, speed));
  const means = categoryMeans(rows.map((r) => ({ category: r.c.category, finalScore: r.finalScore })));
  return { rows, overall: overallScore(means) };
}

function parseReportArgs(args: readonly string[], cwd: string): { out: string; benchmark: string; speed: string[] } {
  let out: string | null = null;
  let benchmark: string | null = null;
  const speed: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    const v = args[i + 1];
    if ((arg === '--out' || arg === '--benchmark' || arg === '--speed') && (v === undefined || v.startsWith('--'))) {
      throw new Error(`${arg} の後ろに値を渡してください`);
    }
    if (arg === '--out') out = resolve(cwd, v ?? '');
    else if (arg === '--benchmark') benchmark = resolve(cwd, v ?? '');
    else if (arg === '--speed') speed.push(resolve(cwd, v ?? ''));
    else throw new Error(`知らない引数です: ${printable(arg)}`);
    i += 1;
  }
  if (out === null) throw new Error('--out に出力先を渡してください');
  if (benchmark === null) throw new Error('--benchmark にベンチマークの JSON のパスを渡してください');
  return { out, benchmark, speed };
}

if (import.meta.main) {
  try {
    const { out, benchmark, speed } = parseReportArgs(process.argv.slice(2), process.cwd());
    const { rows, overall } = report(out, benchmark, speed);
    process.stdout.write(
      `report: ${String(rows.length)} 件、全体の点 ${fmt(overall)}。${join(out, 'report.html')} 、results.csv、summary.md を書いた\n`,
    );
  } catch (err) {
    process.stderr.write(`report: ${printable(err instanceof Error ? err.message : String(err))}\n`);
    process.exitCode = 1;
  }
}
