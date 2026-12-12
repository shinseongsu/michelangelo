//! Picture differences for `diff_image` and the 기록 panel: two PNGs of the same frame (before and
//! after) and the pixels that changed between them.
//!
//! The comparison follows pixelmatch (mapbox, ISC) up to version 7: colors are compared in YIQ,
//! weighted the way people see brightness, and a pixel counts as changed when that difference is
//! above `threshold` (0.1 by default, of the largest possible). Changed pixels are red; the others
//! are the before picture in faded grey, so the changes stand out where they are. pixelmatch 8 moved
//! to OKLab and also skips anti-aliased edges; this does neither, so soft edges of moved text count.
//! No code was copied; only the formula.

use serde_json::{json, Value};

/// A decoded picture: width, height, and RGBA bytes.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode(bytes: &[u8]) -> Result<Picture, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| format!("PNG를 읽을 수 없습니다: {e}"))?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("PNG가 너무 큽니다")?];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("PNG를 읽을 수 없습니다: {e}"))?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        other => return Err(format!("PNG 색 형식 {other:?}은 읽지 못합니다")),
    };
    Ok(Picture { width: info.width, height: info.height, rgba })
}

pub fn encode(p: &Picture) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, p.width, p.height);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = e.write_header() {
            let _ = w.write_image_data(&p.rgba);
        }
    }
    out
}

/// A pixel over white (alpha blended), as pixelmatch reads it.
fn at(p: &Picture, x: u32, y: u32) -> [f64; 3] {
    if x >= p.width || y >= p.height {
        return [255.0; 3];
    }
    let i = ((y * p.width + x) * 4) as usize;
    let a = f64::from(p.rgba[i + 3]) / 255.0;
    let blend = |c: u8| 255.0 + (f64::from(c) - 255.0) * a;
    [blend(p.rgba[i]), blend(p.rgba[i + 1]), blend(p.rgba[i + 2])]
}

/// pixelmatch's YIQ color difference (squared, weighted).
fn delta(a: [f64; 3], b: [f64; 3]) -> f64 {
    let y = |c: [f64; 3]| c[0] * 0.298_895_31 + c[1] * 0.586_622_47 + c[2] * 0.114_482_23;
    let i = |c: [f64; 3]| c[0] * 0.595_977_99 - c[1] * 0.274_176_10 - c[2] * 0.321_801_89;
    let q = |c: [f64; 3]| c[0] * 0.211_470_17 - c[1] * 0.522_617_11 + c[2] * 0.311_146_94;
    let (dy, di, dq) = (y(a) - y(b), i(a) - i(b), q(a) - q(b));
    0.5053 * dy * dy + 0.299 * di * di + 0.1957 * dq * dq
}

/// What changed: the difference picture (the larger size of the two), changed pixel count, and their box.
pub struct Diff {
    pub picture: Picture,
    pub changed: u64,
    pub total: u64,
    pub bounds: Option<[u32; 4]>,
}

pub fn diff(a: &Picture, b: &Picture, threshold: f64) -> Diff {
    let (w, h) = (a.width.max(b.width), a.height.max(b.height));
    let max = 35215.0 * threshold * threshold;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let (mut changed, mut bounds): (u64, Option<[u32; 4]>) = (0, None);
    for y in 0..h {
        for x in 0..w {
            let (pa, pb) = (at(a, x, y), at(b, x, y));
            let i = ((y * w + x) * 4) as usize;
            if delta(pa, pb) > max {
                changed += 1;
                rgba[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
                bounds = Some(match bounds {
                    None => [x, y, x, y],
                    Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
                });
            } else {
                // Faded grey of the before picture (pixelmatch's alpha 0.1).
                let gray = pa[0] * 0.298_895_31 + pa[1] * 0.586_622_47 + pa[2] * 0.114_482_23;
                let v = (255.0 + (gray - 255.0) * 0.1) as u8;
                rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
    }
    Diff {
        picture: Picture { width: w, height: h, rgba },
        changed,
        total: u64::from(w) * u64::from(h),
        bounds: bounds.map(|[x0, y0, x1, y1]| [x0, y0, x1 - x0 + 1, y1 - y0 + 1]),
    }
}

/// Before, after, and the difference side by side with a gap, on light grey.
pub fn side_by_side(parts: &[&Picture]) -> Picture {
    const GAP: u32 = 16;
    let width = parts.iter().map(|p| p.width).sum::<u32>() + GAP * (parts.len() as u32 + 1);
    let height = parts.iter().map(|p| p.height).max().unwrap_or(0) + GAP * 2;
    let mut rgba: Vec<u8> = [238u8, 238, 240, 255].repeat((width * height) as usize);
    let mut left = GAP;
    for p in parts {
        for y in 0..p.height {
            let from = (y * p.width * 4) as usize;
            let to = (((y + GAP) * width + left) * 4) as usize;
            rgba[to..to + (p.width * 4) as usize].copy_from_slice(&p.rgba[from..from + (p.width * 4) as usize]);
        }
        left += p.width + GAP;
    }
    Picture { width, height, rgba }
}

/// The two PNGs compared: the picture (before | after | difference) and what changed, as JSON.
pub fn compare_png(before: &[u8], after: &[u8], threshold: f64) -> Result<(Vec<u8>, Value), String> {
    let (a, b) = (decode(before)?, decode(after)?);
    let d = diff(&a, &b, threshold);
    let picture = side_by_side(&[&a, &b, &d.picture]);
    let ratio = if d.total == 0 { 0.0 } else { d.changed as f64 / d.total as f64 };
    let summary = json!({
        "changedPixels": d.changed,
        "totalPixels": d.total,
        "changedRatio": (ratio * 10000.0).round() / 10000.0,
        "changedBox": d.bounds.map(|b| json!({ "x": b[0], "y": b[1], "width": b[2], "height": b[3] })),
        "sizeBefore": [a.width, a.height],
        "sizeAfter": [b.width, b.height],
        "threshold": threshold,
        "layout": "전 | 후 | 차이(빨강)",
    });
    Ok((encode(&picture), summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 4]) -> Picture {
        Picture { width: w, height: h, rgba: c.repeat((w * h) as usize) }
    }

    #[test]
    fn counts_changed_pixels_and_round_trips_png() {
        let a = solid(10, 10, [255, 255, 255, 255]);
        let mut b = solid(10, 10, [255, 255, 255, 255]);
        for x in 2..5 {
            let i = ((3 * 10 + x) * 4) as usize;
            b.rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
        }
        let (png, summary) = compare_png(&encode(&a), &encode(&b), 0.1).unwrap();
        assert_eq!(summary["changedPixels"], 3);
        assert_eq!(summary["changedBox"], json!({ "x": 2, "y": 3, "width": 3, "height": 1 }));
        let back = decode(&png).unwrap();
        assert_eq!((back.width, back.height), (10 * 3 + 16 * 4, 10 + 32));
        // A faint change under the threshold is not counted.
        let c = solid(10, 10, [252, 252, 252, 255]);
        assert_eq!(diff(&a, &c, 0.1).changed, 0);
    }
}
