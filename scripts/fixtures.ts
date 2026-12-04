// fixtures/tex/ の LaTeX のソースから fixtures/pdf/ の PDF を作り直す（docs/dev/testing.md「テスト用のデータ」）。
// 作り直しても同じバイト列になるよう、SOURCE_DATE_EPOCH と FORCE_SOURCE_DATE で日付を固定する
// （/ID はソースの \pdftrailerid で固定する）。
// ソースが \includegraphics で読むラスター画像は、組む前に作業用のディレクトリに作り、TEXINPUTS で見せる（scripts/fixture-images.ts）。
// 使い方：node scripts/fixtures.ts

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { writeFixtureImages } from './fixture-images.ts';
import { repoRoot, which } from './tools.ts';

// 2026-12-04T00:00:00Z。値に意味はなく、毎回同じであればよい。
const SOURCE_DATE_EPOCH = '1764806400';

const pdflatex = which('pdflatex');
if (pdflatex === null) {
  console.error('fixtures: pdflatex が見つかりません。TeX Live を入れてください。');
  process.exit(1);
}
const texDir = join(repoRoot, 'fixtures', 'tex');
const pdfDir = join(repoRoot, 'fixtures', 'pdf');
const sources = readdirSync(texDir).filter((f) => f.endsWith('.tex'));
const assets = mkdtempSync(join(tmpdir(), 'pdf2html-fixture-images-'));
// 末尾の区切りは、TeX の既定の探す場所を残すため。
const TEXINPUTS = `${assets}${delimiter}`;
try {
  writeFixtureImages(assets);
  for (const source of sources) {
    const name = source.slice(0, -'.tex'.length);
    const work = mkdtempSync(join(tmpdir(), 'pdf2html-fixtures-'));
    try {
      // 相互参照を解決するため 2 回組む。
      for (let pass = 0; pass < 2; pass += 1) {
        execFileSync(
          pdflatex,
          ['-interaction=nonstopmode', '-halt-on-error', `-output-directory=${work}`, join(texDir, source)],
          {
            cwd: texDir,
            stdio: pass === 1 ? 'inherit' : 'ignore',
            env: { ...process.env, SOURCE_DATE_EPOCH, FORCE_SOURCE_DATE: '1', TEXINPUTS },
          },
        );
      }
      copyFileSync(join(work, `${name}.pdf`), join(pdfDir, `${name}.pdf`));
      console.log(`fixtures: ${name}.pdf`);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  }
} finally {
  rmSync(assets, { recursive: true, force: true });
}
