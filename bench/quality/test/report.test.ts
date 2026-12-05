// 見た目のベンチマークの報告と VLM の採点の、純粋な部分の単体テスト（RUBRIC.md「総合の点と評価」「VLM の採点」、ADR-0016）。

import { describe, expect, it } from 'vitest';
import type { Case, Metrics, Vlm } from '../shared/case-types.ts';
import { parseAgyOutput, parseJudgement, parseStreamOutput, rubricVlmSection, vlmScoreOf } from '../vlm/judge.ts';
import {
  buildCsv,
  buildRow,
  buildSummaryMd,
  categoryMeans,
  csvField,
  csvText,
  escapeHtml,
  finalScoreOf,
  gradeOf,
  overallScore,
} from '../report/report.ts';

const baseCase: Case = {
  id: 'text-title',
  category: 'text',
  subcategory: '題名',
  mode: 'text',
  page: 1,
  clip: [0, 0, 10, 10],
  render: { selector: 'h1' },
};

function metrics(found: boolean, ruleScore: number): Metrics {
  return { id: 'text-title', category: 'text', mode: 'text', found, metrics: { text_sim: 0.9 }, ruleScore, diffs: [], notes: [] };
}

describe('評価', () => {
  it('90 以上を A、75 以上を B、60 以上を C、それより下を D にする', () => {
    expect([90, 89.9, 75, 74.9, 60, 59.9, 0].map(gradeOf)).toEqual(['A', 'B', 'B', 'C', 'C', 'D', 'D']);
  });
});

describe('総合の点', () => {
  it('ルールの点と VLM の点を半分ずつ足す', () => {
    expect(finalScoreOf(true, 80, 61)).toBe(70.5);
  });
  it('VLM の点がなければルールの点だけにする', () => {
    expect(finalScoreOf(true, 80, null)).toBe(80);
  });
  it('表示で見つからなければ 0 にする', () => {
    expect(finalScoreOf(false, 80, 100)).toBe(0);
  });
  it('VLM が失敗したケースは vlm_status に理由を書き、ルールの点だけを使う', () => {
    const vlm: Vlm = { id: 'text-title', status: 'error', error: '45 秒で返らなかった' };
    const row = buildRow(baseCase, metrics(true, 80), vlm);
    expect(row.finalScore).toBe(80);
    expect(row.vlmStatus).toBe('error: 45 秒で返らなかった');
  });
  it('丸めない総合の点で評価し、89.955 点は 90 点に上げずに B にする', () => {
    const vlm: Vlm = {
      id: 'text-title',
      status: 'ok',
      scores: { content: 4, structure: 5, typography: 5, fidelity: 5 },
      vlmScore: vlmScoreOf({ content: 4, structure: 5, typography: 5, fidelity: 5 }),
      comment: 'x',
    };
    const row = buildRow(baseCase, metrics(true, 86.16), vlm);
    expect(row.finalScore).toBeCloseTo(89.955, 9);
    expect(row.grade).toBe('B');
  });
  it('CSV には点を小数第 1 位に丸めて書く', () => {
    const csv = buildCsv([buildRow(baseCase, metrics(true, 86.16), null)]);
    expect(csv.split('\r\n')[1]?.split(',').slice(5, 8)).toEqual(['86.2', '', '86.2']);
  });
  it('表示で見つからないケースは VLM の点も 0 にする', () => {
    const row = buildRow(baseCase, metrics(false, 50), null);
    expect([row.ruleScore, row.vlmScore, row.finalScore, row.grade]).toEqual([0, 0, 0, 'D']);
  });
});

describe('ベンチマーク全体の点', () => {
  it('カテゴリの平均をさらにカテゴリについて平均し、ケースの多いカテゴリに偏らない', () => {
    const means = categoryMeans([
      { category: 'text', finalScore: 100 },
      { category: 'text', finalScore: 100 },
      { category: 'text', finalScore: 100 },
      { category: 'figure', finalScore: 0 },
    ]);
    expect(means).toEqual([
      { category: 'text', count: 3, mean: 100 },
      { category: 'figure', count: 1, mean: 0 },
    ]);
    expect(overallScore(means)).toBe(50);
  });
  it('ケースがなければ null にする', () => {
    expect(overallScore([])).toBeNull();
  });
});

describe('CSV', () => {
  it('カンマ、二重引用符、改行を含む欄だけを二重引用符で囲み、中の二重引用符を重ねる', () => {
    expect(csvField('a,b')).toBe('"a,b"');
    expect(csvField('say "hi"')).toBe('"say ""hi"""');
    expect(csvField('1\n2')).toBe('"1\n2"');
    expect(csvField('plain')).toBe('plain');
    expect(csvField(null)).toBe('');
  });
  it('式として読まれる先頭の文字には ' + "' を前に付ける", () => {
    expect(csvText('=1+1')).toBe("'=1+1");
    expect(csvText('-x')).toBe("'-x");
  });
  it('BOM で始まり、行末を CRLF にし、指標の列を RUBRIC.md の順に並べる', () => {
    const csv = buildCsv([buildRow(baseCase, metrics(true, 80), null)]);
    expect(csv.startsWith('﻿id,category,subcategory,mode,found,rule_score,vlm_score,final_score,grade,vlm_status,text_sim,vlm_content')).toBe(true);
    expect(csv.split('\r\n')[1]).toBe('text-title,text,題名,text,true,80,,80,B,skipped: VLM を流していない,0.9,,,,,');
  });
});

describe('HTML と Markdown', () => {
  it('HTML に入れる文字を逃がす', () => {
    expect(escapeHtml(`<a href="x">'&'</a>`)).toBe('&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;');
  });
  it('summary.md に 4 つのカテゴリを、ケースのないカテゴリも含めて書く', () => {
    const benchmark = {
      name: 'attention',
      title: 'T',
      source: { url: 'https://example.com/a.pdf', sha256: '0'.repeat(64), fileName: 'a.pdf' },
      viewport: { width: 1280, height: 800 },
      cases: [baseCase],
    };
    const md = buildSummaryMd(benchmark, null, [buildRow(baseCase, metrics(true, 80), null)]);
    expect(md).toContain('| 文字 | 80.0 | B | 1 |');
    expect(md).toContain('| 図 | — | — | 0 |');
    expect(md).toContain('- `text-title`（題名）：80.0（B）');
  });
});

describe('VLM の採点', () => {
  it('4 つの観点の平均 m を (m − 1) / 4 × 100 にする', () => {
    expect(vlmScoreOf({ content: 5, structure: 5, typography: 5, fidelity: 5 })).toBe(100);
    expect(vlmScoreOf({ content: 1, structure: 1, typography: 1, fidelity: 1 })).toBe(0);
    expect(vlmScoreOf({ content: 5, structure: 5, typography: 3, fidelity: 4 })).toBe(81.25);
  });
  it('1〜5 の整数でない点と空の講評を拒む', () => {
    expect(() => parseJudgement({ content: 6, structure: 1, typography: 1, fidelity: 1, comment: 'x' })).toThrow();
    expect(() => parseJudgement({ content: 2.5, structure: 1, typography: 1, fidelity: 1, comment: 'x' })).toThrow();
    expect(() => parseJudgement({ content: 1, structure: 1, typography: 1, fidelity: 1, comment: ' ' })).toThrow();
  });
  it('stream-json の出力から、モデルの名前と structured_output を取り出す', () => {
    const out = [
      JSON.stringify({ type: 'system', subtype: 'init', model: 'claude-sonnet-x' }),
      'not json',
      JSON.stringify({
        type: 'result',
        subtype: 'success',
        is_error: false,
        structured_output: { content: 5, structure: 4, typography: 4, fidelity: 3, comment: '細部が少し違う。' },
      }),
    ].join('\n');
    const r = parseStreamOutput(out, 'sonnet');
    expect(r.model).toBe('claude-sonnet-x');
    expect(r.scores).toEqual({ content: 5, structure: 4, typography: 4, fidelity: 3 });
  });
  it('result の行が失敗なら投げる', () => {
    const out = JSON.stringify({ type: 'result', subtype: 'error_during_execution', is_error: true, result: 'rate limited' });
    expect(() => parseStreamOutput(out, 'sonnet')).toThrow(/rate limited/);
  });
  it('RUBRIC.md から VLM の採点の節だけを切り出す', () => {
    const md = '# x\n## ルール\nA\n## VLM の採点（VLM as a Judge）\n基準\n## 総合\nB';
    expect(rubricVlmSection(md)).toBe('## VLM の採点（VLM as a Judge）\n基準');
  });
});

describe('parseAgyOutput', () => {
  const ok = { content: 4, structure: 5, typography: 3, fidelity: 4, comment: '根号が崩れている。' };

  it('structured_output から点と講評を読む', () => {
    const r = parseAgyOutput(JSON.stringify({ status: 'SUCCESS', response: '', structured_output: ok }), 'gemini-x');
    expect(r).toEqual({ scores: { content: 4, structure: 5, typography: 3, fidelity: 4 }, comment: '根号が崩れている。', model: 'gemini-x' });
  });

  it('structured_output がなければ、response の中の JSON を読む', () => {
    const r = parseAgyOutput(JSON.stringify({ status: 'SUCCESS', response: `結果：${JSON.stringify(ok)}` }), 'm');
    expect(r.scores.typography).toBe(3);
  });

  it('status が SUCCESS でなければ、error の文言で失敗する', () => {
    expect(() => parseAgyOutput(JSON.stringify({ status: 'ERROR', error: 'quota exceeded' }), 'm')).toThrow('quota exceeded');
  });

  it('JSON でない出力と、範囲の外の点を断る', () => {
    expect(() => parseAgyOutput('not json', 'm')).toThrow('JSON');
    expect(() =>
      parseAgyOutput(JSON.stringify({ status: 'SUCCESS', structured_output: { ...ok, content: 6 } }), 'm'),
    ).toThrow('content');
  });
});
