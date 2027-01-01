// SPDX-License-Identifier: Apache-2.0
//! Pages of attached PDFs as pictures, for the formats that cannot hold the
//! pages themselves (ADR-0071 rules 5 and 6), drawn as for the note
//! (ADR-0062). Without a renderer, on other platforms, nothing is drawn.

use schnipsle_core::vault::Vault;

/// The width a page is drawn at, in pixels: 230 per inch for an A4 page over
/// the width of the text, sharp enough to read and to print.
const WIDTH: usize = 1600;

/// A page as a picture.
pub(crate) struct Drawn {
    pub bytes: Vec<u8>,
    pub media_type: &'static str,
    pub extension: &'static str,
}

/// Why nothing can be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotDrawn {
    /// The PDF needs a password.
    Password,
    /// It is damaged, or this platform draws no PDFs.
    Other,
}

/// How many pages the PDF has that `link` in the note at `note_path` leads to.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn page_count(vault: &Vault, note_path: &str, link: &str) -> Result<usize, NotDrawn> {
    let info = vault
        .with_linked_file(note_path, link, |path| Ok(schnipsle_apple::pdf_info(path)?))
        .map_err(|_| NotDrawn::Other)?;
    if info.locked {
        return Err(NotDrawn::Password);
    }
    if info.pages.is_empty() {
        return Err(NotDrawn::Other);
    }
    Ok(info.pages.len())
}

/// Page `index` of that PDF, counted from 0.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn page(vault: &Vault, note_path: &str, link: &str, index: usize) -> Option<Drawn> {
    let page = vault
        .with_linked_file(note_path, link, |path| {
            Ok(schnipsle_apple::pdf_page(path, index, WIDTH)?)
        })
        .ok()?;
    Some(Drawn {
        media_type: page.kind.media_type(),
        extension: match page.kind {
            schnipsle_apple::PageKind::Png => "png",
            schnipsle_apple::PageKind::Jpeg => "jpg",
        },
        bytes: page.bytes,
    })
}

/// The text of each page of that PDF, empty for a scan; nothing if it cannot
/// be read.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn texts(vault: &Vault, note_path: &str, link: &str) -> Vec<String> {
    vault
        .with_linked_file(note_path, link, |path| Ok(schnipsle_apple::pdf_text(path)?))
        .unwrap_or_default()
}

/// No renderer here.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(crate) fn page_count(_vault: &Vault, _note_path: &str, _link: &str) -> Result<usize, NotDrawn> {
    let _ = (NotDrawn::Password, WIDTH);
    Err(NotDrawn::Other)
}

/// No renderer here.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(crate) fn page(_vault: &Vault, _note_path: &str, _link: &str, _index: usize) -> Option<Drawn> {
    None
}

/// No renderer here.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(crate) fn texts(_vault: &Vault, _note_path: &str, _link: &str) -> Vec<String> {
    Vec::new()
}
