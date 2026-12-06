// 著者の欄の格子の E2E の確認（設計書 9 章「表示の状態」の題名の見出し、14 章「E2E」）。
// viewer と reader で同じ確認をするため、authors.spec.ts と reader.spec.ts から呼ぶ。期待値は fixtures/tex/authors-grid.tex から書いた。

import type { Page } from '@playwright/test';
import { expect } from './fixtures.ts';

/** 要素の矩形（画面の座標、px）。 */
interface Box {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/**
 * authors-grid.pdf で、題名の見出しの著者の欄が、段ごとにセルを横に並べて中央にそろえた格子になり、
 * セルの中に名前、所属、メールが中央にそろって縦に並び、名前が太字、メールが等幅で、右肩の記号が題名の脚注へのリンクになることを確かめる。
 * @param prefix data-testid の接頭辞。
 */
export async function expectAuthorGrid(page: Page, prefix: 'viewer' | 'reader'): Promise<void> {
  const authors = page.getByTestId(`${prefix}-doc-authors`);
  const rows = authors.getByTestId(`${prefix}-author-row`);
  await expect(rows).toHaveCount(3);
  const cell = (r: number) => rows.nth(r).getByTestId(`${prefix}-author-cell`);
  await expect(cell(0)).toHaveCount(4);
  await expect(cell(1)).toHaveCount(3);
  await expect(cell(2)).toHaveCount(1);
  const lines = (r: number, c: number) => cell(r).nth(c).getByTestId(`${prefix}-author-line`);
  await expect(lines(0, 0)).toHaveText(['Alice Example∗', 'Example Lab', 'alice@example.org']);
  await expect(lines(1, 1)).toHaveText(['Frank Figure∗†', 'University of Nowhere', 'frank@nowhere.edu']);
  await expect(lines(2, 0)).toHaveText(['Heidi Specimen∗‡', 'heidi.specimen@example.com']);

  // 配置：同じ段のセルは上端がそろって左から並び、下の段は上の段より下にある。段は著者の欄の中央にそろう。
  const layout = await authors.evaluate((el, p) => {
    const box = (e: Element): Box => {
      const r = e.getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
    };
    return {
      area: box(el),
      rows: Array.from(el.querySelectorAll(`[data-testid="${p}-author-row"]`)).map((row) => ({
        cells: Array.from(row.querySelectorAll(`[data-testid="${p}-author-cell"]`)).map((c) => ({
          box: box(c),
          lines: Array.from(c.querySelectorAll(`[data-testid="${p}-author-line"]`)).map((l) => {
            // 行の要素は幅いっぱいなので、中央そろえは文字の範囲で確かめる。
            const range = document.createRange();
            range.selectNodeContents(l);
            const r = range.getBoundingClientRect();
            const cs = getComputedStyle(l);
            return { left: r.left, right: r.right, top: r.top, weight: Number(cs.fontWeight), family: cs.fontFamily };
          }),
        })),
      })),
    };
  }, prefix);
  const center = (b: { left: number; right: number }) => (b.left + b.right) / 2;
  const areaCenter = center(layout.area);
  let prevBottom = -Infinity;
  for (const row of layout.rows) {
    const tops = row.cells.map((c) => c.box.top);
    expect(Math.max(...tops) - Math.min(...tops)).toBeLessThan(1);
    for (let i = 1; i < row.cells.length; i += 1) {
      expect(row.cells[i]?.box.left ?? 0).toBeGreaterThan(row.cells[i - 1]?.box.right ?? Infinity);
    }
    const span = { left: Math.min(...row.cells.map((c) => c.box.left)), right: Math.max(...row.cells.map((c) => c.box.right)) };
    expect(Math.abs(center(span) - areaCenter)).toBeLessThan(2);
    expect(Math.min(...tops)).toBeGreaterThan(prevBottom);
    prevBottom = Math.max(...row.cells.map((c) => c.box.bottom));
    for (const c of row.cells) {
      // セルの中の行は上から下に並び、どれもセルの中央にそろう。
      for (let i = 1; i < c.lines.length; i += 1) {
        expect(c.lines[i]?.top ?? 0).toBeGreaterThan(c.lines[i - 1]?.top ?? Infinity);
      }
      for (const l of c.lines) expect(Math.abs(center(l) - center(c.box))).toBeLessThan(2);
      // 名前は太字、メール（最後の行）は等幅、所属は太字でも等幅でもない。
      const [name, ...rest] = c.lines;
      const email = rest.at(-1);
      expect(name?.weight).toBeGreaterThanOrEqual(600);
      expect(email?.family).toMatch(/mono/i);
      expect(email?.weight).toBeLessThan(600);
      for (const affil of rest.slice(0, -1)) {
        expect(affil.weight).toBeLessThan(600);
        expect(affil.family).not.toMatch(/mono/i);
      }
    }
  }

  // 右肩の記号は上付きで、題名の脚注へのリンクになる。∗ は 8 人、† と ‡ は 1 人ずつ。
  const marks = authors.getByTestId(`${prefix}-author-mark`);
  await expect(marks).toHaveText(['∗', '∗', '∗', '∗', '∗', '∗†', '∗', '∗‡']);
  expect(await marks.first().evaluate((el) => getComputedStyle(el).verticalAlign)).toBe('super');
  const links = authors.locator('a');
  const hrefs = await links.evaluateAll((as) => as.map((a) => [a.textContent, a.getAttribute('href')]));
  expect(hrefs.length).toBe(10);
  const target = (label: string) => new Set(hrefs.filter(([t]) => t === label).map(([, h]) => h));
  expect(target('∗').size).toBe(1);
  expect(target('†').size).toBe(1);
  expect(target('‡').size).toBe(1);
  const daggerHref = [...target('†')][0] ?? '';
  await expect(page.locator(daggerHref)).toHaveText(/^†\s*Work done while visiting Example Lab\.$/);
}
