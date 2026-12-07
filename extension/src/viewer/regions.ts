// 図と、画像にする表と数式を、画面に近づいたときに抽出 Worker で描いて枠に入れる
// （設計書 7 章「描き方」「描く画素数」「KaTeX での描画とコピー」、9 章「表示の状態」「変換中の状態」、13 章、ADR-0005）。
// 枠は差し込む前に縦横の比を決めておき、描いた画像が入っても本文の位置がずれないようにする。
// 表示の幅はまとめて読み、描いた画像は requestAnimationFrame 1 回分ずつまとめて差し込む（ADR-0011）。
// 画像を 1 枚差し込むたびに大きな本文の layout がやり直され、幅を読むたびにその layout を待つため。

import type { ConvertOutput } from '../shared/convert.ts';
import type { RectUnits, RegionKind } from '../shared/messages.ts';
import { regionFailureMessage } from './errors.ts';
import { unitsToCssPx, renderSize, snapDisplaySize } from './render-size.ts';
import type { RegionRequest } from './worker-client.ts';

/** 描く対象の 1 つ。 */
export interface RegionTarget {
  kind: RegionKind;
  /** 失敗したときの文言と、alt の決め方に使う。 */
  label: 'figure' | 'table' | 'math';
  index: number;
  page: number;
  rect: RectUnits;
  frame: HTMLElement;
  alt: string;
  pixelCap: { width: number; height: number } | null;
}

/** 画像にした数式の alt（設計書 7 章「描き方」）。 */
export const MATH_IMAGE_ALT = '数式';

const RATIO = /^([1-9][0-9]{0,9})\/([1-9][0-9]{0,9})$/;

function isPositive(v: number): boolean {
  return Number.isFinite(v) && v > 0;
}

/** 枠に失敗の文言を出す。 */
function markFailed(frame: HTMLElement, label: RegionTarget['label']): void {
  frame.removeAttribute('aria-busy');
  frame.classList.remove('is-loading');
  frame.classList.add('is-failed');
  // 枠の大きさは描く画像に合わせて決めているので、文言が収まるよう大きさの指定を外す。
  frame.style.width = '';
  frame.style.height = '';
  frame.style.maxWidth = '';
  frame.style.aspectRatio = '';
  frame.style.verticalAlign = '';
  const message = frame.ownerDocument.createElement('span');
  message.className = 'region-failed';
  message.textContent = regionFailureMessage(label);
  frame.replaceChildren(message);
}

/**
 * 差し込む前の fragment から描く対象を集め、図の枠の縦横の比と最大の幅を決める。
 * ConvertOutput の figures に番号のない図の枠は、その場で失敗の文言にする。
 * @param failedMath renderMath が画像にすると決めた数式の番号。
 */
export function collectTargets(root: ParentNode, output: ConvertOutput, failedMath: readonly number[]): RegionTarget[] {
  const targets: RegionTarget[] = [];
  for (const frame of root.querySelectorAll<HTMLElement>('[data-figure]')) {
    const index = Number(frame.dataset['figure']);
    const figure = output.figures[index];
    const ratio = RATIO.exec(frame.dataset['ratio'] ?? '');
    if (figure === undefined || figure.index !== index) {
      markFailed(frame, 'figure');
      continue;
    }
    const label = figure.kind === 'table' ? 'table' : 'figure';
    if (!isPositive(figure.w) || !isPositive(figure.h)) {
      // 範囲の幅か高さが 0 以下なら描けない。0 px の枠に潰さず、その場で失敗の文言にする。
      markFailed(frame, label);
      continue;
    }
    // 表示の幅は、図の範囲の幅と本文の列の幅の小さいほう（設計書 7 章「描く画素数」）。
    // 枠の最大の幅と縦横の比は CSS px の整数の幅と高さにし、列が広ければ枠の大きさに端数が出ないようにする。
    const ratioW = ratio === null ? figure.w : Number(ratio[1]);
    const ratioH = ratio === null ? figure.h : Number(ratio[2]);
    const size = snapDisplaySize(unitsToCssPx(figure.w), ratioW, ratioH);
    if (size === null) {
      markFailed(frame, label);
      continue;
    }
    frame.style.aspectRatio = `${String(size.width)} / ${String(size.height)}`;
    frame.style.maxWidth = `${String(size.width)}px`;
    targets.push({
      kind: 'figure',
      label,
      index,
      page: figure.page,
      rect: { x: figure.x, y: figure.y, w: figure.w, h: figure.h },
      frame,
      alt: figure.alt,
      pixelCap:
        figure.pixelWidth !== null && figure.pixelHeight !== null
          ? { width: figure.pixelWidth, height: figure.pixelHeight }
          : null,
    });
  }
  const failed = new Set(failedMath);
  for (const frame of root.querySelectorAll<HTMLElement>('[data-math]')) {
    const index = Number(frame.dataset['math']);
    const item = output.math[index];
    if (!failed.has(index) || item === undefined) continue;
    targets.push({
      kind: 'math',
      label: 'math',
      index,
      page: item.page,
      rect: { x: item.x, y: item.y, w: item.w, h: item.h },
      frame,
      alt: MATH_IMAGE_ALT,
      pixelCap: null,
    });
  }
  return targets;
}

/** IntersectionObserver のうち、使う部分。 */
export interface RegionObserver {
  observe(target: Element): void;
  unobserve(target: Element): void;
  disconnect(): void;
}

export interface RegionRendererDeps {
  render: (request: RegionRequest) => Promise<Blob>;
  /** 入ったかどうかを知らせる観測者を作る。本物は IntersectionObserver で、1 画面ぶん手前から知らせる。 */
  createObserver: (onEnter: (targets: Element[]) => void) => RegionObserver;
  createObjectURL: (blob: Blob) => string;
  revokeObjectURL: (url: string) => void;
  /**
   * 対象の表示の幅（CSS px）を、渡した順に返す。
   * 幅を読むと layout が走るので、描き始める対象をまとめて渡し、差し込みより前に 1 回で読む（ADR-0011）。
   */
  displayWidths: (targets: readonly RegionTarget[]) => number[];
  devicePixelRatio: () => number;
  /** 次の描画の前に fn を呼ぶ。本物は requestAnimationFrame。描いた画像の差し込みを 1 回分ずつまとめる（ADR-0011）。 */
  requestFrame: (fn: () => void) => void;
  /**
   * 差し込んだ図の画像を、画面の画素の格子に合わせる（設計書 7 章「描く画素数」）。本物は shared/dom/pixel-grid.ts。
   * 差し込みの 1 回分の画像をまとめて渡す。
   */
  alignImages: (images: readonly HTMLImageElement[]) => void;
  /** 描いていない対象がなくなったとき（初めから 0 個のときを含む）に 1 回だけ呼ぶ。 */
  onIdle: () => void;
}

/** 本物の IntersectionObserver で、表示領域の 1 画面ぶん手前に入ったことを知らせる観測者を作る。 */
export function createViewportObserver(onEnter: (targets: Element[]) => void): RegionObserver {
  return new IntersectionObserver(
    (entries) => {
      onEnter(entries.filter((e) => e.isIntersecting).map((e) => e.target));
    },
    // rootMargin の % は表示領域の高さに対する割合なので、上下に 1 画面ぶん広げる。
    { rootMargin: '100% 0px' },
  );
}

/** 対象を描いた結果。blob は描けなかったら null。 */
export interface RenderedRegion {
  kind: RegionKind;
  index: number;
  blob: Blob | null;
  /**
   * 描いたときの表示の幅（CSS px）。描き始めていなければ null。
   * reader は画像の画素数から表示の幅を逆算できない（元の画素数で頭打ちにした図がある）ので、この値を渡す（ADR-0008）。
   */
  displayWidth: number | null;
}

/** 対象を観測し、近づいたものから描く。 */
export class RegionRenderer {
  private readonly deps: RegionRendererDeps;
  private readonly targets: readonly RegionTarget[];
  private readonly byFrame = new Map<Element, RegionTarget>();
  /** 描き始めた対象ごとの結果。Web ページとして開くときに、描いた画像を渡すため（ADR-0008）。 */
  private readonly results = new Map<RegionTarget, Promise<Blob | null>>();
  /** 描き始めた対象ごとの、描く画素数を決めたときの表示の幅（CSS px）。 */
  private readonly displayWidths = new Map<RegionTarget, number>();
  private readonly urls: string[] = [];
  /** 描き終えて、次の requestFrame で差し込む画像。 */
  private readonly pendingShows: { target: RegionTarget; blob: Blob }[] = [];
  private frameRequested = false;
  private observer: RegionObserver | null = null;
  private remaining: number;
  private idle = false;
  private disposed = false;

  constructor(targets: readonly RegionTarget[], deps: RegionRendererDeps) {
    this.deps = deps;
    this.targets = targets;
    for (const t of targets) this.byFrame.set(t.frame, t);
    this.remaining = this.byFrame.size;
  }

  start(): void {
    if (this.remaining === 0) {
      this.finishIfIdle();
      return;
    }
    const observer = this.deps.createObserver((frames) => {
      this.enter(frames);
    });
    this.observer = observer;
    for (const frame of this.byFrame.keys()) observer.observe(frame);
  }

  /**
   * 描いていない対象をすべて失敗の文言にする（作り直した Worker が開き直せず、どの図も描けなくなったとき。設計書 6 章）。
   * 描いている途中の対象は、その要求の失敗で文言になる。
   */
  failAll(): void {
    if (this.disposed) return;
    for (const target of this.byFrame.values()) {
      this.observer?.unobserve(target.frame);
      markFailed(target.frame, target.label);
      this.results.set(target, Promise.resolve(null));
      this.remaining -= 1;
    }
    this.byFrame.clear();
    this.finishIfIdle();
  }

  /**
   * 画面から遠い対象も含め、描いていない対象をすべて描き、描き終えたら対象ごとの結果を返す
   * （「Web ページとして開く」で、図と画像にする数式をすべて描いてから渡すため。ADR-0008）。
   * 描いている途中の対象は、その結果を待つ。dispose のあとは、新しくは描かない。
   * onProgress には、結果の出た対象の数と対象の数を渡す（ボタンの「図を描いています（3/12）」。設計書 9 章）。
   */
  async renderAll(onProgress?: (done: number, total: number) => void): Promise<RenderedRegion[]> {
    this.enter([...this.byFrame.keys()]);
    const total = this.targets.length;
    let done = 0;
    onProgress?.(done, total);
    return Promise.all(
      this.targets.map(async (target) => {
        const blob = (await this.results.get(target)) ?? null;
        done += 1;
        onProgress?.(done, total);
        return { kind: target.kind, index: target.index, blob, displayWidth: this.displayWidths.get(target) ?? null };
      }),
    );
  }

  /**
   * root の中の、描いていない対象の描画を、画面に近づくのを待たずに始める。
   * 参考文献のカードに写す項目の中の画像にする数式を、項目が画面から遠くても描くため（設計書 9 章「表示の状態」の参考文献のカード）。
   */
  renderWithin(root: Element): void {
    this.enter([...this.byFrame.keys()].filter((frame) => root.contains(frame)));
  }

  /** 観測をやめ、作った blob の URL をすべて解放する（pagehide）。差し込みを待っている画像は捨てる。 */
  dispose(): void {
    this.disposed = true;
    this.observer?.disconnect();
    this.observer = null;
    this.pendingShows.length = 0;
    for (const url of this.urls.splice(0)) this.deps.revokeObjectURL(url);
  }

  /** 近づいた枠（renderAll ではすべての枠）の描画を始める。表示の幅は、どの枠も描き始める前にまとめて読む。 */
  private enter(frames: readonly Element[]): void {
    if (this.disposed) return;
    const targets: RegionTarget[] = [];
    for (const frame of frames) {
      const target = this.byFrame.get(frame);
      if (target === undefined) continue;
      this.byFrame.delete(frame);
      this.observer?.unobserve(frame);
      targets.push(target);
    }
    if (targets.length === 0) return;
    const widths = this.deps.displayWidths(targets);
    const dpr = this.deps.devicePixelRatio();
    targets.forEach((target, i) => {
      this.begin(target, widths[i] ?? Number.NaN, dpr);
    });
  }

  private begin(target: RegionTarget, measuredWidth: number, devicePixelRatio: number): void {
    let displayWidth = measuredWidth;
    let displayHeight: number | null = null;
    if (target.kind === 'figure') {
      // 図は枠と同じく整数の幅と高さで描き、ちょうど 2 分の 1 に縮めて見せる（設計書 7 章「描く画素数」）。
      const snapped = snapDisplaySize(measuredWidth, target.rect.w, target.rect.h);
      if (snapped !== null) {
        displayWidth = snapped.width;
        displayHeight = snapped.height;
      }
    }
    const size = renderSize({
      displayWidth,
      displayHeight,
      rectWidth: target.rect.w,
      rectHeight: target.rect.h,
      devicePixelRatio,
      pixelCap: target.pixelCap,
    });
    if (size === null) {
      markFailed(target.frame, target.label);
      this.results.set(target, Promise.resolve(null));
      this.settle();
      return;
    }
    this.displayWidths.set(target, displayWidth);
    target.frame.setAttribute('aria-busy', 'true');
    target.frame.classList.add('is-loading');
    const result = this.deps
      .render({ kind: target.kind, index: target.index, page: target.page, rect: target.rect, ...size })
      .then(
        (blob): Blob | null => {
          if (this.disposed) return null;
          // 結果（renderAll の進み具合）は blob を受け取った時点で出し、差し込みは待たない。
          this.queueShow(target, blob);
          return blob;
        },
        (): null => {
          if (!this.disposed) markFailed(target.frame, target.label);
          return null;
        },
      )
      .finally(() => {
        this.settle();
      });
    this.results.set(target, result);
  }

  /** 描いた画像を、次の requestFrame でまとめて差し込む列に積む。 */
  private queueShow(target: RegionTarget, blob: Blob): void {
    this.pendingShows.push({ target, blob });
    if (this.frameRequested) return;
    this.frameRequested = true;
    this.deps.requestFrame(() => {
      this.frameRequested = false;
      if (this.disposed) return;
      const figures: HTMLImageElement[] = [];
      for (const { target: t, blob: b } of this.pendingShows.splice(0)) {
        const img = this.show(t, b);
        if (t.kind === 'figure') figures.push(img);
      }
      if (figures.length > 0) this.deps.alignImages(figures);
    });
  }

  private show(target: RegionTarget, blob: Blob): HTMLImageElement {
    const url = this.deps.createObjectURL(blob);
    this.urls.push(url);
    const img = target.frame.ownerDocument.createElement('img');
    img.className = 'region-image';
    // alt は PDF から来た生の文字列なので、属性の文字列を組み立てずに DOM のプロパティで入れる（設計書 5 章）。
    img.alt = target.alt;
    img.decoding = 'async';
    img.src = url;
    target.frame.removeAttribute('aria-busy');
    target.frame.classList.remove('is-loading');
    target.frame.replaceChildren(img);
    return img;
  }

  private settle(): void {
    this.remaining -= 1;
    this.finishIfIdle();
  }

  private finishIfIdle(): void {
    if (this.remaining > 0 || this.idle || this.disposed) return;
    this.idle = true;
    this.observer?.disconnect();
    this.observer = null;
    this.deps.onIdle();
  }
}
