// 手元の実在の論文の PDF を変換した表示が崩れないこと（docs/dev/e2e.md「実在の論文で表示の崩れを確かめる」、docs/dev/testing.md「実在の論文で確かめる」）。
// PDF は npm run e2e:real の引数で渡し、e2e/real/run.ts が環境変数で渡す。第三者の論文なのでコミットしない。
// 各 PDF を、ローカルの HTTP サーバーの URL と file:// の URL の両方で開く（file:// は「ローカルのファイルの読み込みを許可」を押してから。ADR-0007）。

import { pathToFileURL } from 'node:url';
import { benchTitle, readEnv, type LocalPdf } from '../../bench/speed/options.ts';
import type { Page } from '@playwright/test';
import { expect, test } from '../fixtures.ts';
import { attachFullPage, expectReadableLayout, expectReadableText, waitForConversion } from '../layout-checks.ts';

const { pdfs } = readEnv(process.env);
if (pdfs.length === 0) {
  throw new Error('確かめる PDF がありません。npm run e2e:real -- <PDF のパス ...> で流してください。');
}

/** 論文として読める最低の形。実在の論文なら、段落は 5 つ以上、見出しは 1 つ以上あるはず。 */
const MIN_PARAGRAPHS = 5;
const MIN_HEADINGS = 1;

const VIEWPORTS = [
  { label: '広い画面（1280 × 800）', width: 1280, height: 800 },
  { label: '狭い画面（375 × 812）', width: 375, height: 812 },
] as const;

/** PDF を開く経路。http はローカルの HTTP サーバーから、file は file:// の URL で開く。 */
const SOURCES = ['http', 'file'] as const;
type Source = (typeof SOURCES)[number];

const SOURCE_LABELS: Readonly<Record<Source, string>> = {
  http: 'HTTP で配った',
  file: 'file:// で開いた',
};

/**
 * viewer で PDF を開く。file:// のときは、まだ file:///* を許可していないので出る「ローカルのファイルの読み込みを許可」を押す。
 * テストごとに新しいコンテキストで起動するので、許可はテストの間に残らず、毎回ボタンが出る。
 */
async function openPdf(
  page: Page,
  source: Source,
  pdf: LocalPdf,
  extensionId: string,
  viewerUrl: (name: string) => string,
): Promise<void> {
  if (source === 'http') {
    await page.goto(viewerUrl(pdf.name));
    return;
  }
  const src = pathToFileURL(pdf.path).href;
  await page.goto(`chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(src)}`);
  await page.getByTestId('viewer-error-grant-file').click();
}

test.use({ extraPdfs: Object.fromEntries(pdfs.map((p) => [p.name, p.path])) });

for (const viewport of VIEWPORTS) {
  test.describe(`実在の論文の表示の崩れ（${viewport.label}）`, () => {
    test.use({ viewport: { width: viewport.width, height: viewport.height } });

    for (const pdf of pdfs) {
      for (const source of SOURCES) {
        test(`${SOURCE_LABELS[source]} ${benchTitle(pdf)} を変換すると、題名と段落と見出しが出て、本文が列に収まり、数式と図を描き終える`, async ({
          page,
          viewerUrl,
          extensionId,
        }, testInfo) => {
          // 数十ページの論文の変換と、図を描き終えるまでを待てる長さにする。
          test.setTimeout(180_000);
          await openPdf(page, source, pdf, extensionId, viewerUrl);
          await waitForConversion(page);

          const counts = await expectReadableLayout(page);
          await expectReadableText(page);
          expect.soft(counts.title, '上部の題名が空').not.toBe('');
          expect
            .soft(counts.paragraphs, `本文の段落が ${String(MIN_PARAGRAPHS)} つより少ない`)
            .toBeGreaterThanOrEqual(MIN_PARAGRAPHS);
          expect
            .soft(counts.headings, `見出しが ${String(MIN_HEADINGS)} つより少ない`)
            .toBeGreaterThanOrEqual(MIN_HEADINGS);
          testInfo.annotations.push({
            type: 'layout',
            description: `題名「${counts.title}」、段落 ${String(counts.paragraphs)}、見出し ${String(counts.headings)}`,
          });
          await attachFullPage(page, testInfo, `${pdf.name}-${source}-${String(viewport.width)}.png`);
        });
      }
    }
  });
}
