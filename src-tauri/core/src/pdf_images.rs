//! Embedded page-image extraction from PDF files, for scanned-PDF
//! OCR (medium tier, item 8).
//!
//! Why this exists: the pinned engine's `extract --ocr CMD` protocol
//! (verified live v0.3.0) hands CMD the WHOLE PDF on stdin plus
//! `WEAVON_OCR_PAGE` / `WEAVON_OCR_WIDTH_PT` / `WEAVON_OCR_HEIGHT_PT`
//! / `WEAVON_OCR_IMAGE_COUNT` in the environment, once per scanned
//! page, and reads the recognized text from CMD's stdout. It does
//! not render the page or extract its image — that is CMD's job.
//! This app has no bundled PDF renderer, so the fixed OCR helper
//! (this app's own binary, `--weavon-ocr-page` mode) extracts the
//! page's embedded image(s) here and feeds them to the guided local
//! Tesseract. Documents never leave the machine.
//!
//! Supported image encodings (the ones real scanners produce):
//! - `DCTDecode` — the stream IS a JPEG file; passed through as-is.
//! - `FlateDecode` / unfiltered raw samples — inflated, un-predicted
//!   (TIFF + PNG predictors), and written as PNM (P5/P6), which
//!   Tesseract reads natively. DeviceGray / DeviceRGB / DeviceCMYK
//!   (converted) and ICCBased with 1/3/4 components; 1/2/4/8/16 bits
//!   per component for gray, 8/16 for colour.
//!
//! Honestly unsupported (reported per page, never faked):
//! `CCITTFaxDecode` (bi-level fax scans), `JBIG2Decode`,
//! `JPXDecode` (JPEG 2000), `LZWDecode`, indexed colour, inline
//! images in content streams, and encrypted PDFs. A page whose
//! image cannot be decoded fails the helper, the engine keeps its
//! `W_PDF_SCANNED_PAGE_NEEDS_OCR` diagnostic, and the UI shows the
//! page as still needing OCR instead of pretending it worked.
//!
//! The parser is a tolerant object scanner, not a full PDF reader:
//! it walks indirect objects (skipping stream bytes by `/Length`),
//! expands object streams (`/ObjStm`, where modern producers hide
//! page dictionaries), follows the catalog page tree for page
//! order, and resolves inherited `/Resources`. Cross-reference
//! tables/streams are not needed for that and are ignored.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

/// Largest PDF the helper accepts on stdin (the engine hands it the
/// whole file per scanned page).
pub const MAX_PDF_BYTES: usize = 128 * 1024 * 1024;
/// Largest decoded page image kept in memory.
const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;
const MAX_PAGES: usize = 5_000;
const MAX_DIMENSION: u32 = 30_000;

/// One embedded image on a page, as inventoried (not yet decoded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImageInfo {
    pub width: u32,
    pub height: u32,
    /// Filter name (`DCTDecode`, `FlateDecode`, …) or `none`.
    pub filter: String,
    pub supported: bool,
    /// Why not, when `supported` is false.
    pub unsupported_reason: Option<String>,
}

/// Image inventory for one page (1-based `page`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfPageImages {
    pub page: u32,
    pub images: Vec<PageImageInfo>,
}

/// Whole-document image inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfInventory {
    pub page_count: u32,
    pub pages: Vec<PdfPageImages>,
}

/// One decoded page image ready to hand to Tesseract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    /// File extension for the temp file (`jpg` or `pnm`).
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct PdfObject {
    dict: String,
    stream: Option<Vec<u8>>,
}

type Objects = BTreeMap<u32, PdfObject>;

/// Inventory the embedded images of every page.
pub fn inventory(pdf: &[u8]) -> Result<PdfInventory, String> {
    let objects = parse_objects(pdf)?;
    let page_refs = page_order(&objects);
    if page_refs.len() > MAX_PAGES {
        return Err(format!(
            "PDF has {} pages; at most {MAX_PAGES} are supported for OCR",
            page_refs.len()
        ));
    }
    let mut pages = Vec::with_capacity(page_refs.len());
    for (index, page_ref) in page_refs.iter().enumerate() {
        let images = page_image_refs(&objects, *page_ref)
            .iter()
            .filter_map(|r| objects.get(r))
            .map(image_info)
            .collect();
        pages.push(PdfPageImages {
            page: index as u32 + 1,
            images,
        });
    }
    Ok(PdfInventory {
        page_count: page_refs.len() as u32,
        pages,
    })
}

/// Decode every embedded image of one 1-based page into files
/// Tesseract can read. Errors name the unsupported encoding so the
/// failure is honest; a page with no embedded image is an error too
/// (the engine only calls the helper for image pages).
pub fn decode_page_images(pdf: &[u8], page: u32) -> Result<Vec<DecodedImage>, String> {
    let objects = parse_objects(pdf)?;
    let page_refs = page_order(&objects);
    let page_ref = page_refs
        .get(page.saturating_sub(1) as usize)
        .ok_or_else(|| format!("PDF page {page} does not exist ({} pages)", page_refs.len()))?;
    let refs = page_image_refs(&objects, *page_ref);
    if refs.is_empty() {
        return Err(format!("PDF page {page} has no embedded image to OCR"));
    }
    let mut out = Vec::with_capacity(refs.len());
    for r in refs {
        let object = objects
            .get(&r)
            .ok_or_else(|| format!("PDF image object {r} is missing"))?;
        out.push(decode_image(object)?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Object scanning
// ---------------------------------------------------------------------------

fn parse_objects(pdf: &[u8]) -> Result<Objects, String> {
    if pdf.len() > MAX_PDF_BYTES {
        return Err(format!(
            "PDF is {} MiB; at most {} MiB is supported for OCR",
            pdf.len() / (1024 * 1024),
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }
    if !pdf.starts_with(b"%PDF-") {
        return Err("input is not a PDF file".to_string());
    }
    if find_subslice(pdf, b"/Encrypt").is_some() {
        return Err(
            "PDF is encrypted; scanned-page OCR does not support encrypted PDFs".to_string(),
        );
    }
    // Indirect stream lengths (`/Length 6 0 R`, CORE-7) point at a
    // plain-integer object that may appear AFTER the stream, so
    // collect those first in a pre-scan.
    let int_objects = scan_int_objects(pdf);
    let mut objects: Objects = BTreeMap::new();
    let mut pos = 0usize;
    while let Some((num, body_start)) = next_object_header(pdf, pos) {
        // Object body ends at `endobj`, but stream bytes may contain
        // that byte sequence — so when a stream with a usable
        // /Length exists, skip exactly the stream first.
        let stream_at = find_subslice(&pdf[body_start..], b"stream")
            .map(|i| body_start + i)
            .filter(|&s| {
                // `stream` must be a standalone keyword, not part of
                // `endstream` or a name inside the dictionary.
                (s == 0 || !pdf[s - 1].is_ascii_alphanumeric())
                    && pdf.get(s + 6).is_some_and(|b| *b == b'\n' || *b == b'\r')
            });
        let endobj_at = find_subslice(&pdf[body_start..], b"endobj").map(|i| body_start + i);
        let (dict_end, stream, next_pos) = match stream_at {
            Some(s) if endobj_at.is_none_or(|e| s < e) => {
                let dict = String::from_utf8_lossy(&pdf[body_start..s]).into_owned();
                let data_start = skip_eol(pdf, s + 6);
                let length = stream_length(&dict, &int_objects);
                let (bytes, after) = match length {
                    Some(n) if data_start + n <= pdf.len() => {
                        (pdf[data_start..data_start + n].to_vec(), data_start + n)
                    }
                    _ => {
                        // No usable length: take up to `endstream`.
                        let end = find_subslice(&pdf[data_start..], b"endstream")
                            .map(|i| data_start + i)
                            .unwrap_or(pdf.len());
                        let mut bytes = pdf[data_start..end].to_vec();
                        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
                            bytes.pop();
                        }
                        (bytes, end)
                    }
                };
                let after_endobj = find_subslice(&pdf[after..], b"endobj")
                    .map(|i| after + i + 6)
                    .unwrap_or(pdf.len());
                (s, Some(bytes), after_endobj)
            }
            _ => {
                let end = endobj_at.unwrap_or(pdf.len());
                (end, None, (end + 6).min(pdf.len()))
            }
        };
        let dict = String::from_utf8_lossy(&pdf[body_start..dict_end]).into_owned();
        // Later definitions win (incremental updates append revised
        // objects with the same number).
        objects.insert(num, PdfObject { dict, stream });
        pos = next_pos.max(body_start + 1);
        if pos >= pdf.len() {
            break;
        }
    }
    if objects.is_empty() {
        return Err("no PDF objects could be read".to_string());
    }
    expand_object_streams(&mut objects);
    Ok(objects)
}

/// Find the next `N G obj` header at or after `from`.
/// Returns `(object_number, body_start)`.
fn next_object_header(pdf: &[u8], from: usize) -> Option<(u32, usize)> {
    let mut search = from;
    while let Some(rel) = find_subslice(&pdf[search..], b" obj") {
        let obj_at = search + rel + 1; // index of `obj`
        // Walk back over `G ` then `N`.
        let before = &pdf[..obj_at - 1]; // excludes the space before obj
        let gen_start = before
            .iter()
            .rposition(|b| !b.is_ascii_digit())
            .map(|i| i + 1)
            .unwrap_or(0);
        if gen_start == before.len() {
            search = obj_at + 3;
            continue;
        }
        let num_part = &before[..gen_start.saturating_sub(1)];
        let num_start = num_part
            .iter()
            .rposition(|b| !b.is_ascii_digit())
            .map(|i| i + 1)
            .unwrap_or(0);
        if num_start == num_part.len() {
            search = obj_at + 3;
            continue;
        }
        let num: u32 = match std::str::from_utf8(&num_part[num_start..])
            .ok()
            .and_then(|s| s.parse().ok())
        {
            Some(n) if n > 0 => n,
            _ => {
                search = obj_at + 3;
                continue;
            }
        };
        // The byte after `obj` must end the keyword.
        match pdf.get(obj_at + 3) {
            Some(b) if b.is_ascii_whitespace() || *b == b'<' || *b == b'[' => {
                return Some((num, obj_at + 3));
            }
            _ => search = obj_at + 3,
        }
    }
    None
}

/// Plain-integer indirect objects (`6 0 obj 12 endobj`), for
/// resolving indirect `/Length` references. Later definitions win
/// (incremental updates), matching the main object scan.
fn scan_int_objects(pdf: &[u8]) -> BTreeMap<u32, i64> {
    let mut out = BTreeMap::new();
    let mut pos = 0usize;
    while let Some((num, body_start)) = next_object_header(pdf, pos) {
        let end = find_subslice(&pdf[body_start..], b"endobj")
            .map(|i| body_start + i)
            .unwrap_or(pdf.len());
        let body = String::from_utf8_lossy(&pdf[body_start..end]);
        if let Ok(n) = body.trim().parse::<i64>() {
            out.insert(num, n);
        }
        pos = (end + 6).min(pdf.len()).max(body_start + 1);
        if pos >= pdf.len() {
            break;
        }
    }
    out
}

/// Stream length from a dict: direct `/Length 12` or indirect
/// `/Length 6 0 R` resolved through the integer-object pre-scan.
/// `dict_int` alone would read the indirect form as `6` (CORE-7).
fn stream_length(dict: &str, int_objects: &BTreeMap<u32, i64>) -> Option<usize> {
    if let Some(r) = dict_ref(dict, "Length") {
        return int_objects
            .get(&r)
            .filter(|n| **n >= 0)
            .map(|n| *n as usize);
    }
    dict_int(dict, "Length")
        .filter(|n| *n >= 0)
        .map(|n| n as usize)
}

/// Expand `/ObjStm` object streams: page dictionaries of modern
/// PDFs often live compressed inside them.
fn expand_object_streams(objects: &mut Objects) {
    let stm_nums: Vec<u32> = objects
        .iter()
        .filter(|(_, o)| dict_name(&o.dict, "Type").as_deref() == Some("ObjStm"))
        .map(|(n, _)| *n)
        .collect();
    for num in stm_nums {
        let Some(object) = objects.get(&num).cloned() else {
            continue;
        };
        let (Some(stream), Some(count), Some(first)) = (
            object.stream.as_deref(),
            dict_int(&object.dict, "N"),
            dict_int(&object.dict, "First"),
        ) else {
            continue;
        };
        if count < 0 || first < 0 {
            continue;
        }
        let Ok(decoded) = inflate(stream) else {
            continue;
        };
        let (count, first) = (count as usize, first as usize);
        if first > decoded.len() {
            continue;
        }
        let header = String::from_utf8_lossy(&decoded[..first]).into_owned();
        let fields: Vec<&str> = header.split_whitespace().collect();
        for pair in fields.as_chunks::<2>().0.iter().take(count) {
            let (Ok(obj_num), Ok(offset)) = (pair[0].parse::<u32>(), pair[1].parse::<usize>())
            else {
                continue;
            };
            let start = first + offset;
            if start > decoded.len() {
                continue;
            }
            // Body runs to the next object's offset (or stream end);
            // the header order gives the boundaries.
            let end = fields
                .as_chunks::<2>()
                .0
                .iter()
                .filter_map(|p| p[1].parse::<usize>().ok())
                .filter(|o| *o > offset)
                .min()
                .map(|o| first + o)
                .unwrap_or(decoded.len());
            let body =
                String::from_utf8_lossy(&decoded[start..end.min(decoded.len())]).into_owned();
            objects.entry(obj_num).or_insert(PdfObject {
                dict: body,
                stream: None,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Page tree + image references
// ---------------------------------------------------------------------------

fn page_order(objects: &Objects) -> Vec<u32> {
    // Catalog → /Pages → recursive /Kids.
    let catalog_pages = objects
        .values()
        .find(|o| dict_name(&o.dict, "Type").as_deref() == Some("Catalog"))
        .and_then(|o| dict_ref(&o.dict, "Pages"));
    if let Some(root) = catalog_pages {
        let mut pages = Vec::new();
        let mut seen = BTreeSet::new();
        collect_pages(objects, root, &mut pages, &mut seen, 0);
        if !pages.is_empty() {
            return pages;
        }
    }
    // Fallback: every /Type /Page object in number order.
    objects
        .iter()
        .filter(|(_, o)| dict_name(&o.dict, "Type").as_deref() == Some("Page"))
        .map(|(n, _)| *n)
        .collect()
}

fn collect_pages(
    objects: &Objects,
    node: u32,
    pages: &mut Vec<u32>,
    seen: &mut BTreeSet<u32>,
    depth: usize,
) {
    if depth > 32 || !seen.insert(node) || pages.len() > MAX_PAGES {
        return;
    }
    let Some(object) = objects.get(&node) else {
        return;
    };
    match dict_name(&object.dict, "Type").as_deref() {
        Some("Page") => pages.push(node),
        _ => {
            for kid in dict_ref_array(&object.dict, "Kids") {
                collect_pages(objects, kid, pages, seen, depth + 1);
            }
        }
    }
}

/// Image XObject references of a page, in resource-dict order,
/// excluding soft masks (`/SMask` targets are alpha, not content).
fn page_image_refs(objects: &Objects, page_ref: u32) -> Vec<u32> {
    let Some(resources) = page_resources(objects, page_ref) else {
        return Vec::new();
    };
    // /XObject may be an inline dict or a reference to one.
    let xobject_dict = match dict_ref(&resources, "XObject") {
        Some(r) => objects.get(&r).map(|o| o.dict.clone()),
        None => dict_section(&resources, "XObject"),
    };
    let Some(xobject_dict) = xobject_dict else {
        return Vec::new();
    };
    let mut refs: Vec<u32> = Vec::new();
    for r in all_refs(&xobject_dict) {
        if let Some(object) = objects.get(&r)
            && dict_name(&object.dict, "Subtype").as_deref() == Some("Image")
            && !refs.contains(&r)
        {
            refs.push(r);
        }
    }
    // Drop soft-mask images.
    let masks: BTreeSet<u32> = refs
        .iter()
        .filter_map(|r| objects.get(r))
        .filter_map(|o| dict_ref(&o.dict, "SMask"))
        .collect();
    refs.retain(|r| !masks.contains(r));
    refs
}

/// The page's `/Resources` dictionary text, following inheritance
/// through `/Parent` and a possible indirect reference.
fn page_resources(objects: &Objects, page_ref: u32) -> Option<String> {
    let mut current = Some(page_ref);
    let mut seen = BTreeSet::new();
    while let Some(num) = current {
        if !seen.insert(num) {
            return None;
        }
        let object = objects.get(&num)?;
        if let Some(r) = dict_ref(&object.dict, "Resources")
            && let Some(res) = objects.get(&r)
        {
            return Some(res.dict.clone());
        }
        if let Some(section) = dict_section(&object.dict, "Resources") {
            return Some(section);
        }
        current = dict_ref(&object.dict, "Parent");
    }
    None
}

// ---------------------------------------------------------------------------
// Image decoding
// ---------------------------------------------------------------------------

fn image_info(object: &PdfObject) -> PageImageInfo {
    let filter = image_filter(&object.dict).unwrap_or_else(|| "none".to_string());
    // Lightweight support check (no decode): inventory runs over
    // every page, decoding is per scanned page in the helper.
    let (supported, reason) = match filter.as_str() {
        "DCTDecode" | "FlateDecode" | "none" => match colour_components(&object.dict) {
            Ok(_) => (true, None),
            Err(e) => (false, Some(e)),
        },
        other => (
            false,
            Some(format!(
                "page image uses {other}, which scanned-page OCR does not decode yet \
                 (supported: DCTDecode/JPEG and FlateDecode)"
            )),
        ),
    };
    PageImageInfo {
        width: dict_int_any(&object.dict, &["Width", "W"])
            .unwrap_or(0)
            .max(0) as u32,
        height: dict_int_any(&object.dict, &["Height", "H"])
            .unwrap_or(0)
            .max(0) as u32,
        filter,
        supported,
        unsupported_reason: reason,
    }
}

/// The single filter name of an image dict (`/Filter /DCTDecode` or
/// `/Filter [/FlateDecode]`). Multiple chained filters return the
/// joined names so the unsupported reason can name them.
fn normalize_filter_name(name: &str) -> String {
    match name {
        "Fl" => "FlateDecode".to_string(),
        "DCT" => "DCTDecode".to_string(),
        other => other.to_string(),
    }
}

fn image_filter(dict: &str) -> Option<String> {
    if let Some(name) = dict_name_any(dict, &["Filter", "F"]) {
        return Some(normalize_filter_name(&name));
    }
    let section = dict_array_section(dict, "Filter").or_else(|| dict_array_section(dict, "F"))?;
    let names: Vec<String> = section
        .split('/')
        .skip(1)
        .filter_map(|part| {
            let name: String = part
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect();
    (!names.is_empty()).then(|| {
        names
            .iter()
            .map(|n| normalize_filter_name(n))
            .collect::<Vec<_>>()
            .join("+")
    })
}

fn decode_image(object: &PdfObject) -> Result<DecodedImage, String> {
    let dict = &object.dict;
    let width = dict_int_any(dict, &["Width", "W"]).unwrap_or(0);
    let height = dict_int_any(dict, &["Height", "H"]).unwrap_or(0);
    if width <= 0 || height <= 0 || width as u32 > MAX_DIMENSION || height as u32 > MAX_DIMENSION {
        return Err(format!(
            "page image has unsupported dimensions {width}x{height}"
        ));
    }
    let (width, height) = (width as u32, height as u32);
    let stream = object
        .stream
        .as_deref()
        .ok_or_else(|| "page image has no stream data".to_string())?;
    let filter = image_filter(dict);
    match filter.as_deref() {
        Some("DCTDecode") => {
            if stream.len() < 2 || stream[0] != 0xFF || stream[1] != 0xD8 {
                return Err("DCTDecode page image is not a JPEG stream".to_string());
            }
            Ok(DecodedImage {
                extension: "jpg",
                bytes: stream.to_vec(),
            })
        }
        Some("FlateDecode") | None => {
            let raw = match filter.as_deref() {
                Some(_) => inflate(stream)?,
                None => stream.to_vec(),
            };
            let pnm = raw_samples_to_pnm(dict, width, height, &raw)?;
            Ok(DecodedImage {
                extension: "pnm",
                bytes: pnm,
            })
        }
        Some(other) => Err(format!(
            "page image uses {other}, which scanned-page OCR does not decode yet \
             (supported: DCTDecode/JPEG and FlateDecode)"
        )),
    }
}

fn inflate(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = flate2::read::ZlibDecoder::new(data);
    let mut out = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = decoder
            .read(&mut chunk)
            .map_err(|e| format!("cannot inflate PDF stream: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        if out.len() > MAX_DECODED_BYTES {
            return Err("decoded PDF stream exceeds the size limit".to_string());
        }
    }
    Ok(out)
}

/// Convert raw (already inflated) samples to a PNM image, applying
/// the DecodeParms predictor first when present.
fn raw_samples_to_pnm(dict: &str, width: u32, height: u32, raw: &[u8]) -> Result<Vec<u8>, String> {
    let bpc = dict_int_any(dict, &["BitsPerComponent", "BPC"]).unwrap_or(8);
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(format!("unsupported BitsPerComponent {bpc}"));
    }
    let bpc = bpc as u32;
    let components = colour_components(dict)?;
    if components > 1 && bpc < 8 {
        return Err(format!("unsupported {bpc}-bit colour page image"));
    }
    let parms = dict_section(dict, "DecodeParms")
        .or_else(|| dict_section(dict, "DP"))
        .or_else(|| dict_array_section(dict, "DecodeParms"))
        .or_else(|| dict_array_section(dict, "DP"))
        .unwrap_or_default();
    let predictor = dict_int(&parms, "Predictor").unwrap_or(1);
    let columns = dict_int(&parms, "Columns").unwrap_or(width as i64).max(1) as u32;
    let colors = dict_int(&parms, "Colors")
        .unwrap_or(components as i64)
        .max(1) as u32;
    let row_bytes = (columns as usize)
        .checked_mul(colors as usize)
        .and_then(|n| n.checked_mul(bpc as usize))
        .map(|n| n.div_ceil(8))
        .ok_or("page image dimensions are too large")?;
    // Reject impossible dimensions before allocating from them: the
    // raw data must actually hold the rows the dict claims.
    let stride = if (10..=15).contains(&predictor) {
        row_bytes + 1
    } else {
        row_bytes
    };
    if stride
        .checked_mul(height as usize)
        .is_none_or(|need| need > raw.len())
    {
        return Err("page image data is shorter than its dimensions".to_string());
    }
    let rows = un_predict(raw, predictor, row_bytes, height as usize, colors, bpc)?;
    // Samples per row of the actual image (Columns usually = Width).
    let samples_per_row = width as usize * components as usize;
    let mut pixels: Vec<u8> = Vec::with_capacity(samples_per_row * height as usize);
    for row in &rows {
        match bpc {
            8 => {
                if row.len() < samples_per_row {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
                pixels.extend_from_slice(&row[..samples_per_row]);
            }
            16 => {
                if row.len() < samples_per_row * 2 {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
                pixels.extend((0..samples_per_row).map(|i| row[i * 2]));
            }
            // 1/2/4-bit gray: expand to 8-bit (sample max = white).
            _ => {
                let max = (1u32 << bpc) - 1;
                let mut produced = 0usize;
                for byte in row.iter() {
                    let per_byte = 8 / bpc;
                    for k in 0..per_byte {
                        if produced >= samples_per_row {
                            break;
                        }
                        let shift = 8 - bpc * (k + 1);
                        let sample = (byte >> shift) as u32 & max;
                        pixels.push((sample * 255 / max) as u8);
                        produced += 1;
                    }
                }
                if produced < samples_per_row {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
            }
        }
    }
    // /Decode array may invert gray (common for 1-bit scans):
    // [1 0] means sample 0 is white. Only the gray inversion is
    // applied; colour decode arrays are left as-is.
    if components == 1
        && let Some(decode) =
            dict_array_section(dict, "Decode").or_else(|| dict_array_section(dict, "D"))
    {
        let nums: Vec<f64> = decode
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if nums.len() >= 2 && nums[0] > nums[1] {
            for p in pixels.iter_mut() {
                *p = 255 - *p;
            }
        }
    }
    let mut out = Vec::with_capacity(pixels.len() + 32);
    if components == 1 {
        out.extend_from_slice(format!("P5\n{width} {height}\n255\n").as_bytes());
        out.extend_from_slice(&pixels);
    } else if components == 3 {
        out.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
        out.extend_from_slice(&pixels);
    } else if components == 4 {
        // DeviceCMYK → RGB (PDF CMYK is subtractive: 0 = no ink).
        out.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
        for cmyk in pixels.as_chunks::<4>().0 {
            let (c, m, y, k) = (
                cmyk[0] as u32,
                cmyk[1] as u32,
                cmyk[2] as u32,
                cmyk[3] as u32,
            );
            out.push((255 - (c + k).min(255)) as u8);
            out.push((255 - (m + k).min(255)) as u8);
            out.push((255 - (y + k).min(255)) as u8);
        }
    } else {
        return Err(format!("unsupported {components}-component page image"));
    }
    Ok(out)
}

/// Colour components from `/ColorSpace`: DeviceGray=1, DeviceRGB=3,
/// DeviceCMYK=4, ICCBased by its `/N` (in the referenced stream
/// dict — approximated here by the array's trailing name when the
/// profile is not resolvable from the dict alone: callers pass the
/// image dict only, so ICCBased without a visible component count
/// falls back to the DecodeParms `/Colors`, else RGB).
fn colour_components(dict: &str) -> Result<u32, String> {
    if let Some(name) = dict_name_any(dict, &["ColorSpace", "CS"]) {
        return match name.as_str() {
            "DeviceGray" | "G" => Ok(1),
            "DeviceRGB" | "RGB" => Ok(3),
            "DeviceCMYK" | "CMYK" => Ok(4),
            other => Err(format!("unsupported page-image colour space {other}")),
        };
    }
    if let Some(array) =
        dict_array_section(dict, "ColorSpace").or_else(|| dict_array_section(dict, "CS"))
    {
        if array.contains("ICCBased") {
            // Component count rides in DecodeParms /Colors for
            // predicted data; unpredicated ICC scans are RGB in
            // practice. The row-length check in the caller rejects
            // a wrong guess instead of producing garbage silently
            // only when data is short — document the assumption.
            let parms = dict_section(dict, "DecodeParms")
                .or_else(|| dict_section(dict, "DP"))
                .unwrap_or_default();
            if let Some(colors) = dict_int(&parms, "Colors") {
                return Ok(colors.max(1) as u32);
            }
            return Ok(3);
        }
        if array.contains("Indexed") {
            return Err(
                "indexed-colour page images are not decoded by scanned-page OCR yet".to_string(),
            );
        }
        if array.contains("DeviceGray") {
            return Ok(1);
        }
        if array.contains("DeviceCMYK") {
            return Ok(4);
        }
        if array.contains("DeviceRGB") {
            return Ok(3);
        }
    }
    // No colour space: image masks and some producers omit it; gray
    // is the only sane reading.
    Ok(1)
}

/// Undo a FlateDecode predictor. `predictor` 1 = none, 2 = TIFF
/// horizontal differencing, 10–15 = PNG row filters (each row is
/// prefixed with a filter-type byte).
fn un_predict(
    raw: &[u8],
    predictor: i64,
    row_bytes: usize,
    height: usize,
    colors: u32,
    bpc: u32,
) -> Result<Vec<Vec<u8>>, String> {
    if row_bytes == 0 {
        return Err("page image has zero-width rows".to_string());
    }
    let bpp = ((colors * bpc) as usize).div_ceil(8).max(1); // bytes per pixel (ceil)
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(height);
    match predictor {
        1 => {
            for i in 0..height {
                let start = i * row_bytes;
                if start + row_bytes > raw.len() {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
                rows.push(raw[start..start + row_bytes].to_vec());
            }
        }
        2 => {
            // TIFF: each component is the difference from the same
            // component of the previous pixel (8/16-bit only here).
            if bpc != 8 && bpc != 16 {
                return Err("unsupported TIFF predictor bit depth".to_string());
            }
            let step = colors as usize * (bpc as usize / 8);
            for i in 0..height {
                let start = i * row_bytes;
                if start + row_bytes > raw.len() {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
                let mut row = raw[start..start + row_bytes].to_vec();
                for j in step..row.len() {
                    row[j] = row[j].wrapping_add(row[j - step]);
                }
                rows.push(row);
            }
        }
        10..=15 => {
            let stride = row_bytes + 1;
            let mut prev = vec![0u8; row_bytes];
            for i in 0..height {
                let start = i * stride;
                if start + stride > raw.len() {
                    return Err("page image data is shorter than its dimensions".to_string());
                }
                let filter = raw[start];
                let line = &raw[start + 1..start + stride];
                let mut row = vec![0u8; row_bytes];
                for j in 0..row_bytes {
                    let left = if j >= bpp { row[j - bpp] } else { 0 };
                    let up = prev[j];
                    let up_left = if j >= bpp { prev[j - bpp] } else { 0 };
                    row[j] = match filter {
                        0 => line[j],
                        1 => line[j].wrapping_add(left),
                        2 => line[j].wrapping_add(up),
                        3 => line[j].wrapping_add(((left as u16 + up as u16) / 2) as u8),
                        4 => line[j].wrapping_add(paeth(left, up, up_left)),
                        other => {
                            return Err(format!("unsupported PNG row filter {other} in PDF image"));
                        }
                    };
                }
                prev = row.clone();
                rows.push(row);
            }
        }
        other => return Err(format!("unsupported FlateDecode predictor {other}")),
    }
    Ok(rows)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

// ---------------------------------------------------------------------------
// Dictionary helpers (tolerant, text-level)
// ---------------------------------------------------------------------------

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn skip_eol(pdf: &[u8], at: usize) -> usize {
    if pdf.get(at) == Some(&b'\r') && pdf.get(at + 1) == Some(&b'\n') {
        at + 2
    } else if matches!(pdf.get(at), Some(b'\n' | b'\r')) {
        at + 1
    } else {
        at
    }
}

/// Value text after `/Key` in a dict, trimmed of leading space.
fn dict_value<'a>(dict: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("/{key}");
    let mut search = 0;
    while let Some(rel) = dict[search..].find(&needle) {
        let at = search + rel;
        let after = &dict[at + needle.len()..];
        // Key must end here (next char is a delimiter), so /Page
        // does not match /Pages and /Length does not match /Length1.
        match after.chars().next() {
            Some(c) if c.is_ascii_alphanumeric() => {
                search = at + needle.len();
                continue;
            }
            _ => return Some(after.trim_start()),
        }
    }
    None
}

fn dict_name(dict: &str, key: &str) -> Option<String> {
    let value = dict_value(dict, key)?;
    let rest = value.strip_prefix('/')?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

fn dict_int(dict: &str, key: &str) -> Option<i64> {
    let value = dict_value(dict, key)?;
    let token: String = value
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    token.parse().ok()
}

/// First present of several equivalent keys (full name and the
/// abbreviated image-dict form: `/W`, `/H`, `/BPC`, … — CORE-7).
fn dict_int_any(dict: &str, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|k| dict_int(dict, k))
}

fn dict_name_any(dict: &str, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| dict_name(dict, k))
}

/// `/Key N G R` → N.
fn dict_ref(dict: &str, key: &str) -> Option<u32> {
    let value = dict_value(dict, key)?;
    parse_ref(value)
}

fn parse_ref(value: &str) -> Option<u32> {
    let mut parts = value.split_whitespace();
    let num: u32 = parts.next()?.parse().ok()?;
    let _gen: u32 = parts.next()?.parse().ok()?;
    if parts.next()?.trim_end_matches(['>', ']', ')']) == "R" {
        Some(num)
    } else {
        None
    }
}

/// All `N G R` references in a dict fragment, in order.
fn all_refs(fragment: &str) -> Vec<u32> {
    let tokens: Vec<&str> = fragment.split_whitespace().collect();
    let mut refs = Vec::new();
    let mut i = 0;
    while i + 2 < tokens.len() {
        // `4 0 R>>` (no space before the dict close) is common in
        // producer output; strip trailing delimiters from the R.
        if tokens[i + 2].trim_end_matches(['>', ']', ')']) == "R"
            && let Ok(num) = tokens[i].parse::<u32>()
            && tokens[i + 1].parse::<u32>().is_ok()
        {
            refs.push(num);
            i += 3;
        } else {
            i += 1;
        }
    }
    refs
}

/// `/Key [ … ]` array contents.
fn dict_array_section(dict: &str, key: &str) -> Option<String> {
    let value = dict_value(dict, key)?;
    let rest = value.strip_prefix('[')?;
    let end = rest.find(']')?;
    Some(rest[..end].to_string())
}

fn dict_ref_array(dict: &str, key: &str) -> Vec<u32> {
    dict_array_section(dict, key)
        .map(|section| all_refs(&section))
        .unwrap_or_default()
}

/// `/Key << … >>` nested dictionary contents (balanced).
fn dict_section(dict: &str, key: &str) -> Option<String> {
    let value = dict_value(dict, key)?;
    let rest = value.strip_prefix("<<")?;
    let mut depth = 1usize;
    let mut i = 0usize;
    let bytes = rest.as_bytes();
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"<<" => {
                depth += 1;
                i += 2;
            }
            b">>" => {
                depth -= 1;
                if depth == 0 {
                    return Some(rest[..i].to_string());
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal PDF from numbered object bodies.
    fn make_pdf(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = BTreeMap::new();
        for (num, body) in objects {
            offsets.insert(*num, out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let max = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max + 1).as_bytes());
        for n in 1..=max {
            out.extend_from_slice(
                format!("{:010} 00000 n \n", offsets.get(&n).copied().unwrap_or(0)).as_bytes(),
            );
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                max + 1
            )
            .as_bytes(),
        );
        out
    }

    fn stream_object(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        body
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    /// 3 pages: text, JPEG image, flate gray image (like the live
    /// mixed fixture verified against the engine).
    fn mixed_pdf() -> Vec<u8> {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9];
        // 4x2 gray, rows [0,64,128,255] [255,128,64,0]
        let gray = zlib(&[0, 64, 128, 255, 255, 128, 64, 0]);
        make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R 5 0 R 7 0 R] /Count 3 >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec(),
            ),
            (
                5,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 9 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                7,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im2 10 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                9,
                stream_object(
                    "/Type /XObject /Subtype /Image /Width 800 /Height 1000 \
                     /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
                    &jpeg,
                ),
            ),
            (
                10,
                stream_object(
                    "/Type /XObject /Subtype /Image /Width 4 /Height 2 \
                     /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode",
                    &gray,
                ),
            ),
        ])
    }

    #[test]
    fn inventory_and_decode_mixed_pdf() {
        let pdf = mixed_pdf();
        let inv = inventory(&pdf).unwrap();
        assert_eq!(inv.page_count, 3);
        assert!(inv.pages[0].images.is_empty());
        assert_eq!(inv.pages[1].images[0].filter, "DCTDecode");
        assert!(inv.pages[1].images[0].supported);
        assert_eq!(inv.pages[2].images[0].filter, "FlateDecode");

        let jpeg = decode_page_images(&pdf, 2).unwrap();
        assert_eq!(jpeg[0].extension, "jpg");
        assert_eq!(&jpeg[0].bytes[..2], &[0xFF, 0xD8]);

        let pnm = decode_page_images(&pdf, 3).unwrap();
        assert_eq!(pnm[0].extension, "pnm");
        assert!(pnm[0].bytes.starts_with(b"P5\n4 2\n255\n"));
        assert_eq!(&pnm[0].bytes[11..], &[0, 64, 128, 255, 255, 128, 64, 0]);

        assert!(decode_page_images(&pdf, 1).is_err(), "text page");
        assert!(decode_page_images(&pdf, 9).is_err(), "missing page");
    }

    #[test]
    fn unsupported_filter_is_named_honestly() {
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 4 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object(
                    "/Subtype /Image /Width 100 /Height 100 /ColorSpace /DeviceGray \
                     /BitsPerComponent 1 /Filter /CCITTFaxDecode",
                    &[0x00, 0xFF],
                ),
            ),
        ]);
        let inv = inventory(&pdf).unwrap();
        assert!(!inv.pages[0].images[0].supported);
        let reason = inv.pages[0].images[0].unsupported_reason.clone().unwrap();
        assert!(reason.contains("CCITTFaxDecode"), "{reason}");
        assert!(
            decode_page_images(&pdf, 1)
                .unwrap_err()
                .contains("CCITTFaxDecode")
        );
    }

    #[test]
    fn png_predictor_and_rgb_and_1bit_gray() {
        // 2x2 RGB, PNG Up filter on row 2 (all zeros = same as row 1).
        let row1 = [255u8, 0, 0, 0, 255, 0];
        let mut predicted = vec![0u8];
        predicted.extend_from_slice(&row1);
        predicted.push(2); // Up
        predicted.extend_from_slice(&[0; 6]);
        let rgb = zlib(&predicted);
        // 8x1 1-bit gray: 10101010 → alternating white/black.
        let bits = zlib(&[0b1010_1010]);
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 5 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im2 6 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                5,
                stream_object(
                    "/Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB \
                     /BitsPerComponent 8 /Filter /FlateDecode \
                     /DecodeParms << /Predictor 12 /Columns 2 /Colors 3 >>",
                    &rgb,
                ),
            ),
            (
                6,
                stream_object(
                    "/Subtype /Image /Width 8 /Height 1 /ColorSpace /DeviceGray \
                     /BitsPerComponent 1 /Filter /FlateDecode",
                    &bits,
                ),
            ),
        ]);
        let pnm = decode_page_images(&pdf, 1).unwrap();
        assert!(pnm[0].bytes.starts_with(b"P6\n2 2\n255\n"));
        assert_eq!(
            &pnm[0].bytes[11..],
            &[255, 0, 0, 0, 255, 0, 255, 0, 0, 0, 255, 0]
        );
        let pnm = decode_page_images(&pdf, 2).unwrap();
        assert_eq!(&pnm[0].bytes[11..], &[255, 0, 255, 0, 255, 0, 255, 0]);
    }

    #[test]
    fn object_stream_page_dicts_are_found() {
        // Page dict hidden in an ObjStm (object 3), catalog/pages plain.
        let page_dict =
            b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 4 0 R >> >> >>";
        let header = "3 0 ".to_string();
        let mut body = header.clone().into_bytes();
        body.extend_from_slice(page_dict);
        let compressed = zlib(&body);
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (
                4,
                stream_object(
                    "/Subtype /Image /Width 10 /Height 10 /ColorSpace /DeviceRGB \
                     /BitsPerComponent 8 /Filter /DCTDecode",
                    &[0xFF, 0xD8, 0xFF, 0xD9],
                ),
            ),
            (
                5,
                stream_object(
                    &format!(
                        "/Type /ObjStm /N 1 /First {} /Filter /FlateDecode",
                        header.len()
                    ),
                    &compressed,
                ),
            ),
        ]);
        let inv = inventory(&pdf).unwrap();
        assert_eq!(inv.page_count, 1);
        assert_eq!(inv.pages[0].images.len(), 1);
        assert!(decode_page_images(&pdf, 1).is_ok());
    }

    #[test]
    fn inherited_resources_and_smask_exclusion() {
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 \
                  /Resources << /XObject << /Im1 4 0 R /Mask 5 0 R >> >> >>"
                    .to_vec(),
            ),
            (3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()),
            (
                4,
                stream_object(
                    "/Subtype /Image /Width 10 /Height 10 /ColorSpace /DeviceRGB \
                     /BitsPerComponent 8 /Filter /DCTDecode /SMask 5 0 R",
                    &[0xFF, 0xD8, 0xFF, 0xD9],
                ),
            ),
            (
                5,
                stream_object(
                    "/Subtype /Image /Width 10 /Height 10 /ColorSpace /DeviceGray \
                     /BitsPerComponent 8 /Filter /FlateDecode",
                    &zlib(&[128; 100]),
                ),
            ),
        ]);
        let inv = inventory(&pdf).unwrap();
        assert_eq!(inv.pages[0].images.len(), 1, "SMask excluded");
        assert_eq!(inv.pages[0].images[0].filter, "DCTDecode");
    }

    #[test]
    fn indirect_length_and_abbreviated_keys_decode() {
        // CORE-7 confirmed shape: 2x2 RGB, /Length 6 0 R (object 6
        // is 12), abbreviated image keys.
        let data: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9];
        let mut image =
            b"<< /Subtype /Image /W 2 /H 2 /CS /RGB /BPC 8 /Length 6 0 R >>\nstream\n".to_vec();
        image.extend_from_slice(&data);
        image.extend_from_slice(b"\nendstream");
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 4 0 R>> >> >>"
                    .to_vec(),
            ),
            (4, image),
            (6, b"12".to_vec()),
        ]);
        let inv = inventory(&pdf).unwrap();
        assert_eq!(
            (inv.pages[0].images[0].width, inv.pages[0].images[0].height),
            (2, 2)
        );
        let pnm = decode_page_images(&pdf, 1).unwrap();
        assert!(pnm[0].bytes.starts_with(b"P6\n2 2\n255\n"));
        assert_eq!(&pnm[0].bytes[11..], &data);
    }

    #[test]
    fn rejects_non_pdf_and_encrypted() {
        assert!(inventory(b"not a pdf").is_err());
        let pdf = make_pdf(&[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec()),
            (3, b"<< /Filter /Standard /Encrypt true >>".to_vec()),
        ]);
        assert!(inventory(&pdf).unwrap_err().contains("encrypted"));
    }
}
