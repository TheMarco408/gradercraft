//! Formula sheets: a teacher's own PDF printed at the end of an assignment.
//!
//! An uploaded sheet is kept as a course asset exactly as it is, under a name
//! made from its contents, like question pictures. The answer key names it
//! (`formula_sheet: assets/....pdf`), so course copies, a duplicated
//! assignment and next term's course all bring it along.

use crate::assignment_pdf::TemplateError;
use crate::course::{Course, asset_url};
use crate::pdf::{self, PdfError, generate::extra_pages::formula_pages};
use serde::Serialize;

pub const MAX_FORMULA_SHEET_BYTES: usize = 20 * 1024 * 1024;
/// Every student's paper gets these pages, so a whole book added by mistake
/// is refused.
pub const MAX_FORMULA_SHEET_PAGES: usize = 10;
/// What is said about a file over the size limit.
pub const FORMULA_SHEET_TOO_LARGE: &str = "A formula sheet can be at most 20 MB.";

const UNREADABLE: &str = "Can't open this file as a PDF. Save it as a PDF again and add that one.";

/// The contract's `UploadedFormulaSheet`: the path the answer key refers to,
/// the address that shows it and how many pages it adds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UploadedFormulaSheet {
    pub src: String,
    pub url: String,
    pub pages: usize,
}

/// Check the PDF `bytes` (uploaded as `filename`) and keep it in the course.
/// Refused with a message for the teacher: another kind of file, one that
/// does not open or needs a password, and one with no or too many pages.
pub fn add_formula_sheet(
    course: &Course,
    bytes: &[u8],
    filename: &str,
) -> Result<UploadedFormulaSheet, TemplateError> {
    let refuse = |message: &str| Err(TemplateError::Invalid(message.to_string()));
    let is_pdf = filename
        .rsplit_once('.')
        .is_some_and(|(_, suffix)| suffix.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return refuse("A formula sheet must be a PDF. Save the file as a PDF and add that one.");
    }
    if bytes.len() > MAX_FORMULA_SHEET_BYTES {
        return refuse(FORMULA_SHEET_TOO_LARGE);
    }
    let pages = match pdf::page_count(bytes) {
        Ok(pages) => pages,
        Err(PdfError::Encrypted) => {
            return refuse("This PDF is password protected. Remove the password and add it again.");
        }
        Err(_) => return refuse(UNREADABLE),
    };
    if pages == 0 {
        return refuse("This file has no pages.");
    }
    if pages > MAX_FORMULA_SHEET_PAGES {
        return refuse(&format!(
            "This PDF has {pages} pages. A formula sheet can have at most {MAX_FORMULA_SHEET_PAGES}."
        ));
    }
    // Placed on pages the way printing does it, so a file that cannot be
    // printed is refused now and not when the assignment is made.
    if formula_pages(filename, bytes.to_vec(), 612.0, 792.0).is_err() {
        return refuse(UNREADABLE);
    }
    let src = crate::template::add_asset(course, bytes, "pdf")?;
    let url = asset_url(Some(&src)).unwrap_or_default();
    Ok(UploadedFormulaSheet { src, url, pages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::generate::{TemplateSpec, generate_template_pdf};

    /// A PDF of `pages` pages: page 1 and its extra pages.
    fn sheet(pages: u32) -> Vec<u8> {
        let spec = TemplateSpec {
            extra_pages: pages - 1,
            ..TemplateSpec::letter("Formulas")
        };
        generate_template_pdf(&[], &spec).unwrap().pdf
    }

    #[test]
    fn a_sheet_is_kept_as_it_is_and_others_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let course = Course::create(&folder.path().join("course"), Some("t")).unwrap();
        let two = sheet(2);
        let kept = add_formula_sheet(&course, &two, "Formulas.PDF").unwrap();
        assert_eq!(kept.pages, 2);
        let path = crate::styles::asset_path(&course, &kept.src).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), two);

        let refused = |bytes: &[u8], name: &str| {
            add_formula_sheet(&course, bytes, name)
                .unwrap_err()
                .to_string()
        };
        assert!(refused(&two, "formulas.docx").contains("must be a PDF"));
        assert_eq!(refused(b"%PDF-1.7 not really", "f.pdf"), UNREADABLE);
        assert!(refused(&sheet(11), "f.pdf").contains("11 pages"));
        let large = vec![0; MAX_FORMULA_SHEET_BYTES + 1];
        assert_eq!(refused(&large, "f.pdf"), FORMULA_SHEET_TOO_LARGE);
    }
}
