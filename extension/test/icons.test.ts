// 拡張のアイコンの PNG が、manifest の指すパスにあり、元の SVG から作った結果と食い違わないこと（設計書 9 章「アイコン」、ADR-0003）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { inflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import {
  ICON_SIZES,
  iconManifestPath,
  iconPngPath,
  iconSvgPath,
  renderIcon,
} from '../../scripts/icons.ts';
import { repoRoot } from '../../scripts/tools.ts';

interface DecodedPng {
  width: number;
  height: number;
  pixels: Buffer;
}

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

/** 8 ビットの RGBA で、インターレースのない PNG だけを読む。ほかの形なら投げる。 */
function decodeRgbaPng(file: Buffer): DecodedPng {
  if (!file.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error('PNG の署名がない');
  let width = 0;
  let height = 0;
  const idat: Buffer[] = [];
  let offset = 8;
  while (offset + 8 <= file.length) {
    const length = file.readUInt32BE(offset);
    const type = file.toString('latin1', offset + 4, offset + 8);
    const data = file.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      const [depth, colorType, , , interlace] = [data[8], data[9], data[10], data[11], data[12]];
      if (depth !== 8 || colorType !== 6 || interlace !== 0) {
        throw new Error(`8 ビットの RGBA でない: depth=${String(depth)} colorType=${String(colorType)}`);
      }
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      break;
    }
    offset += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  const pixels = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)];
    for (let x = 0; x < stride; x += 1) {
      const value = raw[y * (stride + 1) + 1 + x] ?? 0;
      const left = x >= 4 ? (pixels[y * stride + x - 4] ?? 0) : 0;
      const up = y > 0 ? (pixels[(y - 1) * stride + x] ?? 0) : 0;
      const upLeft = x >= 4 && y > 0 ? (pixels[(y - 1) * stride + x - 4] ?? 0) : 0;
      let predicted: number;
      switch (filter) {
        case 0:
          predicted = 0;
          break;
        case 1:
          predicted = left;
          break;
        case 2:
          predicted = up;
          break;
        case 3:
          predicted = Math.floor((left + up) / 2);
          break;
        case 4: {
          const p = left + up - upLeft;
          const pa = Math.abs(p - left);
          const pb = Math.abs(p - up);
          const pc = Math.abs(p - upLeft);
          predicted = pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft;
          break;
        }
        default:
          throw new Error(`知らないフィルター: ${String(filter)}`);
      }
      pixels[y * stride + x] = (value + predicted) & 0xff;
    }
  }
  return { width, height, pixels };
}

function readManifest(): unknown {
  return JSON.parse(readFileSync(join(repoRoot, 'extension', 'public', 'manifest.json'), 'utf8'));
}

function iconsField(manifest: unknown, ...keys: readonly string[]): Record<string, unknown> {
  let value: unknown = manifest;
  for (const key of keys) {
    if (typeof value !== 'object' || value === null) throw new Error(`manifest に ${keys.join('.')} がない`);
    value = (value as Record<string, unknown>)[key];
  }
  if (typeof value !== 'object' || value === null) throw new Error(`manifest に ${keys.join('.')} がない`);
  return value as Record<string, unknown>;
}

describe('manifest のアイコン', () => {
  it.each([['icons'], ['action', 'default_icon']])(
    '%s は、16、32、48、128 px のそれぞれに icons/icon<大きさ>.png を指す',
    (...keys: string[]) => {
      expect(iconsField(readManifest(), ...keys)).toEqual({
        '16': 'icons/icon16.png',
        '32': 'icons/icon32.png',
        '48': 'icons/icon48.png',
        '128': 'icons/icon128.png',
      });
    },
  );

  it.each(ICON_SIZES)('manifest が指す %i px の PNG は、その大きさの RGBA の PNG としてある', (size) => {
    const file = readFileSync(join(repoRoot, 'extension', 'public', iconManifestPath(size)));
    const png = decodeRgbaPng(file);
    expect([png.width, png.height]).toEqual([size, size]);
  });
});

describe('アイコンの PNG と元の SVG', () => {
  it.each(ICON_SIZES)(
    '%i px の PNG は、元の SVG を描いた結果と画素ごとに 2 以内で一致する（SVG を直して npm run icons を流していなければ落ちる）',
    (size) => {
      const committed = decodeRgbaPng(readFileSync(iconPngPath(size)));
      const rendered = decodeRgbaPng(renderIcon(size)).pixels;
      expect(committed.pixels.length).toBe(rendered.length);
      // 機種による浮動小数点の丸めの差で、縁の画素の値が 1 ずれうるので、差の最大だけを見る。
      let maxDiff = 0;
      for (let i = 0; i < rendered.length; i += 1) {
        maxDiff = Math.max(maxDiff, Math.abs((committed.pixels[i] ?? 0) - (rendered[i] ?? 0)));
      }
      expect(maxDiff).toBeLessThanOrEqual(2);
    },
  );

  it('128 px の PNG は、外周の 16 px を透明の余白にする（Chrome Web Store のアイコンの決まり）', () => {
    const { pixels } = decodeRgbaPng(readFileSync(iconPngPath(128)));
    const opaqueOutside: string[] = [];
    for (let y = 0; y < 128; y += 1) {
      for (let x = 0; x < 128; x += 1) {
        const inside = x >= 16 && x < 112 && y >= 16 && y < 112;
        if (!inside && pixels[(y * 128 + x) * 4 + 3] !== 0) opaqueOutside.push(`${String(x)},${String(y)}`);
      }
    }
    expect(opaqueOutside).toEqual([]);
  });

  it('元の SVG は、文字、グラデーション、外の画像を使わない（docs/dev/ui.md「使わない見た目」）', () => {
    const svg = readFileSync(iconSvgPath, 'utf8');
    expect(svg).not.toMatch(/<text|<linearGradient|<radialGradient|<image|href=/i);
  });
});
