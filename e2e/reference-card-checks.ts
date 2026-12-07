// 参考文献のカードの E2E の確認（設計書 9 章「表示の状態」の参考文献のカード、14 章「E2E」）。
// viewer と reader で同じ確認をするため、paper.spec.ts と reader.spec.ts から呼ぶ。期待値は fixtures/tex/paper.tex の \bibitem{weights} から書いた。

import type { Page } from '@playwright/test';
import { expect } from './fixtures.ts';

const ITEM_TEXT = /^\[2\]\s*B\. Example\. Exponential weights for sensor displays\. Notes on Small Devices, 2\(3\):10.12, 2021\.$/;

/** 最初に合う要素の、画面の座標での位置。 */
async function box(page: Page, selector: string): Promise<{ top: number; bottom: number; left: number; right: number }> {
  return page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
  });
}

/**
 * paper.pdf の本文の [2] の引用で、マウス、キーボード、タッチのそれぞれでカードが出て、「Google Scholar で検索」で検索のページを開き、「項目へ移動」で項目へ移ることを確かめる。
 * @param prefix 本文とカードの data-testid の接頭辞。
 */
export async function expectReferenceCard(page: Page, prefix: 'viewer' | 'reader'): Promise<void> {
  const article = page.getByTestId(`${prefix}-article`);
  const cite = article.locator('a[href="#bib-2"]').first();
  const card = page.getByTestId(`${prefix}-reference-card`);
  const text = page.getByTestId(`${prefix}-reference-card-text`);
  const jump = card.getByRole('link', { name: '項目へ移動' });
  await expect(card).toBeHidden();

  // マウス：載せると、ラベル、項目の文、項目へ移るリンクのカードが、リンクのすぐ下か上に、画面の内に出る。
  await cite.scrollIntoViewIfNeeded();
  await cite.hover();
  await expect(card).toBeVisible();
  await expect(page.getByTestId(`${prefix}-reference-card-label`)).toHaveText('参考文献');
  await expect(text).toHaveText(ITEM_TEXT);
  await expect(page.getByTestId(`${prefix}-reference-card-icon`).locator('svg')).toBeVisible();
  await expect(cite).toHaveAttribute('aria-describedby', `${prefix}-reference-card`);
  // 写した項目は ID と data-testid を持たず、元の項目と重ならない。
  await expect(page.locator('[id="bib-2"]')).toHaveCount(1);
  await expect(text.locator('[id], [data-testid]')).toHaveCount(0);
  const citeBox = await box(page, `[data-testid="${prefix}-article"] a[href="#bib-2"]`);
  const cardBox = await box(page, `[data-testid="${prefix}-reference-card"]`);
  const viewport = page.viewportSize();
  expect(viewport).not.toBeNull();
  expect(cardBox.top >= citeBox.bottom || cardBox.bottom <= citeBox.top).toBe(true);
  expect(Math.min(Math.abs(cardBox.top - citeBox.bottom), Math.abs(citeBox.top - cardBox.bottom))).toBeLessThan(20);
  expect(cardBox.left).toBeGreaterThanOrEqual(0);
  expect(cardBox.right).toBeLessThanOrEqual(viewport?.width ?? 0);

  // 「Google Scholar で検索」は、番号を除いた項目の文を q にした Google Scholar を、参照元を付けずに新しいタブで開き、カードを閉じる（ADR-0015）。
  // Google には接続せず、後から足した route（先に足した fixture の route より先に当たる）で手元で応える。
  const search = page.getByTestId(`${prefix}-reference-card-search`);
  await expect(search).toHaveText('Google Scholar で検索');
  await expect(search).toHaveAttribute('target', '_blank');
  await expect(search).toHaveAttribute('rel', 'noopener noreferrer');
  const searched: { url: string; referer: string | undefined }[] = [];
  const context = page.context();
  await context.route('https://scholar.google.com/**', async (route) => {
    searched.push({ url: route.request().url(), referer: await route.request().headerValue('referer') ?? undefined });
    await route.fulfill({ status: 200, contentType: 'text/html', body: '<!doctype html><title>scholar</title>' });
  });
  const [scholar] = await Promise.all([context.waitForEvent('page'), search.click()]);
  await expect(card).toBeHidden();
  await expect.poll(() => searched.length).toBe(1);
  const opened = new URL(searched[0]?.url ?? '');
  expect(opened.origin + opened.pathname).toBe('https://scholar.google.com/scholar');
  expect([...opened.searchParams.keys()]).toEqual(['q']);
  expect(opened.searchParams.get('q')).toMatch(
    /^B\. Example\. Exponential weights for sensor displays\. Notes on Small Devices, 2\(3\):10.12, 2021\.$/,
  );
  expect(searched[0]?.referer).toBeUndefined();
  await scholar.close();
  await context.unroute('https://scholar.google.com/**');
  await page.bringToFront();

  // リンクからカードへマウスを動かしても閉じず、「項目へ移動」で項目へ移り、カードを閉じる。
  await page.mouse.move(0, 0);
  await cite.hover();
  await expect(card).toBeVisible();
  await jump.click();
  await expect(card).toBeHidden();
  await expect(page).toHaveURL(/#bib-2$/);
  await expect(page.locator('#bib-2')).toBeInViewport();
  await page.mouse.move(0, 0);

  // キーボード：フォーカスするとすぐ開き、Tab でカードのリンクに入り、Shift+Tab で引用に戻り、Esc で閉じる。
  await cite.focus();
  await expect(card).toBeVisible();
  await expect(text).toHaveText(ITEM_TEXT);
  await page.keyboard.press('Tab');
  await expect(jump).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(search).toBeFocused();
  await expect(card).toBeVisible();
  await page.keyboard.press('Shift+Tab');
  await expect(jump).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(cite).toBeFocused();
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(card).toBeHidden();
  await cite.blur();

  // タッチ：押すと移らずにカードを開き、カードの外を押すと閉じる。
  // fixture の Chromium の文脈はタッチを持たないので（hasTouch を付けていない）、タッチの PointerEvent を送る。
  await page.evaluate(() => {
    history.replaceState(null, '', location.pathname + location.search);
  });
  const urlBefore = page.url();
  await cite.dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true });
  await cite.dispatchEvent('pointerup', { pointerType: 'touch', isPrimary: true });
  await cite.dispatchEvent('click');
  await expect(card).toBeVisible();
  await expect(text).toHaveText(ITEM_TEXT);
  expect(page.url()).toBe(urlBefore);
  await page.getByTestId(`${prefix}-doc-header`).dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true });
  await expect(card).toBeHidden();
}

/**
 * カードが top layer に出て、本文に z-index の大きな要素（翻訳の拡張の原文の枠の代わり）を重ねても「項目へ移動」を押せることと、
 * 参考文献の一覧の項目の番号の外を押してもカードは開かず、番号のリンクに載せると「項目へ移動」のないカードが開き、
 * 「引用をコピー」で番号を除いた項目の文がクリップボードに入り、「本文の引用へ移動」で本文の引用へ移ることを確かめる。
 * @param prefix 本文とカードの data-testid の接頭辞。
 */
export async function expectReferenceCardOnTopAndFromLabel(page: Page, prefix: 'viewer' | 'reader'): Promise<void> {
  // origin に chrome-extension:// の URL を渡すと拒まれるので、origin を付けずにコンテキストの全体に与える（paper.spec.ts の「TeX をコピー」と同じ）。
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  const article = page.getByTestId(`${prefix}-article`);
  const cite = article.locator('a[href="#bib-2"]').first();
  const card = page.getByTestId(`${prefix}-reference-card`);
  const text = page.getByTestId(`${prefix}-reference-card-text`);
  const jump = card.getByRole('link', { name: '項目へ移動' });
  const copy = page.getByTestId(`${prefix}-reference-card-copy`);

  // top layer：開いたカードは :popover-open に合い、画面いっぱいの z-index の最大の要素より上に出る。
  await cite.scrollIntoViewIfNeeded();
  await cite.hover();
  await expect(card).toBeVisible();
  expect(await card.evaluate((el) => el.matches(':popover-open'))).toBe(true);
  await page.evaluate(() => {
    const cover = document.createElement('div');
    cover.id = 'e2e-cover';
    cover.style.cssText = 'position: fixed; inset: 0; z-index: 2147483647; background: rgb(250 245 230 / 0.9);';
    document.body.append(cover);
  });
  const jumpOnTop = await jump.evaluate((el) => {
    const r = el.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return hit !== null && (hit === el || el.contains(hit));
  });
  expect(jumpOnTop).toBe(true);
  await jump.click();
  await expect(card).toBeHidden();
  expect(await card.evaluate((el) => el.matches(':popover-open'))).toBe(false);
  await page.evaluate(() => {
    document.getElementById('e2e-cover')?.remove();
  });
  await page.mouse.move(0, 0);

  // 一覧の項目の番号の外を押しても、カードは開かない。
  const item = article.locator('#bib-2');
  const label = item.getByTestId(`${prefix}-reference-label-link`);
  await item.scrollIntoViewIfNeeded();
  await item.click();
  await expect(card).toBeHidden();

  // 刷られた番号も、項目の文と同じ字で、本文の引用と同じリンクの色にする。
  await page.mouse.move(0, 0);
  await expectLabelLikeLink(page, prefix, '#bib-2');

  // 項目の番号のリンクに載せると、その項目のカードが開き、「項目へ移動」は出ない。
  await expect(label).toHaveText('[2]');
  await expect(label).toHaveAttribute('href', '#bib-2');
  await label.hover();
  await expect(card).toBeVisible();
  await expect(text).toHaveText(ITEM_TEXT);
  await expect(jump).toBeHidden();
  await expect(page.getByTestId(`${prefix}-reference-card-search`)).toBeVisible();

  // 「引用をコピー」は、番号を除いた項目の文をクリップボードに書き、カードを閉じない。
  await expect(copy).toHaveText('引用をコピー');
  await copy.click();
  await expect(copy).toHaveText('コピーしました');
  await expect(card).toBeVisible();  expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(
    /^B\. Example\. Exponential weights for sensor displays\. Notes on Small Devices, 2\(3\):10.12, 2021\.$/,
  );

  // マウスで開いたカードは、マウスがカードから離れると閉じる。
  await page.mouse.move(0, 0);
  await expect(card).toBeHidden();

  // 番号のリンクにキーボードでフォーカスするとすぐ開き、Esc で閉じる。
  await label.blur();
  await label.focus();
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(card).toBeHidden();

  // 「本文の引用へ移動」：[2] は本文で 1 回だけ引くので 1 つのリンクにし、Tab で入って Enter で押すと、
  // 本文の引用へ移ってカードを閉じ、引用にフォーカスを移して強調する（設計書 9 章「表示の状態」の参考文献のカード）。
  await expect(cite).toHaveAttribute('id', new RegExp(`^${prefix}-cite-\\d+$`));
  const citeId = (await cite.getAttribute('id')) ?? '';
  await label.blur();
  await label.focus();
  await expect(card).toBeVisible();
  const backlink = page.getByTestId(`${prefix}-reference-card-backlink`);
  await expect(backlink).toHaveCount(1);
  await expect(backlink).toHaveText(/本文の引用へ移動$/);
  await expect(backlink).toHaveAttribute('href', `#${citeId}`);
  await page.keyboard.press('Tab');
  await expect(backlink).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(card).toBeHidden();
  await expect(page).toHaveURL(new RegExp(`#${citeId}$`));
  await expect(cite).toBeFocused();
  await expect(cite).toBeInViewport();
  await expect(cite).toHaveClass(/\bcitation-highlight\b/);
  // 引用へ移ってフォーカスしても、引用のカードは開かない。
  await expect(card).toBeHidden();
  await expect(cite).not.toHaveClass(/\bcitation-highlight\b/, { timeout: 5000 });
}

/**
 * 参考文献の一覧の項目 item の先頭のラベルのリンクが、項目の文と同じ大きさと書体で、本文の引用と同じリンクの色であることを確かめる
 * （設計書 9 章「表示の状態」の参考文献の一覧、issue #94）。
 */
async function expectLabelLikeLink(page: Page, prefix: 'viewer' | 'reader', itemSelector: string): Promise<void> {
  const article = page.getByTestId(`${prefix}-article`);
  const style = await article.evaluate((root, sel) => {
    const li = root.querySelector<HTMLElement>(sel);
    const link = li?.querySelector<HTMLElement>(':scope > .reference-label a');
    const cite = root.querySelector<HTMLElement>('p a[href^="#bib-"]');
    if (!li || !link || !cite) return null;
    const l = getComputedStyle(li);
    const a = getComputedStyle(link);
    return {
      size: [a.fontSize, l.fontSize],
      family: [a.fontFamily, l.fontFamily],
      color: [a.color, getComputedStyle(cite).color],
    };
  }, itemSelector);
  expect(style).not.toBeNull();
  expect(style?.size[0]).toBe(style?.size[1]);
  expect(style?.family[0]).toBe(style?.family[1]);
  expect(style?.color[0]).toBe(style?.color[1]);
}

/**
 * 番号の刷られていない参考文献の一覧（refs-authoryear.pdf）で、コアが作ったラベルが、マウスを載せなくても項目の先頭に見え、
 * マウスを載せると参考文献のカードが開くことを確かめる（設計書 9 章「表示の状態」の参考文献の一覧、issue #92）。
 * ラベルはカードと「本文の引用へ移動」の入り口なので、項目の外で切れたり透明だったりしてはならない。
 * @param prefix 本文とカードの data-testid の接頭辞。
 */
export async function expectGeneratedLabelsVisible(page: Page, prefix: 'viewer' | 'reader'): Promise<void> {
  const article = page.getByTestId(`${prefix}-article`);
  const items = article.locator('li.reference-hanging');
  await expect(items.first()).toBeVisible();
  // マウスを本文から外し、ホバーで出る見た目に頼らない。
  await page.mouse.move(0, 0);
  const count = await items.count();
  expect(count).toBeGreaterThan(0);
  for (let i = 0; i < count; i += 1) {
    const item = items.nth(i);
    await item.scrollIntoViewIfNeeded();
    const label = item.locator(':scope > .reference-label');
    const placed = await label.evaluate((el) => {
      const li = el.parentElement as HTMLElement;
      const r = el.getBoundingClientRect();
      const l = li.getBoundingClientRect();
      return {
        opacity: Number(getComputedStyle(el).opacity),
        insideItem: r.left >= l.left - 0.5 && r.right <= l.right + 0.5,
        width: r.width,
        text: (el.textContent ?? '').trim(),
      };
    });
    expect(placed.opacity).toBe(1);
    expect(placed.insideItem).toBe(true);
    expect(placed.width).toBeGreaterThan(0);
    expect(placed.text).toMatch(/^\[.+\]$/);
  }
  await expectLabelLikeLink(page, prefix, 'li.reference-hanging');
  const link = items.first().getByTestId(`${prefix}-reference-label-link`);
  await link.hover();
  await expect(page.getByTestId(`${prefix}-reference-card`)).toBeVisible();
}
