// @vitest-environment jsdom
// fixtures の PDF を WASM のコアで変換した結果から viewer が組み立てる reader の中身が、reader の応答の検査と
// 本文の組み立てを通ることを確かめる（ADR-0008、設計書 14 章「reader」、docs/dev/testing.md「テストの層」）。
// 入力は fixtures/extracted/ の受け渡しの型（scripts/extract-fixtures.ts が抽出 Worker と同じ処理で作ったもの）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { convert } from '../../pkg/pdf2html_wasm.js';
import type { ConvertOutput } from '../../src/shared/convert.ts';
import type { Extracted } from '../../src/shared/layout.ts';
import { parseReaderDocumentResponse } from '../../src/shared/reader-messages.ts';
import { buildReaderDocument } from '../../src/viewer/export-reader.ts';
import type { RenderedRegion } from '../../src/viewer/regions.ts';
import { buildReaderView } from '../../../site/reader/render.ts';
import { loadWasm } from './wasm.ts';

beforeAll(() => {
  loadWasm();
});

const extractedDir = join(import.meta.dirname, '..', '..', '..', 'fixtures', 'extracted');

function loadExtracted(name: string): Extracted {
  const raw = JSON.parse(readFileSync(join(extractedDir, `${name}.json`), 'utf8')) as Record<string, number[]>;
  const ints = (key: string): Int32Array => Int32Array.from(raw[key] ?? []);
  return {
    pages: ints('pages'),
    glyphs: ints('glyphs'),
    rules: ints('rules'),
    paths: ints('paths'),
    images: ints('images'),
    fonts: ints('fonts'),
    strings: Uint8Array.from(raw['strings'] ?? []),
    offsets: ints('offsets'),
  };
}

function run(e: Extracted): ConvertOutput {
  return convert(e.pages, e.glyphs, e.rules, e.paths, e.images, e.fonts, e.strings, e.offsets) as ConvertOutput;
}

/** 描いた図と、画像にする数式（TeX のないもの）の代わりの PNG（先頭の形だけを持つ）。 */
function png(): Blob {
  return new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52])], {
    type: 'image/png',
  });
}

describe('変換の結果 → buildReaderDocument → reader の検査', () => {
  // math-cm は TeX にする数式を、acm-figures は図を確かめる。
  for (const [name, has] of [
    ['math-cm', 'tex'],
    ['acm-figures', 'figure'],
  ] as const) {
    it(`${name} の変換の結果から組み立てた中身が、parseReaderDocumentResponse と buildReaderView を通る`, async () => {
      const output = run(loadExtracted(name));
      const regions: RenderedRegion[] = [
        ...output.figures.map((f) => ({ kind: 'figure' as const, index: f.index, blob: png(), displayWidth: 300 })),
        ...output.math.filter((m) => m.tex === null).map((m) => ({ kind: 'math' as const, index: m.index, blob: png(), displayWidth: 40 })),
      ];
      if (has === 'tex') expect(output.math.some((m) => m.tex !== null)).toBe(true);
      else expect(output.figures.length).toBeGreaterThan(0);
      const result = await buildReaderDocument(output, regions, document);
      if (!result.ok) throw new Error(result.reason);
      // chrome のメッセージは JSON にして渡すので、同じ形にしてから確かめる。
      const response = parseReaderDocumentResponse(JSON.parse(JSON.stringify({ type: 'document', doc: result.doc })));
      if (response?.type !== 'document') throw new Error('応答が検査を通らない');
      const view = buildReaderView(response.doc, document, () => undefined);
      if (view === null) throw new Error('本文が reader の許可リストを通らない');
      const box = document.createElement('div');
      box.append(view.article);
      expect(box.querySelectorAll('img[data-reader-image]').length).toBe(regions.length);
      expect(response.doc.images.length).toBe(regions.length);
      const texCount = output.math.filter((m) => m.tex !== null).length;
      expect(box.querySelectorAll('[data-tex]').length).toBe(texCount);
      // TeX のある数式は reader が KaTeX で描く（math-cm には数式があり、acm-figures にはない）。
      expect(box.querySelectorAll('.katex').length > 0).toBe(texCount > 0);
      expect(box.querySelectorAll('.katex-error').length).toBe(0);
    });
  }
});
