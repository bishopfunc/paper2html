// 見た目のベンチマークの撮影：viewer で論文を 1 回だけ開き、ケースごとに要素の render.png と render.json を書く（ADR-0016、RUBRIC.md）。
// 入口は run.ts（npm run bench:quality）で、値は環境変数（options.ts の ENV_*）で受け取る。拡張と PDF の配り方は e2e/fixtures.ts を使う。

import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from '../../../e2e/fixtures.ts';
import { waitForConversion } from '../../../e2e/layout-checks.ts';
import { caseDir, parseBenchmark, type Case, type RenderInfo, type Word } from '../shared/case-types.ts';
import { checkCases, readCaptureEnv } from '../shared/options.ts';

const env = readCaptureEnv(process.env);
const benchmark = parseBenchmark(JSON.parse(readFileSync(env.benchmarkPath, 'utf8')));
checkCases(env.cases, benchmark);
const selected = env.cases === null ? benchmark.cases : benchmark.cases.filter((c) => env.cases?.includes(c.id));

/** 配る PDF の URL のパス。ファイル名から作らないので、ファイル名に何が入っていても URL のパスにならない。 */
const PDF_NAME = 'bench-quality.pdf';
/** 遅れて描く図と画像にする数式を待つ上限。 */
const REGION_TIMEOUT_MS = 30_000;

test.use({ extraPdfs: { [PDF_NAME]: env.pdf }, viewport: benchmark.viewport });

/** ページの中で要素の文字、語の矩形、字の大きさなどを読む。page.evaluate に渡すので、外の変数を使わない。 */
function collect(
  el: Element,
  visualSelector: string | null,
): Omit<RenderInfo, 'id' | 'found'> {
  const box = el.getBoundingClientRect();
  const MATHML = '.katex-mathml';
  // viewer の操作のボタン（式の「TeX をコピー」など）は論文の文字ではないので、文字と語と字の大きさから除く。
  const EXCLUDED = `${MATHML}, button`;
  const excluded = (node: Node): boolean => node.parentElement?.closest(EXCLUDED) !== null;

  // innerText は、見えないように切り抜いただけの KaTeX の MathML も含めるので、読む間だけ消す。
  const style = document.createElement('style');
  style.textContent = `${EXCLUDED} { display: none !important; }`;
  document.head.append(style);
  const visible = (e: Element | null): string | null =>
    // KaTeX が縦の並びに入れる幅のない空白（U+200B）は見えないので除く。
    e instanceof HTMLElement ? e.innerText.replace(/\u200b/g, '').replace(/\s+/g, ' ').trim() : null;
  const text = visible(el) ?? '';
  const caption = el.matches('figcaption') ? el : el.querySelector('figcaption');
  const captionText = visible(caption);
  const equation = el.matches('div.equation') ? el : el.querySelector('div.equation');
  const equationNumber = visible(equation?.querySelector('.equation-number') ?? null);
  const tableEl = el.matches('table') ? el : el.querySelector('table');
  const table =
    tableEl === null
      ? null
      : {
          rows: [...tableEl.querySelectorAll('tr')].map((tr) =>
            [...tr.querySelectorAll('th, td')].map((cell) => visible(cell) ?? ''),
          ),
        };
  style.remove();

  const words: Word[] = [];
  const sizes: { size: number; weight: number }[] = [];
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    if (!(node instanceof Text) || excluded(node)) continue;
    const parent = node.parentElement;
    if (parent === null) continue;
    const cs = getComputedStyle(parent);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const data = node.data;
    let chars = 0;
    for (const m of data.matchAll(/[^\s\u200b]+/g)) {
      const range = document.createRange();
      range.setStart(node, m.index);
      range.setEnd(node, m.index + m[0].length);
      const rects = [...range.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
      if (rects.length === 0) continue;
      chars += m[0].length;
      // 行をまたぐ語は、いちばん大きい矩形を使う（行をまたいで囲むと、ほかの語に重なるため）。
      const first = rects[0];
      if (first === undefined) continue;
      const sameLine = rects.every((r) => Math.abs(r.top - first.top) < first.height / 2);
      const r = sameLine
        ? {
            left: Math.min(...rects.map((q) => q.left)),
            top: Math.min(...rects.map((q) => q.top)),
            right: Math.max(...rects.map((q) => q.right)),
            bottom: Math.max(...rects.map((q) => q.bottom)),
          }
        : rects.reduce((a, b) => (b.width * b.height > a.width * a.height ? b : a));
      words.push({
        x0: r.left - box.left,
        y0: r.top - box.top,
        x1: r.right - box.left,
        y1: r.bottom - box.top,
        text: m[0],
      });
    }
    if (chars > 0) sizes.push({ size: Number.parseFloat(cs.fontSize), weight: chars });
  }

  // 文字数で重みを付けた中央値。
  let fontSizePx: number | null = null;
  const total = sizes.reduce((s, x) => s + x.weight, 0);
  if (total > 0) {
    sizes.sort((a, b) => a.size - b.size);
    let acc = 0;
    for (const s of sizes) {
      acc += s.weight;
      if (acc * 2 >= total) {
        fontSizePx = s.size;
        break;
      }
    }
  }

  // .katex-mathml の textContent は、MathML の文字のあとに TeX の注釈（annotation）も含むので、注釈を除いて読む。
  const mathText = [...el.querySelectorAll(MATHML)]
    .map((m) => {
      const clone = m.cloneNode(true);
      if (!(clone instanceof Element)) return '';
      for (const a of clone.querySelectorAll('annotation')) a.remove();
      return clone.textContent ?? '';
    })
    .join(' ');
  const visualEl = visualSelector === null ? null : el.querySelector(visualSelector);
  const isImage =
    (visualEl?.querySelector('img.region-image') ?? null) !== null || el.querySelector('img.region-image') !== null;

  return {
    text,
    words,
    fontSizePx,
    mathText,
    equationNumber,
    captionText,
    table,
    isImage,
    width: box.width,
    height: box.height,
  };
}

/** 要素の中の図と画像にする数式の枠が、すべて描き終える（画像を読み込むか、描けなかった印が付く）まで待つ。 */
async function waitForRegions(locator: Locator): Promise<void> {
  await expect
    .poll(
      () =>
        locator.evaluate((el) => {
          const frames = [...(el.matches('.figure-frame, .math-frame') ? [el] : []), ...el.querySelectorAll('.figure-frame, .math-frame')];
          return frames.filter((f) => {
            if (f.classList.contains('is-failed')) return false;
            const img = f.querySelector('img.region-image');
            return !(img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0);
          }).length;
        }),
      { timeout: REGION_TIMEOUT_MS },
    )
    .toBe(0);
}

function writeJson(path: string, value: unknown): void {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

/**
 * 撮影の間だけ viewer の操作のボタン（式の「TeX をコピー」など）を隠す。
 * 論文の中身ではないのに、数式のインクの外接矩形と形の比較に入ってしまうため。場所は残し、組み方は変えない。
 * 上部のバーは、sticky を static にして文書の先頭に置いたままにする（場所は sticky と同じく流れの中に残る）。
 * スクロールで画面の上端に来た要素に上部のバーが重なり、段落の先頭の 2 行が隠れて撮れたため
 * （Attention の `math-inline-key-size`、2026-12-07）。
 */
const SCREENSHOT_STYLE = 'button { visibility: hidden !important; } .topbar { position: static !important; }';

async function captureCase(page: Page, c: Case): Promise<RenderInfo> {
  const dir = caseDir(env.out, c.id);
  mkdirSync(dir, { recursive: true });
  // 前の撮影の残りを、見つからなかったケースの結果と取り違えないよう消す。
  rmSync(join(dir, 'render.png'), { force: true });
  rmSync(join(dir, 'render-visual.png'), { force: true });
  const empty = {
    text: '',
    words: [],
    fontSizePx: null,
    mathText: '',
    equationNumber: null,
    captionText: null,
    table: null,
    isImage: false,
    width: 0,
    height: 0,
  };
  const base = page.locator(c.render.selector);
  const locator = (c.render.hasText === undefined ? base : base.filter({ hasText: c.render.hasText })).first();
  if ((await locator.count()) === 0) {
    const what = c.render.hasText === undefined ? c.render.selector : `${c.render.selector}（「${c.render.hasText}」を含む）`;
    return { id: c.id, found: false, error: `表示に ${what} が見つからない`, ...empty };
  }
  try {
    await locator.scrollIntoViewIfNeeded();
    await waitForRegions(locator);
    await locator.screenshot({ path: join(dir, 'render.png'), animations: 'disabled', caret: 'hide', style: SCREENSHOT_STYLE });
    const visualSelector = c.render.visualSelector ?? null;
    if (visualSelector !== null) {
      const visual = locator.locator(visualSelector).first();
      if ((await visual.count()) > 0) {
        await visual.screenshot({ path: join(dir, 'render-visual.png'), animations: 'disabled', caret: 'hide', style: SCREENSHOT_STYLE });
      }
    }
    const info = await locator.evaluate(collect, visualSelector);
    return { id: c.id, found: true, ...info };
  } catch (e) {
    rmSync(join(dir, 'render.png'), { force: true });
    rmSync(join(dir, 'render-visual.png'), { force: true });
    const message = e instanceof Error ? e.message.split('\n')[0] ?? e.message : String(e);
    return { id: c.id, found: false, error: `撮影に失敗した: ${message}`, ...empty };
  }
}

test(`${benchmark.name} の表示を撮る`, async ({ page, viewerUrl }) => {
  await page.goto(viewerUrl(PDF_NAME));
  await waitForConversion(page);
  // PDF の 120 dpi の切り抜きと同じ大きさで比べるため、CSS px を画素にそのまま写す（RUBRIC.md「画像の大きさをそろえる」）。
  expect(await page.evaluate(() => window.devicePixelRatio)).toBe(1);
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  for (const c of selected) {
    const info = await captureCase(page, c);
    writeJson(join(caseDir(env.out, c.id), 'render.json'), info);
    console.log(`${c.id}: ${info.found ? '撮った' : `見つからない（${info.error ?? ''}）`}`);
  }
});
