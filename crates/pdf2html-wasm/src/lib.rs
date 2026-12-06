//! コアを wasm-bindgen で包み、viewer から `convert` として呼べるようにする（ADR-0002、設計書 6 章「viewer とコア」）。
//!
//! 受け渡しの型の検査と詰め替えは [`decode`]、並べ方の定数は [`layout`] に置く。
//! ここには JavaScript の値との変換だけを書く。
//! 返すオブジェクトの形は `extension/src/shared/convert.ts` の `ConvertOutput` と `ConvertFailure` に合わせる。

pub mod decode;
pub mod layout;

use js_sys::{Array, Object, Reflect};
use pdf2html_core::output::{ConvertOutput, FigureOut, MathOut, TocEntry};
use pdf2html_core::types::{AuthorRow, FigureKind, Rect};
use pdf2html_core::{ConvertError, limits};
use wasm_bindgen::prelude::*;

fn set(obj: &Object, key: &str, value: &JsValue) -> Result<(), JsValue> {
    Reflect::set(obj, &JsValue::from_str(key), value).map(|_| ())
}

fn num(v: impl Into<f64>) -> JsValue {
    JsValue::from_f64(v.into())
}

/// UTF-8 のバイト列を JavaScript の文字列にする。正しくない UTF-8 なら変換を打ち切る（設計書 5 章「変換の出力」）。
fn string(bytes: &[u8]) -> Result<JsValue, JsValue> {
    match core::str::from_utf8(bytes) {
        Ok(s) => Ok(JsValue::from_str(s)),
        Err(_) => Err(failure("invalid-input", Some("output-utf8"), None)),
    }
}

/// 失敗を表すオブジェクト（`{ kind, item?, limit? }`）。PDF から来た文字列を入れない。
fn failure(kind: &str, item: Option<&str>, limit: Option<u64>) -> JsValue {
    let obj = Object::new();
    let _ = set(&obj, "kind", &JsValue::from_str(kind));
    if let Some(item) = item {
        let _ = set(&obj, "item", &JsValue::from_str(item));
    }
    if let Some(limit) = limit {
        // 上限の値は 2^53 より小さいので、f64 で正確に表せる。
        let _ = set(&obj, "limit", &num(limit as f64));
    }
    obj.into()
}

fn convert_error(e: ConvertError) -> JsValue {
    match e {
        ConvertError::LimitExceeded { item, limit } => {
            failure("limit", Some(item.name()), Some(limit))
        }
        ConvertError::InvalidInput(reason) => failure("invalid-input", Some(reason.name()), None),
        ConvertError::NoText => failure("no-text", None, None),
    }
}

fn set_rect(obj: &Object, r: &Rect) -> Result<(), JsValue> {
    set(obj, "x", &num(r.x))?;
    set(obj, "y", &num(r.y))?;
    set(obj, "w", &num(r.w))?;
    set(obj, "h", &num(r.h))
}

fn math_js(index: usize, m: &MathOut) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    set(&obj, "index", &num(index as f64))?;
    let tex = match &m.tex {
        Some(t) => string(t)?,
        None => JsValue::NULL,
    };
    set(&obj, "tex", &tex)?;
    set(&obj, "display", &JsValue::from_bool(m.display))?;
    set(&obj, "page", &num(m.page))?;
    set_rect(&obj, &m.rect)?;
    set(&obj, "width", &num(m.width))?;
    set(&obj, "height", &num(m.height))?;
    set(&obj, "depth", &num(m.depth))?;
    Ok(obj.into())
}

fn figure_js(index: usize, f: &FigureOut) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    set(&obj, "index", &num(index as f64))?;
    let kind = match f.kind {
        FigureKind::Figure => "figure",
        FigureKind::TableImage => "table",
    };
    set(&obj, "kind", &JsValue::from_str(kind))?;
    set(&obj, "page", &num(f.page))?;
    set_rect(&obj, &f.rect)?;
    match f.pixel_cap {
        Some((w, h)) => {
            set(&obj, "pixelWidth", &num(w))?;
            set(&obj, "pixelHeight", &num(h))?;
        }
        None => {
            set(&obj, "pixelWidth", &JsValue::NULL)?;
            set(&obj, "pixelHeight", &JsValue::NULL)?;
        }
    }
    set(&obj, "alt", &string(&f.alt)?)?;
    Ok(obj.into())
}

fn toc_js(t: &TocEntry) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    set(&obj, "id", &string(&t.id)?)?;
    set(&obj, "level", &num(t.level))?;
    set(&obj, "number", &string(&t.number)?)?;
    set(&obj, "text", &string(&t.text)?)?;
    Ok(obj.into())
}

/// 著者の欄の格子を `{ cells: [{ lines: [{ bold, italic, mono, parts: [{ text, mark }] }] }] }` の配列にする
/// （extension/src/shared/convert.ts の `AuthorRowOutput`）。
fn author_rows_js(rows: &[AuthorRow]) -> Result<JsValue, JsValue> {
    let out = Array::new();
    for row in rows {
        let cells = Array::new();
        for cell in &row.cells {
            let lines = Array::new();
            for line in &cell.lines {
                let parts = Array::new();
                for part in &line.parts {
                    let p = Object::new();
                    set(&p, "text", &string(&part.text)?)?;
                    set(&p, "mark", &JsValue::from_bool(part.mark))?;
                    parts.push(&p);
                }
                let l = Object::new();
                set(&l, "bold", &JsValue::from_bool(line.bold))?;
                set(&l, "italic", &JsValue::from_bool(line.italic))?;
                set(&l, "mono", &JsValue::from_bool(line.mono))?;
                set(&l, "parts", &parts)?;
                lines.push(&l);
            }
            let c = Object::new();
            set(&c, "lines", &lines)?;
            cells.push(&c);
        }
        let r = Object::new();
        set(&r, "cells", &cells)?;
        out.push(&r);
    }
    Ok(out.into())
}

fn output_js(out: &ConvertOutput) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    set(&obj, "html", &string(&out.html)?)?;
    set(&obj, "title", &string(&out.title)?)?;
    set(&obj, "authors", &string(&out.authors)?)?;
    set(&obj, "authorRows", &author_rows_js(&out.author_rows)?)?;
    let math = Array::new();
    for (i, m) in out.math.iter().enumerate() {
        math.push(&math_js(i, m)?);
    }
    set(&obj, "math", &math)?;
    let figures = Array::new();
    for (i, f) in out.figures.iter().enumerate() {
        figures.push(&figure_js(i, f)?);
    }
    set(&obj, "figures", &figures)?;
    let toc = Array::new();
    for t in &out.toc {
        toc.push(&toc_js(t)?);
    }
    set(&obj, "toc", &toc)?;
    let fs = &out.font_sizes;
    let font_sizes = Object::new();
    set(&font_sizes, "body", &num(fs.body))?;
    let optional = |v: Option<i32>| v.map_or(JsValue::NULL, num);
    set(&font_sizes, "caption", &optional(fs.caption))?;
    set(&font_sizes, "table", &optional(fs.table))?;
    set(&obj, "fontSizes", &font_sizes)?;
    let s = &out.stats;
    let stats = Object::new();
    // 数は字形の上限（300 万）以下なので、f64 で正確に表せる。
    set(&stats, "glyphs", &num(s.glyphs as f64))?;
    set(&stats, "excluded", &num(s.excluded as f64))?;
    set(&stats, "paragraphs", &num(s.paragraphs as f64))?;
    set(&stats, "headings", &num(s.headings as f64))?;
    set(&stats, "displayMath", &num(s.display_math as f64))?;
    set(&stats, "inlineMath", &num(s.inline_math as f64))?;
    set(&stats, "figures", &num(s.figures as f64))?;
    set(&stats, "tables", &num(s.tables as f64))?;
    set(&stats, "references", &num(s.references as f64))?;
    set(&stats, "mathFailed", &num(s.math_failed as f64))?;
    set(&obj, "stats", &stats)?;
    Ok(obj.into())
}

/// `extracted` の中身から HTML と数式の TeX を作る（設計書 6 章「viewer とコア」）。
///
/// 失敗したら `{ kind: "invalid-input" | "limit" | "no-text", item?, limit? }` を投げる。
/// panic は WebAssembly の trap（`RuntimeError`）になり、viewer が 13 章「WASM の読み込みか実行の失敗」として扱う。
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn convert(
    pages: &[i32],
    glyphs: &[i32],
    rules: &[i32],
    paths: &[i32],
    images: &[i32],
    fonts: &[i32],
    strings: &[u8],
    offsets: &[i32],
) -> Result<JsValue, JsValue> {
    let raw = decode::Raw {
        pages,
        glyphs,
        rules,
        paths,
        images,
        fonts,
        strings,
        offsets,
    };
    let input = match decode::decode(raw) {
        Ok(input) => input,
        Err(decode::DecodeError::Invalid(reason)) => {
            return Err(failure("invalid-input", Some(reason), None));
        }
        Err(decode::DecodeError::Limit(item, limit)) => {
            return Err(failure("limit", Some(item.name()), Some(limit)));
        }
    };
    let out = pdf2html_core::convert(&input).map_err(convert_error)?;
    output_js(&out)
}

/// 並べ方の定数（結合テストが `extension/src/shared/layout.ts` と比べる）。
#[wasm_bindgen(js_name = layoutConstants)]
pub fn layout_constants() -> Result<JsValue, JsValue> {
    let obj = Object::new();
    set(&obj, "PAGE_FIELDS", &num(layout::PAGE_FIELDS as f64))?;
    set(&obj, "GLYPH_FIELDS", &num(layout::GLYPH_FIELDS as f64))?;
    set(&obj, "RULE_FIELDS", &num(layout::RULE_FIELDS as f64))?;
    set(&obj, "PATH_FIELDS", &num(layout::PATH_FIELDS as f64))?;
    set(&obj, "IMAGE_FIELDS", &num(layout::IMAGE_FIELDS as f64))?;
    set(&obj, "FONT_FIELDS", &num(layout::FONT_FIELDS as f64))?;
    let page = Object::new();
    for (name, value) in [
        ("INDEX", layout::page::INDEX),
        ("WIDTH", layout::page::WIDTH),
        ("HEIGHT", layout::page::HEIGHT),
        ("SKIPPED", layout::page::SKIPPED),
        ("GLYPH_START", layout::page::GLYPH_START),
        ("GLYPH_COUNT", layout::page::GLYPH_COUNT),
        ("RULE_START", layout::page::RULE_START),
        ("RULE_COUNT", layout::page::RULE_COUNT),
        ("PATH_START", layout::page::PATH_START),
        ("PATH_COUNT", layout::page::PATH_COUNT),
        ("IMAGE_START", layout::page::IMAGE_START),
        ("IMAGE_COUNT", layout::page::IMAGE_COUNT),
    ] {
        set(&page, name, &num(value as f64))?;
    }
    set(&obj, "PAGE", &page)?;
    Ok(obj.into())
}

/// コアの上限（結合テストが `extension/src/shared/limits.ts` と比べる）。
#[wasm_bindgen(js_name = limitConstants)]
pub fn limit_constants() -> Result<JsValue, JsValue> {
    let obj = Object::new();
    for (name, value) in [
        ("MAX_PAGES", limits::MAX_PAGES),
        ("MAX_GLYPHS", limits::MAX_GLYPHS),
        ("MAX_RULES", limits::MAX_RULES),
        ("MAX_PATHS", limits::MAX_PATHS),
        ("MAX_IMAGES_PER_PAGE", limits::MAX_IMAGES_PER_PAGE),
        ("MAX_IMAGES", limits::MAX_IMAGES),
        ("MAX_FONTS", limits::MAX_FONTS),
        (
            "MAX_GLYPH_TEXT_CODEPOINTS",
            limits::MAX_GLYPH_TEXT_CODEPOINTS,
        ),
        ("MAX_GLYPH_TEXT_BYTES", limits::MAX_GLYPH_TEXT_BYTES),
        ("MAX_FONT_NAME_BYTES", limits::MAX_FONT_NAME_BYTES),
        ("MAX_OUTPUT_BYTES", limits::MAX_OUTPUT_BYTES),
    ] {
        set(&obj, name, &num(value as f64))?;
    }
    set(&obj, "MAX_COORD_ABS", &num(limits::MAX_COORD_ABS))?;
    Ok(obj.into())
}
