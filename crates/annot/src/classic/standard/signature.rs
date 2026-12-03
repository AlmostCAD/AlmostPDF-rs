//! A signature made here as the classic's own: the classic keeps a signature as a picture (`image`), drawn from a
//! PNG or JPEG it keeps with the annotation (`/JDPDF_Asset`: the picture's bytes, `/JDMime`, `/JDW`, `/JDH`). A
//! signature drawn or typed here is painted into a PNG for it; one placed from a picture gives its own picture.

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString, Stream};
use serde_json::{Value, json};

use super::{KEY, get, nums_at, rebuilt, type_of};
use crate::create::normalize;
use crate::types::Meta;

/// The most pixels along a side of a painted signature.
const MAX_SIDE: f64 = 1200.0;
/// Pixels per point of a painted signature, at most.
const PER_POINT: f64 = 4.0;

/// The PNG of `w` x `h` RGBA pixels.
fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in bytes {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend(crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    // (the zlib stream PNG keeps its pixels in is what a Flate stream holds)
    let zlib = Stream::flate(Dict::new(), &raw).raw.to_vec();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A picture's size in pixels for a box `w` x `h` points, and the pixels per point.
fn canvas(w: f64, h: f64) -> Option<(usize, usize, f64)> {
    if !(w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0) {
        return None;
    }
    let s = PER_POINT.min(MAX_SIDE / w.max(h));
    Some(((w * s).ceil() as usize, (h * s).ceil() as usize, s))
}

/// Coverage (0 to 1) as RGBA in `color`.
fn rgba(cover: &[f32], color: [f64; 3]) -> Vec<u8> {
    let c = color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    cover.iter().flat_map(|a| [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8]).collect()
}

/// Strokes `width` points wide (page space) painted into the box `r`.
fn paint_strokes(strokes: &[Vec<f64>], width: f64, r: [f64; 4]) -> Option<(usize, usize, Vec<f32>)> {
    let (w, h, s) = canvas(r[2] - r[0], r[3] - r[1])?;
    let mut cover = vec![0.0f32; w * h];
    let half = (width.max(0.25) * s / 2.0).max(0.5);
    let px = |x: f64, y: f64| [(x - r[0]) * s, (r[3] - y) * s];
    for stroke in strokes {
        let pts: Vec<[f64; 2]> = stroke.chunks(2).filter(|c| c.len() == 2).map(|c| px(c[0], c[1])).collect();
        let segs: Vec<([f64; 2], [f64; 2])> = if pts.len() == 1 { vec![(pts[0], pts[0])] } else { pts.windows(2).map(|p| (p[0], p[1])).collect() };
        for (a, b) in segs {
            let (x0, x1) = ((a[0].min(b[0]) - half - 1.0).floor().max(0.0) as usize, ((a[0].max(b[0]) + half + 1.0).ceil() as usize).min(w));
            let (y0, y1) = ((a[1].min(b[1]) - half - 1.0).floor().max(0.0) as usize, ((a[1].max(b[1]) + half + 1.0).ceil() as usize).min(h));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            for y in y0..y1 {
                for x in x0..x1 {
                    let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let t = if len2 > 0.0 { (((cx - a[0]) * dx + (cy - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    let dist = (cx - a[0] - t * dx).hypot(cy - a[1] - t * dy);
                    let c = (half + 0.5 - dist).clamp(0.0, 1.0) as f32;
                    let cell = &mut cover[y * w + x];
                    *cell = cell.max(c);
                }
            }
        }
    }
    Some((w, h, cover))
}

/// Outlines (each a list of points 0 to 1 across the box, y up) filled by the non-zero rule into the box `r`.
fn paint_outlines(contours: &[Vec<f64>], r: [f64; 4]) -> Option<(usize, usize, Vec<f32>)> {
    let (w, h, _) = canvas(r[2] - r[0], r[3] - r[1])?;
    let mut cover = vec![0.0f32; w * h];
    let edges: Vec<([f64; 2], [f64; 2])> = contours
        .iter()
        .flat_map(|c| {
            let pts: Vec<[f64; 2]> = c.chunks(2).filter(|p| p.len() == 2).map(|p| [p[0] * w as f64, (1.0 - p[1]) * h as f64]).collect();
            let n = pts.len();
            (0..n).map(move |i| (pts[i], pts[(i + 1) % n])).collect::<Vec<_>>()
        })
        .filter(|(a, b)| a[1] != b[1])
        .collect();
    const SUB: usize = 4;
    for y in 0..h {
        for k in 0..SUB {
            let sy = y as f64 + (k as f64 + 0.5) / SUB as f64;
            let mut xs: Vec<(f64, i32)> = edges
                .iter()
                .filter(|(a, b)| (a[1] <= sy) != (b[1] <= sy))
                .map(|(a, b)| (a[0] + (sy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 }))
                .collect();
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for pair in xs.windows(2) {
                wind += pair[0].1;
                if wind == 0 {
                    continue;
                }
                let (xa, xb) = (pair[0].0.clamp(0.0, w as f64), pair[1].0.clamp(0.0, w as f64));
                let mut x = xa;
                while x < xb {
                    let cell = x.floor() as usize;
                    let end = ((cell + 1) as f64).min(xb);
                    if cell < w {
                        cover[y * w + cell] += ((end - x) / SUB as f64) as f32;
                    }
                    x = end;
                }
            }
        }
    }
    Some((w, h, cover))
}

/// A picture placed here as a signature: JPEG as it is, other 8-bit grey or RGB pictures (and their soft mask) as
/// a PNG. `(mime, bytes, width, height)`.
fn picture_of(doc: &Document, r: ObjRef) -> Option<(&'static str, Vec<u8>, u32, u32)> {
    let obj = doc.get(r);
    let Object::Stream(s) = &*obj else { return None };
    let int = |d: &Dict, k: &[u8]| d.get(k).map(|o| doc.resolve(o)).and_then(|o| o.as_int());
    let (w, h) = (u32::try_from(int(&s.dict, b"Width")?).ok()?, u32::try_from(int(&s.dict, b"Height")?).ok()?);
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_000_000 {
        return None;
    }
    if s.dict.get(b"Filter").map(|f| doc.resolve(f)).and_then(|f| f.as_name().map(<[u8]>::to_vec)).as_deref() == Some(b"DCTDecode") {
        return Some(("image/jpeg", s.raw.to_vec(), w, h));
    }
    if int(&s.dict, b"BitsPerComponent") != Some(8) {
        return None;
    }
    let cs = s.dict.get(b"ColorSpace").map(|c| doc.resolve(c));
    let channels = match cs.as_deref().and_then(Object::as_name) {
        Some(b"DeviceRGB") => 3,
        Some(b"DeviceGray") => 1,
        _ => match cs.as_deref().and_then(Object::as_array).map(|a| a.to_vec()).as_deref() {
            Some([name, icc]) if name.as_name() == Some(b"ICCBased") => {
                let icc = doc.resolve(icc);
                match &*icc {
                    Object::Stream(i) => match int(&i.dict, b"N") {
                        Some(3) => 3,
                        Some(1) => 1,
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            _ => return None,
        },
    };
    let px = (w * h) as usize;
    let data = s.decoded().ok().filter(|d| d.len() >= px * channels)?;
    let alpha: Option<Vec<u8>> = s.dict.reference(b"SMask").and_then(|m| match &*doc.get(m) {
        Object::Stream(m) if int(&m.dict, b"Width") == Some(i64::from(w)) && int(&m.dict, b"Height") == Some(i64::from(h)) => {
            m.decoded().ok().filter(|d| d.len() >= px)
        }
        _ => None,
    });
    let rgba: Vec<u8> = (0..px)
        .flat_map(|i| {
            let (r, g, b) = if channels == 3 { (data[i * 3], data[i * 3 + 1], data[i * 3 + 2]) } else { (data[i], data[i], data[i]) };
            [r, g, b, alpha.as_ref().map_or(255, |a| a[i])]
        })
        .collect();
    Some(("image/png", png(w, h, &rgba), w, h))
}

/// The classic's picture of the signature `d`: `(mime, bytes, width, height)`.
fn picture(doc: &Document, d: &Dict) -> Option<(&'static str, Vec<u8>, u32, u32)> {
    let r = nums_at(Some(doc), d, b"Rect").and_then(|r| <[f64; 4]>::try_from(r).ok()).map(normalize)?;
    let color = nums_at(Some(doc), d, b"C").and_then(|c| <[f64; 3]>::try_from(c).ok()).unwrap_or([0.0; 3]);
    let painted = match d.name(b"Subtype") {
        Some(b"Ink") => {
            let ink = get(Some(doc), d, b"InkList")?;
            let strokes: Vec<Vec<f64>> =
                ink.as_array()?.iter().filter_map(|s| doc.resolve(s).as_array().map(|a| a.iter().filter_map(Object::as_f64).collect())).collect();
            let width = get(Some(doc), d, b"BS").and_then(|b| b.as_dict().and_then(|b| b.get(b"W")).and_then(Object::as_f64)).unwrap_or(1.5);
            paint_strokes(&strokes, width, r)?
        }
        _ if d.name(b"Name") == Some(b"PCTypedSignature") => {
            let outline = get(Some(doc), d, b"PCOutline")?;
            let contours: Vec<Vec<f64>> =
                outline.as_array()?.iter().filter_map(|c| doc.resolve(c).as_array().map(|a| a.iter().filter_map(Object::as_f64).collect())).collect();
            paint_outlines(&contours, r)?
        }
        _ => return picture_of(doc, d.reference(b"PCPicture")?),
    };
    let (w, h, cover) = painted;
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    Some(("image/png", png(w, h, &rgba(&cover, color)), w, h))
}

/// A signature made here (`r`, dated `meta`) as the classic's own picture. A signature turned with its page is left
/// as it is (the classic would draw its picture unturned).
pub(crate) fn adopt_signature(doc: &mut Document, r: ObjRef, meta: &Meta) {
    let mut d = crate::lookup::annot_dict(doc, r);
    if type_of(Some(doc), &d) != Some("image") || d.get(KEY).is_some() {
        return;
    }
    let turned =
        ["PCPictureRotate", "PCStampRotate"].iter().any(|k| d.get(k.as_bytes()).and_then(Object::as_int).is_some_and(|t| t.rem_euclid(360) != 0));
    let Some(date) = meta.date.as_deref().filter(|_| !turned) else { return };
    let Some((mime, bytes, w, h)) = picture(doc, &d) else { return };
    let id = format!("m{}", if meta.id.is_empty() { "1".into() } else { meta.id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "") });
    let iso = super::super::iso_of(date).map_or(Value::Null, Value::from);
    let mut sd = Dict::new();
    sd.set(b"JDMime".to_vec(), PdfString::literal(mime.as_bytes().to_vec()));
    sd.set(b"JDW".to_vec(), Object::Int(i64::from(w)));
    sd.set(b"JDH".to_vec(), Object::Int(i64::from(h)));
    let asset = doc.add(Object::Stream(Stream::from_raw(sd, bytes)));
    d.set(b"JDPDF_Asset".to_vec(), Object::Ref(asset));
    let subject = super::text_at(Some(doc), &d, b"Subj").unwrap_or_else(|| "Signature".into());
    let j = json!({ "id": id, "type": "image", "created": iso, "modified": iso, "assetId": format!("a{}", &id[1..]), "subject": subject, "rot": 0 });
    d.set(KEY.to_vec(), PdfString::text(&j.to_string()));
    match rebuilt(Some(doc), &d) {
        Some(j) => d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string())),
        None => {
            d.remove(KEY);
            d.remove(b"JDPDF_Asset");
        }
    }
    doc.set(r, Object::Dict(d));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_painted_signature_is_a_png_with_its_strokes_and_clear_round_them() {
        let (w, h, cover) = paint_strokes(&[vec![10.0, 10.0, 90.0, 30.0]], 2.0, [0.0, 0.0, 100.0, 40.0]).expect("painted");
        assert!(cover.iter().any(|c| *c > 0.9) && cover.iter().filter(|c| **c == 0.0).count() > w * h / 2);
        let bytes = png(w as u32, h as u32, &rgba(&cover, [0.0, 0.0, 0.5]));
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.ends_with(&[0xae, 0x42, 0x60, 0x82]), "a PNG, its end chunk's CRC the known one");
        let (_, _, filled) = paint_outlines(&[vec![0.1, 0.1, 0.9, 0.1, 0.9, 0.9, 0.1, 0.9]], [0.0, 0.0, 50.0, 50.0]).expect("painted");
        let full = filled.iter().filter(|c| **c > 0.99).count();
        assert!(full > filled.len() / 2 && full < filled.len(), "the outline's inside is filled, its outside clear");
    }
}
