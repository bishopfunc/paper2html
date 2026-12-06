// 拡張のアイコンの PNG（16、32、48、128 px）を、extension/public/icons/ の icon.svg と icon-small.svg から作り直す（設計書 9 章「アイコン」）。
// どちらかの SVG を直したら流し、SVG と PNG を一緒にコミットする。食い違うと extension/test/icons.test.ts が落ちる。
// 使い方：npm run icons

import { writeFileSync } from 'node:fs';
import { relative } from 'node:path';
import { ICON_SIZES, iconPngPath, renderIcon } from './icons.ts';
import { repoRoot } from './tools.ts';

for (const size of ICON_SIZES) {
  const path = iconPngPath(size);
  writeFileSync(path, renderIcon(size));
  console.log(`書いた: ${relative(repoRoot, path)}`);
}
