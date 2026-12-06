// 拡張のアイコンの SVG を、manifest が指す大きさの PNG に描く（設計書 9 章「アイコン」）。
// scripts/make-icons.ts と、PNG が SVG と食い違っていないかを確かめる単体テストが共有する。
// 描くのは @resvg/resvg-js（package.json で版を固定）。システムのフォントを読まないので、どの機種でも同じ入力から描く。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Resvg } from '@resvg/resvg-js';
import { repoRoot } from './tools.ts';

/** manifest の `icons` と `action.default_icon` に書く大きさ（px）。 */
export const ICON_SIZES = [16, 32, 48, 128] as const;
export type IconSize = (typeof ICON_SIZES)[number];

export const iconDir = join(repoRoot, 'extension', 'public', 'icons');
/** 32 px 以上の元の SVG（32 の格子に「PAPER」「2HTML」の 2 行）。 */
export const iconSvgPath = join(iconDir, 'icon.svg');
/** 16 px の元の SVG（16 の格子に「P2H」）。10 字は 16 px に収まらないため、別に描く。 */
export const iconSmallSvgPath = join(iconDir, 'icon-small.svg');

export interface IconSources {
  /** icon.svg の中身。 */
  large: string;
  /** icon-small.svg の中身。 */
  small: string;
}

/**
 * 大きさごとに、どの SVG を、何 px の正方形に描くか。残りは外周の透明の余白にする。
 * 図は、元の SVG の格子の整数倍で描く（文字の線を画素の格子に乗せ、にじませないため）。
 * 48 px は 32 の格子を 1.5 倍にするとにじむので、32 px で描いて外周に 8 px の余白を置く。
 * 128 px は Chrome Web Store の決まりで外周 16 px を透明にし、32 の格子を 3 倍の 96 px で描く。
 */
export const ICON_LAYOUT: Record<IconSize, { source: keyof IconSources; art: number }> = {
  16: { source: 'small', art: 16 },
  32: { source: 'large', art: 32 },
  48: { source: 'large', art: 32 },
  128: { source: 'large', art: 96 },
};

export function iconPngPath(size: IconSize): string {
  return join(iconDir, `icon${String(size)}.png`);
}

export function readIconSources(): IconSources {
  return { large: readFileSync(iconSvgPath, 'utf8'), small: readFileSync(iconSmallSvgPath, 'utf8') };
}

/** 元の SVG を size px の正方形に描いた PNG（8 ビットの RGBA）。 */
export function renderIcon(size: IconSize, sources: IconSources = readIconSources()): Buffer {
  const { source, art } = ICON_LAYOUT[size];
  const svg = sources[source];
  const pad = (size - art) / 2;
  // 余白を置くときは、元の SVG を画像として中央に置いた SVG を描く。
  // 元の SVG の viewBox を広げる方法では、128 px の余白（32 の格子で 16/3）を割り切れる値で書けないため。
  const page =
    pad === 0
      ? svg
      : `<svg xmlns="http://www.w3.org/2000/svg" width="${String(size)}" height="${String(size)}" viewBox="0 0 ${String(size)} ${String(size)}">` +
        `<image x="${String(pad)}" y="${String(pad)}" width="${String(art)}" height="${String(art)}" ` +
        `href="data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}"/></svg>`;
  const image = new Resvg(page, {
    fitTo: { mode: 'width', value: size },
    // 文字は rect で描いていて、フォントを使わない。手元のフォントで結果が変わらないように読まない。
    font: { loadSystemFonts: false },
    logLevel: 'off',
  }).render();
  if (image.width !== size || image.height !== size) {
    throw new Error(`アイコンの SVG が正方形でない: ${String(image.width)}x${String(image.height)}`);
  }
  // image.pixels は乗算済みのアルファなので使わず、PNG（乗算していないアルファ）を返す。
  return image.asPng();
}
