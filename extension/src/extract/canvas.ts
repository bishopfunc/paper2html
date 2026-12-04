// 抽出 Worker の中で pdf.js に渡す CanvasFactory と FilterFactory（設計書 5 章「pdf.js の設定」、15 章 U11）。
// Worker には DOM がなく、pdf.js の既定の DOMCanvasFactory と DOMFilterFactory は document を使うので、置き換える。
// pdf.js は描画の途中で一時的なキャンバス（パターン、マスク、透明のグループ）を CanvasFactory に作らせる。
// pdfjs-dist 6.5.438 は BaseCanvasFactory と BaseFilterFactory を公開しないので、同じ形のクラスをここに書く。

interface CanvasAndContext {
  canvas: OffscreenCanvas | null;
  context: OffscreenCanvasRenderingContext2D | null;
}

/** キャンバスの幅と高さが、有限の正の数か。 */
function validSize(width: number, height: number): boolean {
  return Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0;
}

/** OffscreenCanvas を作る CanvasFactory（pdf.js の BaseCanvasFactory と同じ形）。 */
export class OffscreenCanvasFactory {
  create(width: number, height: number): CanvasAndContext {
    if (!validSize(width, height)) throw new Error('キャンバスの大きさが不正');
    const canvas = new OffscreenCanvas(width, height);
    return { canvas, context: canvas.getContext('2d', { willReadFrequently: true }) };
  }

  reset(cc: CanvasAndContext, width: number, height: number): void {
    if (cc.canvas === null) throw new Error('キャンバスがない');
    if (!validSize(width, height)) throw new Error('キャンバスの大きさが不正');
    cc.canvas.width = width;
    cc.canvas.height = height;
  }

  destroy(cc: CanvasAndContext): void {
    if (cc.canvas === null) throw new Error('キャンバスがない');
    cc.canvas.width = 0;
    cc.canvas.height = 0;
    cc.canvas = null;
    cc.context = null;
  }

  getNoAlphaContext(canvas: OffscreenCanvas): OffscreenCanvasRenderingContext2D | null {
    return canvas.getContext('2d', { alpha: false, willReadFrequently: true });
  }
}

/**
 * SVG のフィルターを作らない FilterFactory（pdf.js の BaseFilterFactory と同じ形）。
 * 転送関数（/TR）とハイコントラストのフィルターは描かない（pdf.js が Node で使う NodeFilterFactory と同じ扱い）。
 */
export class NoFilterFactory {
  addFilter(): string {
    return 'none';
  }
  addHCMFilter(): string {
    return 'none';
  }
  addAlphaFilter(): string {
    return 'none';
  }
  addLuminosityFilter(): string {
    return 'none';
  }
  addKnockoutFilter(): string {
    return 'none';
  }
  addHighlightHCMFilter(): string {
    return 'none';
  }
  addSelectionHCMFilter(): string {
    return 'none';
  }
  addSelectionFilter(): string {
    return 'none';
  }
  createSelectionStyle(): null {
    return null;
  }
  destroy(): void {}
}
