// 図の画像の左上を、画面の画素の格子に合わせる（設計書 7 章「描く画素数」）。
// viewer と GitHub Pages の reader が同じ動きにするため、shared/dom に置く（ADR-0008）。
// 枠の位置に端数があると、Chromium は 2 倍で描いた画像をちょうど 2 分の 1 に縮められず、細い線と小さな文字がぼやけるため。

/**
 * 位置（CSS px）を画素の格子に合わせるために、左か上へずらす量（CSS px、0 以下）。
 * devicePixelRatio が 0 以下か有限でなければ 1 とみなす。端数が 1/1000 画素より小さければずらさない。
 */
export function gridOffset(position: number, devicePixelRatio: number): number {
  if (!Number.isFinite(position)) return 0;
  const dpr = Number.isFinite(devicePixelRatio) && devicePixelRatio > 0 ? devicePixelRatio : 1;
  const device = position * dpr;
  const fraction = device - Math.floor(device);
  if (fraction < 1e-3 || fraction > 1 - 1e-3) return 0;
  return -fraction / dpr;
}

/** 格子に合わせる画像の集まり。 */
export interface PixelGrid {
  /** 画像を加え、すぐに格子に合わせる。 */
  add(images: readonly HTMLElement[]): void;
  /** 加えた画像を、すべて格子に合わせ直す。 */
  realign(): void;
  /** 見張りをやめる。 */
  dispose(): void;
}

/**
 * root の大きさが変わるたびに（字の大きさ、本文の高さ）と、画面の大きさが変わるたびに（画面の幅、拡大の変更）、
 * 加えた画像を格子に合わせ直す。
 * 広い画面では本文の列の幅が上限で止まり、列は画面の中央に置かれるので、画面の幅が奇数の px だけ変わると、
 * root の大きさは変わらずに位置だけが 0.5 px 動く。root の ResizeObserver だけでは気付けないため、画面の resize も見る。
 * 画像は `position: relative` で置き（viewer.css）、`left` と `top` で 1 画素より小さくずらす。
 * transform でずらすと、画像が別の層で描かれて、かえってぼやけた（Chromium、2026-12-07）。
 */
export function createPixelGrid(root: HTMLElement): PixelGrid {
  const win = root.ownerDocument.defaultView;
  const images = new Set<HTMLElement>();
  /** 画像ごとの、いま入れているずらしの量。読んだ位置から引いて、ずらす前の位置を求める。 */
  const shifts = new WeakMap<HTMLElement, { x: number; y: number }>();
  let frameRequested = false;

  const align = (list: readonly HTMLElement[]): void => {
    if (win === null) return;
    const dpr = win.devicePixelRatio;
    // 位置をすべて読んでから書く。読むたびに layout を待たないため（ADR-0011）。
    const next = list.map((img) => {
      const r = img.getBoundingClientRect();
      const prev = shifts.get(img) ?? { x: 0, y: 0 };
      // 文書の原点からの位置で決める。スクロールの量は整数の画素なので、スクロールしても格子からずれない。
      const x = r.left + win.scrollX - prev.x;
      const y = r.top + win.scrollY - prev.y;
      return { img, x: gridOffset(x, dpr), y: gridOffset(y, dpr) };
    });
    for (const { img, x, y } of next) {
      shifts.set(img, { x, y });
      img.style.left = x === 0 ? '' : `${String(x)}px`;
      img.style.top = y === 0 ? '' : `${String(y)}px`;
    }
  };

  const realign = (): void => {
    for (const img of images) if (!img.isConnected) images.delete(img);
    align([...images]);
  };

  // 大きさの変わった直後の layout の中で書かず、次の描画の前にまとめて合わせ直す。
  const schedule = (): void => {
    if (frameRequested || win === null) return;
    frameRequested = true;
    win.requestAnimationFrame(() => {
      frameRequested = false;
      realign();
    });
  };

  const ResizeObserverCtor = win?.ResizeObserver;
  const observer = ResizeObserverCtor === undefined ? null : new ResizeObserverCtor(schedule);
  observer?.observe(root);
  win?.addEventListener('resize', schedule);

  return {
    add(list) {
      for (const img of list) images.add(img);
      align(list);
    },
    realign,
    dispose() {
      observer?.disconnect();
      win?.removeEventListener('resize', schedule);
      images.clear();
    },
  };
}
