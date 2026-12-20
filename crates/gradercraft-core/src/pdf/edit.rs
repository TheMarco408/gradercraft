//! Structural PDF edits with `lopdf`: split, merge, crop, rotate
//! and page geometry. Every function takes PDF bytes and returns new bytes
//! (or plain numbers); `lopdf` types never leave this file.
//!
//! Conventions:
//! - Pages are numbered from 0, as in [`super::PdfDocument`].
//! - Rectangles are in PDF points (1/72 inch) in PDF user space: the origin
//!   is the page's **bottom-left** corner and y grows upwards. (To convert
//!   a rectangle measured from the top-left:
//!   `bottom = page_height - y_of_its_lower_edge`.)
//! - An out-of-range page is refused with [`PdfError::NoPage`].

use std::ops::Range;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};

use super::PdfError;

/// A rectangle in PDF points, bottom-left origin: `left < right` and
/// `bottom < top`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfRect {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

impl PdfRect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.top - self.bottom
    }

    fn intersect(&self, other: &PdfRect) -> PdfRect {
        PdfRect {
            left: self.left.max(other.left),
            bottom: self.bottom.max(other.bottom),
            right: self.right.min(other.right),
            top: self.top.min(other.top),
        }
    }

    fn is_empty(&self) -> bool {
        !(self.width() > 0.0 && self.height() > 0.0)
    }
}

/// A page's boxes and rotation, read without rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    pub media_box: PdfRect,
    /// The crop box, or the media box when the page has none. Always inside
    /// the media box.
    pub crop_box: PdfRect,
    /// Clockwise degrees: 0, 90, 180 or 270.
    pub rotation: u32,
}

impl PageGeometry {
    /// The size the page is shown at, in points: the crop box, with width
    /// and height swapped for a quarter turn.
    pub fn shown_size(&self) -> (f64, f64) {
        let (w, h) = (self.crop_box.width(), self.crop_box.height());
        if self.rotation % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        }
    }
}

fn damaged(e: impl std::fmt::Display) -> PdfError {
    PdfError::Damaged(e.to_string())
}

pub(super) fn load(bytes: &[u8]) -> Result<Document, PdfError> {
    let doc = Document::load_mem(bytes).map_err(|_| PdfError::Invalid)?;
    if doc.is_encrypted() {
        return Err(PdfError::Encrypted);
    }
    if doc.get_pages().is_empty() {
        return Err(PdfError::Invalid);
    }
    Ok(doc)
}

pub(super) fn save(mut doc: Document) -> Result<Vec<u8>, PdfError> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(damaged)?;
    Ok(out)
}

fn number(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

/// Follow references until a direct object.
fn resolve<'a>(doc: &'a Document, mut o: &'a Object) -> Option<&'a Object> {
    for _ in 0..16 {
        match o {
            Object::Reference(id) => o = doc.get_object(*id).ok()?,
            _ => return Some(o),
        }
    }
    None
}

/// A page attribute, looked up through the `/Parent` chain (PDF "inheritable"
/// attributes: MediaBox, CropBox, Rotate, Resources).
fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    for _ in 0..64 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(v) = dict.get(key) {
            return Some(v.clone());
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn rect_of(doc: &Document, o: &Object) -> Option<PdfRect> {
    let items = resolve(doc, o)?.as_array().ok()?;
    if items.len() != 4 {
        return None;
    }
    let mut n = [0.0; 4];
    for (slot, item) in n.iter_mut().zip(items) {
        *slot = number(resolve(doc, item)?)?;
    }
    Some(PdfRect {
        left: n[0].min(n[2]),
        bottom: n[1].min(n[3]),
        right: n[0].max(n[2]),
        top: n[1].max(n[3]),
    })
}

fn rotation_of(doc: &Document, page: ObjectId) -> i64 {
    inherited(doc, page, b"Rotate")
        .and_then(|o| resolve(doc, &o).and_then(number))
        .map_or(0, |r| (r as i64).rem_euclid(360) / 90 * 90)
}

pub(super) fn geometry(doc: &Document, page: ObjectId) -> PageGeometry {
    // US Letter when a page has no usable media box, as viewers assume.
    let letter = PdfRect {
        left: 0.0,
        bottom: 0.0,
        right: 612.0,
        top: 792.0,
    };
    let media = inherited(doc, page, b"MediaBox")
        .and_then(|o| rect_of(doc, &o))
        .filter(|r| !r.is_empty())
        .unwrap_or(letter);
    let crop = inherited(doc, page, b"CropBox")
        .and_then(|o| rect_of(doc, &o))
        .map(|c| c.intersect(&media))
        .filter(|r| !r.is_empty())
        .unwrap_or(media);
    PageGeometry {
        media_box: media,
        crop_box: crop,
        rotation: rotation_of(doc, page) as u32,
    }
}

fn page_id(doc: &Document, index: usize) -> Result<ObjectId, PdfError> {
    doc.get_pages()
        .get(&(index as u32 + 1))
        .copied()
        .ok_or(PdfError::NoPage(index + 1))
}

/// How many pages the PDF has.
pub fn page_count(bytes: &[u8]) -> Result<usize, PdfError> {
    Ok(load(bytes)?.get_pages().len())
}

/// How many pages the PDF has, and whether its first `pages` pages hold any
/// text (typed, or read by a scanner), rather than only pictures of paper.
pub fn pages_and_text(bytes: &[u8], pages: usize) -> Result<(usize, bool), PdfError> {
    let doc = load(bytes)?;
    let all = doc.get_pages();
    let has_text = all.values().take(pages).any(|&id| {
        let mut forms = Vec::new();
        if let Ok((own, inherited)) = doc.get_page_resources(id) {
            let inherited = inherited.iter().filter_map(|&r| doc.get_dictionary(r).ok());
            for resources in own.into_iter().chain(inherited) {
                add_forms(&doc, resources, &mut forms);
            }
        }
        if shows_text(&doc.get_page_content(id)) {
            return true;
        }
        // Forms may hold forms: look at each one once.
        let mut seen = 0;
        while let Some(&form) = forms.get(seen) {
            seen += 1;
            let Ok(stream) = doc.get_object(form).and_then(Object::as_stream) else {
                continue;
            };
            if stream
                .get_plain_content()
                .is_ok_and(|content| shows_text(&content))
            {
                return true;
            }
            if let Some(resources) = dictionary(&doc, &stream.dict, b"Resources") {
                add_forms(&doc, resources, &mut forms);
            }
        }
        false
    });
    Ok((all.len(), has_text))
}

/// The dictionary under `key`, directly or by reference.
fn dictionary<'a>(doc: &'a Document, from: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    let (_, object) = doc.dereference(from.get(key).ok()?).ok()?;
    object.as_dict().ok()
}

fn add_forms(doc: &Document, resources: &Dictionary, forms: &mut Vec<ObjectId>) {
    let Some(objects) = dictionary(doc, resources, b"XObject") else {
        return;
    };
    for (_, object) in objects.iter() {
        let Ok(id) = object.as_reference() else {
            continue;
        };
        let is_form = doc
            .get_object(id)
            .and_then(Object::as_stream)
            .and_then(|stream| stream.dict.get(b"Subtype"))
            .and_then(Object::as_name)
            .is_ok_and(|name| name == b"Form");
        if is_form && !forms.contains(&id) {
            forms.push(id);
        }
    }
}

/// Whether page content has an operator that shows a string.
fn shows_text(content: &[u8]) -> bool {
    Content::decode(content).is_ok_and(|content| {
        content
            .operations
            .iter()
            .any(|operation| matches!(operation.operator.as_str(), "Tj" | "TJ" | "'" | "\""))
    })
}

/// Boxes and rotation of page `index`, without rendering.
pub fn page_geometry(bytes: &[u8], index: usize) -> Result<PageGeometry, PdfError> {
    let doc = load(bytes)?;
    Ok(geometry(&doc, page_id(&doc, index)?))
}

/// The size each page is shown at, in points.
pub fn shown_sizes(bytes: &[u8]) -> Result<Vec<(f64, f64)>, PdfError> {
    let doc = load(bytes)?;
    Ok(doc
        .get_pages()
        .into_values()
        .map(|id| geometry(&doc, id).shown_size())
        .collect())
}

/// A page dictionary with the inheritable attributes written into it, so it
/// can be moved under another page tree.
fn flattened_page(doc: &Document, id: ObjectId) -> Result<Dictionary, PdfError> {
    let mut dict = doc.get_dictionary(id).map_err(damaged)?.clone();
    for key in [&b"MediaBox"[..], b"CropBox", b"Rotate", b"Resources"] {
        if !dict.has(key)
            && let Some(v) = inherited(doc, id, key)
        {
            dict.set(key.to_vec(), v);
        }
    }
    dict.remove(b"Parent");
    Ok(dict)
}

/// Drop what would tie a copied page back to pages that are not kept: link
/// annotations (their targets are other pages) and annotations' `/P`.
fn detach_annotations(doc: &mut Document, page: &mut Dictionary) {
    let Some(annots) = page.get(b"Annots").ok().cloned() else {
        return;
    };
    let Some(Object::Array(items)) = resolve(doc, &annots).cloned() else {
        return;
    };
    let mut kept = Vec::new();
    for item in items {
        let Some(Object::Dictionary(d)) = resolve(doc, &item) else {
            continue;
        };
        if d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Link") {
            continue;
        }
        if let Object::Reference(id) = item
            && let Ok(Object::Dictionary(d)) = doc.get_object_mut(id)
        {
            d.remove(b"P");
        }
        kept.push(item);
    }
    if kept.is_empty() {
        page.remove(b"Annots");
    } else {
        page.set("Annots", Object::Array(kept));
    }
}

/// Make `doc`'s page tree exactly `pages`, in order, under one `/Pages`
/// node, drop the document-level structures that point at old pages
/// (bookmarks, named destinations, page labels, the structure tree), and
/// remove whatever is no longer reachable.
fn install_pages(doc: &mut Document, pages: Vec<Dictionary>) -> Result<(), PdfError> {
    let pages_id = doc
        .catalog()
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(damaged)?;
    let mut kids = Vec::new();
    for mut page in pages {
        detach_annotations(doc, &mut page);
        page.set("Parent", Object::Reference(pages_id));
        kids.push(Object::Reference(doc.add_object(page)));
    }
    let mut root = Dictionary::new();
    root.set("Type", Object::Name(b"Pages".to_vec()));
    root.set("Count", Object::Integer(kids.len() as i64));
    root.set("Kids", Object::Array(kids));
    doc.objects.insert(pages_id, Object::Dictionary(root));

    let catalog = doc.catalog_mut().map_err(damaged)?;
    for key in [
        &b"Outlines"[..],
        b"Names",
        b"Dests",
        b"OpenAction",
        b"PageLabels",
        b"StructTreeRoot",
        b"Threads",
        b"AA",
    ] {
        catalog.remove(key);
    }
    doc.prune_objects();
    Ok(())
}

/// A new PDF holding the pages `pages` (from 0) of `bytes`, in the order
/// given. A page may be listed twice. Used to cut a class scan into one PDF
/// per student.
pub fn split_pages(bytes: &[u8], pages: &[usize]) -> Result<Vec<u8>, PdfError> {
    if pages.is_empty() {
        return Err(PdfError::NothingChosen);
    }
    let mut doc = load(bytes)?;
    let mut chosen = Vec::with_capacity(pages.len());
    for &index in pages {
        chosen.push(flattened_page(&doc, page_id(&doc, index)?)?);
    }
    install_pages(&mut doc, chosen)?;
    save(doc)
}

/// Like [`split_pages`] for the consecutive pages `range` (from 0, end
/// excluded): `split_range(bytes, 2..5)` is pages 3, 4 and 5 as people count.
pub fn split_range(bytes: &[u8], range: Range<usize>) -> Result<Vec<u8>, PdfError> {
    let pages: Vec<usize> = range.collect();
    split_pages(bytes, &pages)
}

/// One PDF holding every page of each of `pdfs`, in order.
pub fn merge_pdfs(pdfs: &[&[u8]]) -> Result<Vec<u8>, PdfError> {
    if pdfs.is_empty() {
        return Err(PdfError::NothingChosen);
    }
    let mut base: Option<Document> = None;
    let mut pages = Vec::new();
    let mut next_id = 1;
    for bytes in pdfs {
        let mut doc = load(bytes)?;
        doc.renumber_objects_with(next_id);
        next_id = doc.max_id + 1;
        for id in doc.get_pages().into_values() {
            pages.push(flattened_page(&doc, id)?);
        }
        match base.as_mut() {
            None => base = Some(doc),
            Some(base) => {
                base.objects.extend(doc.objects);
                base.max_id = doc.max_id;
            }
        }
    }
    let mut merged = base.ok_or(PdfError::NothingChosen)?;
    install_pages(&mut merged, pages)?;
    save(merged)
}

/// Set page `index`'s crop box to `rect` (see the module notes for the
/// coordinate convention). The part of `rect` outside the page's media box
/// is cut off; a rectangle with nothing left is refused.
pub fn crop_page(bytes: &[u8], index: usize, rect: PdfRect) -> Result<Vec<u8>, PdfError> {
    let mut doc = load(bytes)?;
    let id = page_id(&doc, index)?;
    let media = geometry(&doc, id).media_box;
    let rect = PdfRect {
        left: rect.left.min(rect.right),
        bottom: rect.bottom.min(rect.top),
        right: rect.left.max(rect.right),
        top: rect.bottom.max(rect.top),
    }
    .intersect(&media);
    if rect.is_empty()
        || ![rect.left, rect.bottom, rect.right, rect.top]
            .iter()
            .all(|v| v.is_finite())
    {
        return Err(PdfError::BadCropBox);
    }
    let corners = [rect.left, rect.bottom, rect.right, rect.top]
        .iter()
        .map(|&v| Object::Real(v))
        .collect();
    doc.get_dictionary_mut(id)
        .map_err(damaged)?
        .set("CropBox", Object::Array(corners));
    save(doc)
}

/// Turn page `index` clockwise by `degrees` (a multiple of 90; negative
/// turns anticlockwise), added to its current rotation and kept in 0..360.
pub fn rotate_page(bytes: &[u8], index: usize, degrees: i32) -> Result<Vec<u8>, PdfError> {
    rotate_pages(bytes, &[(index, degrees)])
}

/// Turn several pages at once: each `(index, degrees)` as in [`rotate_page`].
/// Nothing is changed if any entry is refused.
pub fn rotate_pages(bytes: &[u8], turns: &[(usize, i32)]) -> Result<Vec<u8>, PdfError> {
    let mut doc = load(bytes)?;
    for &(index, degrees) in turns {
        if degrees % 90 != 0 {
            return Err(PdfError::BadRotation(degrees));
        }
        let id = page_id(&doc, index)?;
        // Two entries for one page add up, as repeated turns would.
        let total = rotation_of(&doc, id) + i64::from(degrees);
        doc.get_dictionary_mut(id)
            .map_err(damaged)?
            .set("Rotate", Object::Integer(total.rem_euclid(360)));
    }
    save(doc)
}

/// A PDF opened once to write many small PDFs from its pages: a class scan
/// cut into one PDF per student. Each gets only what its own pages use.
pub struct PageSource {
    doc: Document,
    pages: Vec<ObjectId>,
}

impl PageSource {
    pub fn open(bytes: &[u8]) -> Result<Self, PdfError> {
        let doc = load(bytes)?;
        let pages = doc.get_pages().into_values().collect();
        Ok(Self { doc, pages })
    }

    /// A new PDF of `pages`, each `(index from 0, clockwise turn)`.
    pub fn write(&self, pages: &[(usize, u32)]) -> Result<Vec<u8>, PdfError> {
        if pages.is_empty() {
            return Err(PdfError::NothingChosen);
        }
        let mut out = Document::with_version("1.7");
        let mut waiting = Vec::new();
        let mut copied = Vec::new();
        for &(index, turn) in pages {
            let id = *self.pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
            let mut page = flattened_page(&self.doc, id)?;
            let turned = rotation_of(&self.doc, id) + i64::from(turn);
            page.set("Rotate", Object::Integer(turned.rem_euclid(360)));
            references(&Object::Dictionary(page.clone()), &mut waiting);
            copied.push(page);
        }
        while let Some(id) = waiting.pop() {
            if out.objects.contains_key(&id) {
                continue;
            }
            let Ok(object) = self.doc.get_object(id) else {
                continue;
            };
            // A link or a note may point at pages that are not kept; those
            // would bring the whole scan along.
            let page = object
                .as_dict()
                .and_then(|dict| dict.get(b"Type"))
                .and_then(Object::as_name)
                .is_ok_and(|name| name == b"Page" || name == b"Pages");
            let object = if page { Object::Null } else { object.clone() };
            references(&object, &mut waiting);
            out.objects.insert(id, object);
        }
        out.max_id = self.doc.max_id;
        let tree = out.add_object(Dictionary::new());
        let mut catalog = Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(tree));
        let catalog = out.add_object(catalog);
        out.trailer.set("Root", Object::Reference(catalog));
        install_pages(&mut out, copied)?;
        out.renumber_objects();
        save(out)
    }
}

/// Every object `object` refers to directly.
fn references(object: &Object, found: &mut Vec<ObjectId>) {
    match object {
        Object::Reference(id) => found.push(*id),
        Object::Array(items) => items.iter().for_each(|item| references(item, found)),
        Object::Dictionary(dict) => dict.iter().for_each(|(_, item)| references(item, found)),
        Object::Stream(stream) => stream
            .dict
            .iter()
            .for_each(|(_, item)| references(item, found)),
        _ => {}
    }
}
