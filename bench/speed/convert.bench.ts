// fixtures/pdf/ の各 PDF と、引数で渡された手元の PDF の変換の時間を測る（設計書 14 章「速さ」、7 章「ワンクリック変換」の 9）。
// 1 秒の目標は、viewer を開いて（論文ではアイコンを押して）から、本文と数式を表示し終え、図と画像にする表と数式をすべて
// 描き終えるまで（pdf2html:complete、pdf2html:complete-since-click）に当てる（ADR-0020、ADR-0024）。
// 各 PDF を、拡張を読み込んだ新しいコンテキストで決まった回数だけ開き直し、中央値を目標と比べる（1 回目は、拡張を読み込んだ直後の冷えた状態）。
// 取得の時間（viewer の読み込みの開始から pdf2html:fetched の印まで）と、viewer が記録したほかの measure も出す。
// 段階ごとの measure（Worker と pdf.js と WASM の読み込み、抽出、複製、変換、KaTeX、最初の描画）は、各段階の担当が viewer に足すと、ここに自動で出る。
// 図と画像にする数式をすべて描く時間（pdf2html:render-all）と、取得を終えてから reader に渡す文書ができるまで
// （pdf2html:reader-document）も出す。reader に渡す文書は 1 秒の目標とは比べない（設計書 14 章「速さ」、ADR-0011）。
// 入口は bench/speed/run.ts（npm run bench）で、機種と日付はそちらが出す。結果は PR の本文に書く（docs/dev/testing.md）。

import type { CDPSession, Page } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, fixturePdfNames, test } from '../../e2e/fixtures.ts';
import { ENV_EXTENSION_DIR, TARGET_MS, benchTitle, median, readEnv, resultFileName, type SpeedResult } from './options.ts';

const { runs: RUNS, pdfs: localPdfs, out: OUT, papers: ONLY_PAPERS } = readEnv(process.env);
// --papers のときは、固定した論文（bench/speed/papers.json）だけを測り、fixtures/pdf/ の PDF は測らない。
const fixtures = ONLY_PAPERS ? [] : fixturePdfNames().map((name) => ({ name, label: name }));
const targets: { name: string; title: string; url: string | undefined }[] = [
  ...fixtures.map((t) => ({ name: t.name, title: benchTitle(t), url: undefined })),
  ...localPdfs.map((t) => ({ name: t.name, title: benchTitle(t), url: t.url })),
];
if (targets.length === 0) throw new Error('fixtures/pdf/ に PDF がありません。npm run fixtures で作ってください。');

test.use({ extraPdfs: Object.fromEntries(localPdfs.map((p) => [p.name, p.path])) });

// --papers：論文のオリジンのホストの権限を足した拡張の写しを読み込み、論文のホストへの要求を通す（ADR-0020、ADR-0021）。
const benchExtensionDir = process.env[ENV_EXTENSION_DIR];
if (ONLY_PAPERS && benchExtensionDir !== undefined && benchExtensionDir !== '') {
  test.use({
    extensionDir: benchExtensionDir,
    realUrlHosts: [...new Set(localPdfs.flatMap((p) => (p.url === undefined ? [] : [new URL(p.url).hostname])))],
    // route を使うと HTTP のキャッシュが効かず、タブの中で読み直す取得もネットワークに出るので、使わない（e2e/fixtures.ts）。
    routeRequests: false,
  });
}

/** 1 回の変換で読んだ時間（ms）。 */
interface Run {
  /**
   * 1 秒の目標と比べる時間。押した時刻（clicked）があれば押してから（pdf2html:complete-since-click）、
   * なければ viewer の読み込みの開始から（pdf2html:complete、取得を含む）、図をすべて描き終えるまで（ADR-0024）。
   */
  total: number;
  /** PDF をどこで取得したか（pdf2html:fetch-source。tab はアイコンを押したタブの中、network は viewer から）。 */
  source: string;
  afterFetch: number;
  fetch: number | null;
  measures: Record<string, number>;
}

/**
 * 変換が終わり、図をすべて描いて reader に渡す文書ができる（pdf2html:complete と pdf2html:reader-document が記録される）か、
 * エラーの状態になるまで待つ。
 */
async function waitForConversion(page: Page): Promise<void> {
  const state = () =>
    page.evaluate(() => {
      const recorded = (name: string): boolean => performance.getEntriesByName(name, 'measure').length > 0;
      if (recorded('pdf2html:complete') && recorded('pdf2html:reader-document')) return 'done';
      const error = document.querySelector('[data-testid="viewer-error"]');
      return error instanceof HTMLElement && !error.hidden ? `error: ${error.textContent ?? ''}` : 'running';
    });
  await expect.poll(state, { timeout: 60_000 }).not.toBe('running');
  const final = await state();
  expect(final, 'viewer がエラーの状態になった').toBe('done');
}

async function readRun(page: Page): Promise<Run> {
  const { measures, fetched, source } = await page.evaluate(() => ({
    measures: Object.fromEntries(
      performance
        .getEntriesByType('measure')
        .filter((m) => m.name.startsWith('pdf2html:'))
        .map((m) => [m.name, m.duration]),
    ),
    fetched: performance.getEntriesByName('pdf2html:fetched', 'mark')[0]?.startTime ?? null,
    source: String((performance.getEntriesByName('pdf2html:fetch-source', 'mark')[0] as PerformanceMark | undefined)?.detail ?? ''),
  }));
  const afterFetch = measures['pdf2html:after-fetch'];
  const total = measures['pdf2html:complete-since-click'] ?? measures['pdf2html:complete'];
  if (afterFetch === undefined || total === undefined) throw new Error('pdf2html:after-fetch か pdf2html:complete の measure がない');
  return { total, source, afterFetch, fetch: fetched, measures };
}

async function chromiumVersion(cdp: CDPSession): Promise<string> {
  const { product } = await cdp.send('Browser.getVersion');
  return product;
}

const ms = (v: number): string => `${v.toFixed(1)} ms`;

for (const target of targets) {
  test(`${target.title} の変換が、viewer を開いてから取得と図の描画を含めて 1 秒以内に終わる（${String(RUNS)} 回の中央値）`, async ({
    page,
    viewerUrl,
    extensionId,
  }, testInfo) => {
    // 1 回の変換は 60 秒まで待つ。開く回数に合わせてテストの制限時間を延ばす。
    test.setTimeout(30_000 + RUNS * 60_000);
    const lines: string[] = [];
    const log = (line: string): void => {
      lines.push(line);
      console.log(line);
    };
    const cdp = await page.context().newCDPSession(page);
    const chromium = await chromiumVersion(cdp);
    log(`${target.title}（${chromium}）`);
    await cdp.detach();

    // viewer は変換を終えると reader のタブを自動で開き（ADR-0009）、reader が表示し終えると viewer のタブを閉じる（ADR-0010）。
    // e2e/fixtures.ts が拡張のページの reader 宛ての chrome.tabs.create を記録するだけにするので、reader は開かない。
    // そのため、同じ viewer のタブで RUNS 回開き直せ、開いた reader が次の回の変換と CPU を取り合うこともない。
    // 本物の URL の論文は、利用者が論文をタブで開いている状態から測る（ADR-0020、ADR-0021）。
    // まず論文の URL をタブで開き（Chrome が本物の回線から取得して表示する。この時間は数えない）、
    // アイコンを押したときの service worker と同じく、openerTabId と押した時刻（clicked）を付けて viewer を開く。
    // Playwright ではアイコンを押せないので、押す代わりに service worker の中で viewer のタブを作る。
    const url = target.url;
    const context = page.context();
    const serviceWorker = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'));
    if (url !== undefined) {
      await page.goto(url, { waitUntil: 'networkidle' });
    }
    const results: Run[] = [];
    for (let i = 0; i < RUNS; i += 1) {
      let viewer = page;
      if (url === undefined) {
        await page.goto(viewerUrl(target.name));
      } else {
        const opened = context.waitForEvent('page');
        await serviceWorker.evaluate(
          async ({ src, viewerPage }) => {
            const [tab] = await chrome.tabs.query({ url: src });
            if (tab?.id === undefined) throw new Error('論文のタブが見つからない');
            const u = new URL(viewerPage);
            u.searchParams.set('src', src);
            u.searchParams.set('clicked', String(Date.now()));
            await chrome.tabs.create({ url: u.href, openerTabId: tab.id, index: tab.index + 1 });
          },
          { src: url, viewerPage: `chrome-extension://${extensionId}/viewer.html` },
        );
        viewer = await opened;
      }
      await waitForConversion(viewer);
      const run = await readRun(viewer);
      results.push(run);
      log(
        `  ${String(i + 1)} 回目：総合 ${ms(run.total)}（取得元 ${run.source}）、取得のあと ${ms(run.afterFetch)}、読み込みから取得の終わりまで ${run.fetch === null ? '不明' : ms(run.fetch)}`,
      );
      // 論文のときは、次の回のために viewer のタブを閉じる（論文のタブは開いたままにする）。
      if (viewer !== page) await viewer.close();
    }

    const totals = results.map((r) => r.total);
    const center = median(totals);
    const afterFetch = results.map((r) => r.afterFetch);
    log(
      `  総合：中央値 ${ms(center)}、最小 ${ms(Math.min(...totals))}、最大 ${ms(Math.max(...totals))}、1 回目 ${ms(totals[0] ?? Number.NaN)}`,
    );
    const names = [...new Set(results.flatMap((r) => Object.keys(r.measures)))].sort();
    for (const name of names) {
      const values = results.flatMap((r) => (r.measures[name] === undefined ? [] : [r.measures[name]]));
      log(`  ${name}：中央値 ${ms(median(values))}`);
    }
    testInfo.annotations.push({ type: 'bench', description: lines.join('\n') });

    // --out のときは、目標と比べる前に結果を書く。超えた PDF の結果も報告に出すため。
    if (OUT !== null) {
      const readerDocument = results.flatMap((r) => {
        const v = r.measures['pdf2html:reader-document'];
        return v === undefined ? [] : [v];
      });
      const result: SpeedResult = {
        title: target.title,
        chromium,
        runs: RUNS,
        total: { median: center, min: Math.min(...totals), max: Math.max(...totals), first: totals[0] ?? Number.NaN },
        source: [...new Set(results.map((r) => r.source))].join('、'),
        afterFetch: { median: median(afterFetch), min: Math.min(...afterFetch), max: Math.max(...afterFetch), first: afterFetch[0] ?? Number.NaN },
        readerDocument: readerDocument.length === 0 ? null : median(readerDocument),
        stages: Object.fromEntries(
          names.map((name) => [name, median(results.flatMap((r) => (r.measures[name] === undefined ? [] : [r.measures[name]])))]),
        ),
        ok: center <= TARGET_MS,
      };
      const dir = join(OUT, 'results');
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, resultFileName(target.title)), `${JSON.stringify(result, null, 2)}\n`);
    }

    // 本物の URL の論文は、取得の時間が回線しだいで大きく揺れる（Goldsmiths の 6.8 MB が、同じ日に 1.3〜5.2 秒）ので、
    // 目標を超えても失敗させず、表に「超過」と出す（ADR-0020）。ローカルから配る PDF だけを目標と比べて失敗させる。
    if (url === undefined) {
      expect(center, `${target.title} の viewer を開いてから図を描き終えるまでの時間の中央値が ${String(TARGET_MS)} ms を超えた`).toBeLessThanOrEqual(
        TARGET_MS,
      );
    } else if (center > TARGET_MS) {
      testInfo.annotations.push({ type: 'bench', description: `${target.title} は目標の ${String(TARGET_MS)} ms を超えた（失敗にはしない）` });
    }
  });
}
