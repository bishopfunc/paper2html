// 拡張のアイコンの PNG が、manifest の指すパスにあり、元の SVG から作った結果と食い違わないこと（設計書 9 章「アイコン」、ADR-0003）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { inflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import {
  ICON_ART,
  ICON_SIZES,
  type IconSize,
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

/**
 * 8 ビットの RGBA で、インターレースのない PNG だけを読む。
 * ほかの形と、途中で切れた PNG は投げる（壊れた PNG を、0 で埋めた画素として通さないため）。
 */
function decodeRgbaPng(file: Buffer): DecodedPng {
  if (file.length < 8 || !file.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error('PNG の署名がない');
  let header: { width: number; height: number } | null = null;
  let ended = false;
  const idat: Buffer[] = [];
  let offset = 8;
  while (offset < file.length) {
    if (offset + 12 > file.length) throw new Error('PNG のチャンクが途中で切れている');
    const length = file.readUInt32BE(offset);
    if (offset + 12 + length > file.length) throw new Error('PNG のチャンクが途中で切れている');
    const type = file.toString('latin1', offset + 4, offset + 8);
    const data = file.subarray(offset + 8, offset + 8 + length);
    offset += 12 + length;
    if (type === 'IHDR') {
      if (length !== 13) throw new Error(`IHDR の長さが 13 でない: ${String(length)}`);
      const width = data.readUInt32BE(0);
      const height = data.readUInt32BE(4);
      const [depth, colorType, compression, filterMethod, interlace] = data.subarray(8, 13);
      if (width === 0 || height === 0) throw new Error('PNG の幅か高さが 0');
      if (depth !== 8 || colorType !== 6 || compression !== 0 || filterMethod !== 0 || interlace !== 0) {
        throw new Error(
          `8 ビットの RGBA でインターレースのない PNG でない: depth=${String(depth)} colorType=${String(colorType)} ` +
            `compression=${String(compression)} filter=${String(filterMethod)} interlace=${String(interlace)}`,
        );
      }
      header = { width, height };
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      ended = true;
      break;
    }
  }
  if (header === null) throw new Error('PNG に IHDR がない');
  if (!ended) throw new Error('PNG に IEND がない');
  const { width, height } = header;
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  if (raw.length !== height * (stride + 1)) {
    throw new Error(`PNG の画素のバイト数が合わない: ${String(raw.length)}`);
  }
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

/** manifest の `icons` か `action.default_icon` の値（大きさからパスへの対応）。 */
function iconsField(manifest: unknown, dottedKey: string): Record<string, unknown> {
  let value: unknown = manifest;
  for (const key of dottedKey.split('.')) {
    if (typeof value !== 'object' || value === null) throw new Error(`manifest に ${dottedKey} がない`);
    value = (value as Record<string, unknown>)[key];
  }
  if (typeof value !== 'object' || value === null) throw new Error(`manifest に ${dottedKey} がない`);
  return value as Record<string, unknown>;
}

describe('decodeRgbaPng（テストの補助）', () => {
  it('途中で切れた PNG は、0 で埋めずに投げる', () => {
    const file = readFileSync(iconPngPath(16));
    expect(() => decodeRgbaPng(file.subarray(0, file.length - 20))).toThrow('PNG のチャンクが途中で切れている');
  });
});

describe('manifest のアイコン', () => {
  it.each(['icons', 'action.default_icon'])(
    '%s は、16、32、48、128 px のそれぞれに icons/icon<大きさ>.png を指す',
    (dottedKey) => {
      expect(iconsField(readManifest(), dottedKey)).toEqual({
        '16': 'icons/icon16.png',
        '32': 'icons/icon32.png',
        '48': 'icons/icon48.png',
        '128': 'icons/icon128.png',
      });
    },
  );

  it.each(['icons', 'action.default_icon'])(
    '%s が指す PNG は、どれも指した大きさの RGBA の PNG としてある',
    (dottedKey) => {
      for (const [size, path] of Object.entries(iconsField(readManifest(), dottedKey))) {
        if (typeof path !== 'string') throw new Error(`manifest の ${dottedKey}.${size} が文字列でない`);
        const png = decodeRgbaPng(readFileSync(join(repoRoot, 'extension', 'public', path)));
        expect([png.width, png.height]).toEqual([Number(size), Number(size)]);
      }
    },
  );
});

describe('アイコンの PNG と元の SVG', () => {
  it.each(ICON_SIZES)(
    '%i px の PNG は、元の SVG を描いた結果と画素ごとに 2 以内で一致する（SVG を直して npm run icons を流していなければ落ちる）',
    (size) => {
      const committed = decodeRgbaPng(readFileSync(iconPngPath(size)));
      const rendered = decodeRgbaPng(renderIcon(size));
      expect([committed.width, committed.height]).toEqual([rendered.width, rendered.height]);
      // 描く機種が変わると、浮動小数点の丸めの差で縁の画素の値が 1 ずれうる。
      // その差を許し、図形を変えたとき（差が数十以上になる）だけを落とすため、許す差を 2 にする。
      let maxDiff = 0;
      for (let i = 0; i < rendered.pixels.length; i += 1) {
        maxDiff = Math.max(maxDiff, Math.abs((committed.pixels[i] ?? 0) - (rendered.pixels[i] ?? 0)));
      }
      expect(maxDiff).toBeLessThanOrEqual(2);
    },
  );

  /** 外周の pad px の中にある、透明でない画素の座標。 */
  function opaqueInPadding(size: IconSize, pad: number): string[] {
    const { pixels } = decodeRgbaPng(readFileSync(iconPngPath(size)));
    const found: string[] = [];
    for (let y = 0; y < size; y += 1) {
      for (let x = 0; x < size; x += 1) {
        const inside = x >= pad && x < size - pad && y >= pad && y < size - pad;
        if (!inside && pixels[(y * size + x) * 4 + 3] !== 0) found.push(`${String(x)},${String(y)}`);
      }
    }
    return found;
  }

  it('128 px の PNG は、外周の 16 px を透明の余白にする（Chrome Web Store のアイコンの決まり）', () => {
    expect(opaqueInPadding(128, 16)).toEqual([]);
  });

  it.each([16, 32, 48] as const)(
    '%i px の PNG は、余白を置かずに四角を端まで描く（ツールバーの枠の中で文字を大きく描くため）',
    (size) => {
      const { pixels } = decodeRgbaPng(readFileSync(iconPngPath(size)));
      const alpha = (x: number, y: number): number => pixels[(y * size + x) * 4 + 3] ?? 0;
      const mid = size / 2;
      expect([alpha(0, mid), alpha(size - 1, mid), alpha(mid, 0), alpha(mid, size - 1)]).toEqual([255, 255, 255, 255]);
    },
  );

  it('どの大きさも、16 の格子の図を整数倍で描く（文字の線をにじませないため）', () => {
    expect(ICON_SIZES.map((size) => ICON_ART[size] % 16)).toEqual([0, 0, 0, 0]);
  });

  it('元の SVG は、フォントの文字、グラデーション、外の画像を使わない（文字は rect で描く）', () => {
    const svg = readFileSync(iconSvgPath, 'utf8');
    expect(svg).not.toMatch(/<text|<linearGradient|<radialGradient|<image|href=/i);
  });
});
