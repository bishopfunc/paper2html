// 抽出 Worker と同じ関数で fixtures の PDF から作った受け渡しの型を、WASM のコアが検査を通して受け取る
// （設計書 5 章「座標の決まり」、6 章「viewer とコア」）。
// 抽出 Worker が作る Rule、PathBox、ImageRef の値の範囲（幅と高さの上限など）が、コアの検査と食い違っていないことを確かめる。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import { beforeAll, describe, expect, it } from 'vitest';
import { convert } from '../../pkg/pdf2html_wasm.js';
import { extractDocument } from '../../src/extract/extract.ts';
import { parseConvertFailure } from '../../src/shared/convert.ts';
import { loadWasm } from './wasm.ts';

beforeAll(() => {
  loadWasm();
});

const root = join(import.meta.dirname, '..', '..', '..');
const dist = join(root, 'node_modules', 'pdfjs-dist');

describe('extractDocument と convert', () => {
  for (const name of ['basic.pdf', 'extract.pdf']) {
    it(`${name} から作った受け渡しの型を、コアが失敗せずに変換する`, async () => {
      const doc = await pdfjs.getDocument({
        data: new Uint8Array(readFileSync(join(root, 'fixtures', 'pdf', name))),
        fontExtraProperties: true,
        standardFontDataUrl: `${dist}/standard_fonts/`,
        cMapUrl: `${dist}/cmaps/`,
        cMapPacked: true,
        verbosity: 0,
      }).promise;
      const e = await extractDocument(doc);
      let failure: unknown = null;
      try {
        convert(e.pages, e.glyphs, e.rules, e.paths, e.images, e.fonts, e.strings, e.offsets);
      } catch (x) {
        failure = parseConvertFailure(x) ?? x;
      }
      expect(failure).toBeNull();
    });
  }
});
