// 受け渡しの並べ方と上限が、TypeScript と Rust で食い違っていないか（ADR-0002「受け入れること」、設計書 6 章「`extracted` の並べ方」）。

import { beforeAll, describe, expect, it } from 'vitest';
import { layoutConstants, limitConstants } from '../../pkg/pdf2html_wasm.js';
import * as layout from '../../src/shared/layout.ts';
import * as limits from '../../src/shared/limits.ts';
import { loadWasm } from './wasm.ts';

beforeAll(() => {
  loadWasm();
});

describe('layoutConstants', () => {
  it('Rust の並べ方の定数が shared/layout.ts と同じ', () => {
    expect(layoutConstants()).toEqual({
      PAGE_FIELDS: layout.PAGE_FIELDS,
      GLYPH_FIELDS: layout.GLYPH_FIELDS,
      RULE_FIELDS: layout.RULE_FIELDS,
      PATH_FIELDS: layout.PATH_FIELDS,
      IMAGE_FIELDS: layout.IMAGE_FIELDS,
      FONT_FIELDS: layout.FONT_FIELDS,
      PAGE: { ...layout.PAGE },
    });
  });
});

describe('limitConstants', () => {
  it('Rust のコアの上限が shared/limits.ts と同じ', () => {
    expect(limitConstants()).toEqual({
      MAX_PAGES: limits.MAX_PAGES,
      MAX_GLYPHS: limits.MAX_GLYPHS,
      MAX_RULES: limits.MAX_RULES,
      MAX_PATHS: limits.MAX_PATHS,
      MAX_IMAGES_PER_PAGE: limits.MAX_IMAGES_PER_PAGE,
      MAX_IMAGES: limits.MAX_IMAGES,
      MAX_FONTS: limits.MAX_FONTS,
      MAX_GLYPH_TEXT_CODEPOINTS: limits.MAX_GLYPH_TEXT_CODEPOINTS,
      MAX_GLYPH_TEXT_BYTES: limits.MAX_GLYPH_TEXT_BYTES,
      MAX_FONT_NAME_BYTES: limits.MAX_FONT_NAME_BYTES,
      MAX_OUTPUT_BYTES: limits.MAX_OUTPUT_BYTES,
      MAX_COORD_ABS: limits.MAX_COORD_ABS,
    });
  });
});
