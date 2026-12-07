// コアの TeX の許可リストの各コマンドと、確認用の PDF から組み立てた TeX を、KaTeX が設計書 7 章の設定で例外なく描ける
// （ADR-0004「使うコマンドの許可リスト」、設計書 14 章「数式」、docs/dev/testing.md「テストの層」）。
// 許可リストは crates/pdf2html-core/src/math/tex.rs の印の行の間から読む（Rust と TypeScript で 2 か所に書かないため）。
// 組み立てた TeX は crates/pdf2html-core/src/math/fixture_tests.rs が fixtures/tex/<名前>.math-out.txt に書き出したもの。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import katex from 'katex';
import { describe, expect, it } from 'vitest';
import { katexOptions } from '../../src/viewer/render-math.ts';

const root = join(import.meta.dirname, '..', '..', '..');

/** tex.rs の「許可リストの始まり」から「許可リストの終わり」までの、コマンドの名前。 */
function allowedCommands(): string[] {
  const source = readFileSync(join(root, 'crates', 'pdf2html-core', 'src', 'math', 'tex.rs'), 'utf8');
  const start = source.indexOf('// 許可リストの始まり');
  const end = source.indexOf('// 許可リストの終わり');
  if (start < 0 || end < start) throw new Error('tex.rs に許可リストの印がない');
  return [...source.slice(start, end).matchAll(/\(b"([A-Za-z]+)"/g)].map((m) => m[1] ?? '');
}

const SIZED = new Set(['bigl', 'bigr', 'Bigl', 'Bigr', 'biggl', 'biggr', 'Biggl', 'Biggr']);
const ONE_ARG = new Set([
  'mathrm',
  'mathbf',
  'mathfrak',
  'hat',
  'tilde',
  'bar',
  'dot',
  'ddot',
  'vec',
  'acute',
  'grave',
  'breve',
  'check',
  'overline',
  'sqrt',
]);
const UPPER_ARG = new Set(['mathbb', 'mathcal', 'mathscr']);

/** コアが組み立てる形で、そのコマンドを使う TeX。 */
function sample(name: string): string {
  if (name === 'frac') return '\\frac{a}{b}';
  if (name === 'overset') return 'a \\overset{\\text{def}}{=} b';
  if (name === 'left' || name === 'right') return '\\left( a \\right)';
  if (SIZED.has(name)) return `\\${name}(`;
  if (name === 'begin' || name === 'end') return '\\begin{aligned} a &= b \\\\ {}[0, 1] &= c \\end{aligned}';
  if (name === 'text' || name === 'texttt') return `\\${name}{a b}`;
  if (name.startsWith('text')) return `\\text{\\${name}{}}`;
  if (UPPER_ARG.has(name)) return `\\${name}{R}`;
  if (ONE_ARG.has(name)) return `\\${name}{x}`;
  return `x \\${name} y`;
}

describe('許可リスト（KaTeX との結合）', () => {
  const names = allowedCommands();

  it('許可リストを tex.rs から読める', () => {
    expect(names).toContain('frac');
    expect(names).toContain('mathbb');
    expect(names).not.toContain('href');
  });

  it.each(names)('\\%s を設計書 7 章の設定で例外なく描ける', (name) => {
    expect(() => katex.renderToString(sample(name), katexOptions(true))).not.toThrow();
    expect(() => katex.renderToString(sample(name), katexOptions(false))).not.toThrow();
  });

  it('cases の環境を設計書 7 章の設定で例外なく描ける', () => {
    const tex = 'f = \\begin{cases} 1 & x > 0 \\\\ 0 & \\text{otherwise} \\end{cases}';
    expect(() => katex.renderToString(tex, katexOptions(true))).not.toThrow();
  });
  it.each(['\\{', '\\}', '\\$', '\\&', '\\#', '\\_', '\\%', '\\|'])('1 文字のコマンド %s を例外なく描ける', (tex) => {
    expect(() => katex.renderToString(tex, katexOptions(false))).not.toThrow();
  });

  it('\\text{…} の中で書き換えた特別な文字を、元の文字として描く', () => {
    const tex = '\\text{a\\textbackslash{}\\{\\}\\$\\&\\#\\_\\%\\textasciicircum{}\\textasciitilde{}}';
    const html = katex.renderToString(tex, katexOptions(false));
    // MathML の mtext は `{}` で分かれるので、つないで比べる。
    const text = [...html.matchAll(/<mtext>(.*?)<\/mtext>/g)].map((m) => m[1]).join('');
    expect(text).toBe('a\\{}$&amp;#_%^~');
  });
});

describe('確認用の PDF から組み立てた TeX（KaTeX との結合）', () => {
  // math-limits.tex の別行数式の期待値（コアの単体テスト crates/pdf2html-core/tests/fixtures.rs が出力と比べる）。
  const limits = readFileSync(join(root, 'fixtures', 'tex', 'math-limits.display.txt'), 'utf8')
    .split('\n')
    .filter((l) => l !== '' && !l.startsWith('%'));
  it('math-limits の別行数式の期待値が 4 つある', () => {
    expect(limits).toHaveLength(4);
  });
  it.each(limits)('math-limits：%s を例外なく描ける', (tex) => {
    expect(() => katex.renderToString(tex, katexOptions(true))).not.toThrow();
  });

  for (const name of ['math-cm', 'math-ptm']) {
    const lines = readFileSync(join(root, 'fixtures', 'tex', `${name}.math-out.txt`), 'utf8')
      .split('\n')
      .filter((l) => /^[DI]\t/.test(l) && !l.slice(2).startsWith('!'));

    it(`${name} の組み立てた TeX が 1 つ以上ある`, () => {
      expect(lines.length).toBeGreaterThan(0);
    });

    it.each(lines)(`${name}：%s を例外なく描ける`, (line) => {
      const display = line.startsWith('D');
      expect(() => katex.renderToString(line.slice(2), katexOptions(display))).not.toThrow();
    });
  }
});
