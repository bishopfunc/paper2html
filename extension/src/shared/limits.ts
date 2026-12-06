// 上限（設計書 6 章「上限」。値はすべて提案で、U10 で見直す）。
// コアが確かめ直す値は crates/pdf2html-core/src/limits.rs と同じにし、食い違いは
// extension/test/integration/layout.test.ts が見つける。

/** ページ数。 */
export const MAX_PAGES = 500;
/** 字形の数（全ページ）。 */
export const MAX_GLYPHS = 3_000_000;
/** Rule の数（全ページ）。 */
export const MAX_RULES = 1_000_000;
/** PathBox の数（まとめた後、全ページ）。 */
export const MAX_PATHS = 1_000_000;
/** 1 ページの画像の数。 */
export const MAX_IMAGES_PER_PAGE = 500;
/** 画像の数（全ページ）。 */
export const MAX_IMAGES = 5000;
/** Font の数。 */
export const MAX_FONTS = 1000;
/** Glyph の text のコードポイントの数。超えたら抽出 Worker が先頭の 8 個に切り詰める。 */
export const MAX_GLYPH_TEXT_CODEPOINTS = 8;
/** Glyph の text のバイト数（UTF-8）。 */
export const MAX_GLYPH_TEXT_BYTES = 32;
/** フォント名のバイト数（UTF-8）。超えたら文字の境で切り詰める。 */
export const MAX_FONT_NAME_BYTES = 128;
/** ConvertOutput の文字列の合計のバイト数（UTF-8）。 */
export const MAX_OUTPUT_BYTES = 64 * 1024 * 1024;
/** 座標の絶対値の上限（1/64 pt。±2^24。設計書 5 章「座標の決まり」）。 */
export const MAX_COORD_ABS = 2 ** 24;

// --- 抽出 Worker だけが確かめる上限 ---

/** getOperatorList の命令の数（1 ページ）。 */
export const MAX_OPERATORS_PER_PAGE = 1_000_000;
/** PathBox の数（まとめる前、1 ページ）。 */
export const MAX_RAW_PATHS_PER_PAGE = 1_000_000;
/** CTM を追う save と Form XObject の入れ子の深さ。 */
export const MAX_SAVE_DEPTH = 256;
/** 元の画像の画素数（1 枚）。pdf.js の maxImageSize に渡す。 */
export const MAX_IMAGE_PIXELS = 40_000_000;

// --- viewer だけが確かめる上限 ---

/** PDF のバイト数（100 MB。1 MB は 1024 × 1024 バイトとする）。 */
export const MAX_PDF_BYTES = 100 * 1024 * 1024;
/** src の長さ（文字数）。 */
export const MAX_SRC_LENGTH = 8192;
/** 図を描く画素数（幅、高さとも）。 */
export const MAX_RENDER_PX = 4096;
/** regionsRendered の Blob 1 つのバイト数。 */
export const MAX_RENDERED_BLOB_BYTES = 32 * 1024 * 1024;
/** PDF の取得時間（ミリ秒）。 */
export const FETCH_TIMEOUT_MS = 60_000;
/** extract の時間（ミリ秒）。 */
export const EXTRACT_TIMEOUT_MS = 30_000;
/** renderRegions の時間（1 回、ミリ秒）。 */
export const RENDER_TIMEOUT_MS = 10_000;
/** 1 回の renderRegions で頼む範囲の数の上限（ADR-0024）。同じページの範囲をまとめて頼む。 */
export const MAX_REGIONS_PER_RENDER = 256;
/**
 * 全体で同時に描く renderRegions の数（ADR-0011、ADR-0024。4096² の canvas は 1 枚で約 64 MB）。
 * Worker 0、描画の補助、ページごとの抽出に使った抽出だけの Worker の数の上限（MAX_EXTRACT_WORKERS）と同じにする。
 */
export const MAX_CONCURRENT_RENDERS = 3;
/** 描画の補助の Worker を起動する PDF のバイト数の上限（50 MB、初期値。ADR-0011）。PDF をもう 1 つ持つため。 */
export const MAX_PDF_BYTES_FOR_HELPER = 50 * 1024 * 1024;
/** ページごとの抽出に使う抽出 Worker の数の上限（Worker 0 を含む。初期値。ADR-0011）。 */
export const MAX_EXTRACT_WORKERS = 3;
/**
 * ページごとの抽出のしきい値（初期値。ADR-0011）。これ以下のページの文書は Worker 0 だけで抽出し、これより多ければ分ける。
 * Worker 0 の最初のかたまりも、このページの数にする（設計書 6 章「ページごとの抽出の並列」）。
 */
export const PARALLEL_EXTRACT_THRESHOLD_PAGES = 12;
/** ページごとの抽出で、Worker 1 つあたりに割り当てるページの数の下限（初期値）。Worker の数を ceil(ページ数 / これ) 以下にする。 */
export const MIN_PAGES_PER_WORKER = 8;
/** ページごとの抽出で、1 回の extractPages で頼むページの数（初期値）。 */
export const EXTRACT_CHUNK_PAGES = 4;
/** ページごとの抽出で、PDF の写しと Worker の分として見込むメモリーの合計の上限（512 MB、初期値）。 */
export const PARALLEL_EXTRACT_MEMORY_BYTES = 512 * 1024 * 1024;
/** ページごとの抽出で、Worker 1 つが PDF の写しのほかに使うと見込むメモリー（64 MB、初期値）。 */
export const EXTRACT_WORKER_OVERHEAD_BYTES = 64 * 1024 * 1024;
/** Worker の中で renderTask.cancel() を呼ぶまでの時間（ミリ秒、提案）。 */
export const WORKER_RENDER_TIMEOUT_MS = 8_000;
/** `%PDF-` を探す先頭のバイト数。 */
export const PDF_HEADER_SEARCH_BYTES = 1024;
