// 脚注の E2E の確認（設計書 9 章「表示の状態」の題名の脚注、本文の脚注、脚注のカード、14 章「E2E」）。
// viewer と reader で同じ確認をするため、footnotes.spec.ts と reader.spec.ts から呼ぶ。期待値は fixtures/tex/footnotes.tex から書いた。

import type { Page } from '@playwright/test';
import { expect } from './fixtures.ts';

/** 要素の、画面の座標での上端と下端と字の大きさ（px）。 */
async function metrics(page: Page, selector: string): Promise<{ top: number; bottom: number; fontSize: number }> {
  return page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, fontSize: parseFloat(getComputedStyle(el).fontSize) };
  });
}

/**
 * footnotes.pdf で、題名の脚注が著者の欄のすぐ下に本文より小さい字で出て、著者名の右肩の記号がそこへのリンクになることと、
 * 本文の脚注が本文より小さい字の囲みに入り、本文の右肩の番号にマウスを載せると脚注のカードが出て「脚注へ移動」で脚注へ移ることを確かめる。
 * @param prefix 本文とカードの data-testid の接頭辞。
 */
export async function expectFootnotes(page: Page, prefix: 'viewer' | 'reader'): Promise<void> {
  const article = page.getByTestId(`${prefix}-article`);
  const authors = page.getByTestId(`${prefix}-doc-authors`);
  const article$ = `[data-testid="${prefix}-article"]`;

  // 題名の脚注：本文の列の先頭に、著者の欄のすぐ下に、本文より小さい字で記号ごとに並ぶ。
  const titleNotes = article.locator('.title-notes');
  await expect(titleNotes).toBeVisible();
  await expect(titleNotes.locator('.footnote')).toHaveText([
    /^∗\s*Equal contribution\. The order of the names was decided by a coin\.$/,
    /^†\s*Work done while visiting the Example Lab\.$/,
    /^Fixture Conference on Page Layout \(FCPL 2026\), Nowhere\.$/,
  ]);
  expect(await article.evaluate((el) => el.firstElementChild?.classList.contains('title-notes'))).toBe(true);
  const authorsBox = await metrics(page, `[data-testid="${prefix}-doc-authors"]`);
  const notesBox = await metrics(page, `${article$} .title-notes`);
  const paragraph = await metrics(page, `${article$} [data-testid="viewer-paragraph"]`);
  expect(notesBox.top - authorsBox.bottom).toBeGreaterThanOrEqual(0);
  expect(notesBox.top - authorsBox.bottom).toBeLessThan(40);
  expect(notesBox.fontSize).toBeLessThan(paragraph.fontSize);
  // 題名の脚注の文は、本文の節には出ない。
  await expect(article.locator('section').filter({ hasText: 'Equal contribution' })).toHaveCount(0);

  // 著者名の右肩の記号は、題名の脚注へのリンクになり、押すとその脚注へ移る。
  const authorLinks = authors.locator('a');
  await expect(authorLinks).toHaveText(['∗', '∗', '†']);
  expect(await authorLinks.evaluateAll((as) => as.map((a) => a.getAttribute('href')))).toEqual(['#fn-1', '#fn-1', '#fn-2']);
  await expect(authors).toHaveText('Alice Example∗ Bob Example∗ Carol Example†');
  // 著者の欄は、横に並ぶ 3 人を 3 つのセルにした格子にし、記号を上付きにする（設計書 9 章「表示の状態」の題名の見出し）。
  await expect(authors.locator('.authors .author')).toHaveText(['Alice Example∗', 'Bob Example∗', 'Carol Example†']);
  await expect(authors.locator('sup > a')).toHaveCount(3);
  await authorLinks.nth(2).click();
  await expect(page).toHaveURL(/#fn-2$/);

  // 本文の脚注：本文より小さい字の、背景のある囲みに入る。
  const boxes = article.locator('.footnotes');
  await expect(boxes).toHaveCount(2);
  const boxStyle = await boxes.first().evaluate((el) => ({
    fontSize: parseFloat(getComputedStyle(el).fontSize),
    background: getComputedStyle(el).backgroundColor,
  }));
  expect(boxStyle.fontSize).toBeLessThan(paragraph.fontSize);
  expect(boxStyle.background).not.toBe('rgba(0, 0, 0, 0)');
  await expect(boxes.nth(1).getByTestId('viewer-footnote')).toHaveText([/^2\s*A short note\.$/, /^3\s*Another short note\.$/, /^4\s*This note is pointed to by a mark that follows a space\.$/]);

  // 右肩の番号：上付きのリンクで、マウスを載せると脚注のカードが出て、「脚注へ移動」で脚注へ移る。
  const ref = article.locator('sup.footnote-ref a[href="#fn-7"]');
  await expect(ref).toHaveText('4');
  const card = page.getByTestId(`${prefix}-reference-card`);
  await ref.scrollIntoViewIfNeeded();
  await ref.hover();
  await expect(card).toBeVisible();
  await expect(page.getByTestId(`${prefix}-reference-card-label`)).toHaveText('脚注');
  await expect(page.getByTestId(`${prefix}-reference-card-text`)).toHaveText(/^4\s*This note is pointed to by a mark that follows a space\.$/);
  await expect(page.getByTestId(`${prefix}-reference-card-search`)).toBeHidden();
  await expect(page.getByTestId(`${prefix}-reference-card-copy`)).toBeHidden();
  await card.getByRole('link', { name: '脚注へ移動' }).click();
  await expect(card).toBeHidden();
  await expect(page).toHaveURL(/#fn-7$/);
  await expect(page.locator('#fn-7')).toBeInViewport();
  await page.mouse.move(0, 0);

  // キーボード：右肩の番号にフォーカスすると開き、Esc で閉じる。
  const first = article.locator('sup.footnote-ref a[href="#fn-4"]');
  await first.focus();
  await expect(card).toBeVisible();
  await expect(page.getByTestId(`${prefix}-reference-card-text`)).toHaveText(/^1\s*The first body note sits on the first page/);
  await page.keyboard.press('Escape');
  await expect(card).toBeHidden();
}
