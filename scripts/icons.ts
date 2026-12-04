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
export const iconSvgPath = join(iconDir, 'icon.svg');

/** manifest に書く、拡張のルートからの PNG のパス。 */
export function iconManifestPath(size: IconSize): string {
  return `icons/icon${String(size)}.png`;
}

export function iconPngPath(size: IconSize): string {
  return join(iconDir, `icon${String(size)}.png`);
}

/** 元の SVG を size px の正方形に描いた PNG（8 ビットの RGBA）。 */
export function renderIcon(size: IconSize, svg: string = readFileSync(iconSvgPath, 'utf8')): Buffer {
  const image = new Resvg(svg, {
    fitTo: { mode: 'width', value: size },
    // 図に文字はないが、手元のフォントで結果が変わらないように読まない。
    font: { loadSystemFonts: false },
    logLevel: 'off',
  }).render();
  if (image.width !== size || image.height !== size) {
    throw new Error(`アイコンの SVG が正方形でない: ${String(image.width)}x${String(image.height)}`);
  }
  // image.pixels は乗算済みのアルファなので使わず、PNG（乗算していないアルファ）を返す。
  return image.asPng();
}
