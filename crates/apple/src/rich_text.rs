// SPDX-License-Identifier: Apache-2.0
//! Text kept as an archived `NSAttributedString`, as Yojimbo keeps its notes,
//! written out as HTML (ADR-0067 rule 6).

use std::ffi::CStr;
use std::io;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_app_kit::{
    NSAttributedStringDocumentFormats as _, NSCharacterEncodingDocumentAttribute,
    NSDocumentTypeDocumentAttribute, NSHTMLTextDocumentType,
};
use objc2_foundation::{
    NSAttributedString, NSData, NSDictionary, NSError, NSKeyedUnarchiver, NSNumber, NSRange, NSSet,
    NSString,
};

/// The classes an archived text may hold: the string, its attributes and
/// their values. Anything else, such as an attachment, is refused, so
/// decoding never makes objects of other classes.
const CLASSES: [&CStr; 21] = [
    c"NSAttributedString",
    c"NSMutableAttributedString",
    c"NSString",
    c"NSMutableString",
    c"NSDictionary",
    c"NSMutableDictionary",
    c"NSArray",
    c"NSMutableArray",
    c"NSData",
    c"NSMutableData",
    c"NSNumber",
    c"NSFont",
    c"NSFontDescriptor",
    c"NSColor",
    c"NSColorSpace",
    c"NSParagraphStyle",
    c"NSMutableParagraphStyle",
    c"NSTextTab",
    c"NSTextList",
    c"NSURL",
    c"NSShadow",
];

/// `NSUTF8StringEncoding`.
const UTF8: usize = 4;

fn failed(error: &NSError) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        error.localizedDescription().to_string(),
    )
}

/// The HTML of the `NSAttributedString` that `archive`, an `NSKeyedArchiver`
/// archive, holds, as `AppKit` writes it: links, lists, emphasis and fonts.
/// Decoded securely, with only the classes of text and its attributes.
///
/// # Errors
/// [`io::ErrorKind::InvalidData`] if `archive` holds no text of those
/// classes, or no HTML can be made of it.
pub fn html_of_archived_text(archive: &[u8]) -> io::Result<String> {
    let classes: Vec<&AnyClass> = CLASSES.iter().filter_map(|n| AnyClass::get(n)).collect();
    let classes = NSSet::from_slice(&classes);
    let data = NSData::with_bytes(archive);
    // SAFETY: the set holds only classes, and decoding is secure: it makes
    // objects of these classes alone, and checks the root object's class.
    let object =
        unsafe { NSKeyedUnarchiver::unarchivedObjectOfClasses_fromData_error(&classes, &data) }
            .map_err(|e| failed(&e))?;
    let text: Retained<NSAttributedString> = object
        .downcast()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the archive holds no text"))?;
    let utf8 = NSNumber::new_usize(UTF8);
    // SAFETY: the system's constants.
    let (key_type, key_encoding, html) = unsafe {
        (
            NSDocumentTypeDocumentAttribute,
            NSCharacterEncodingDocumentAttribute,
            NSHTMLTextDocumentType,
        )
    };
    let html: &AnyObject = html.as_ref();
    let utf8: &AnyObject = utf8.as_ref();
    let attributes: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_slices(&[key_type, key_encoding], &[html, utf8]);
    let range = NSRange::new(0, text.length());
    // SAFETY: the range is the whole text, and the attributes have the
    // types `AppKit` documents for these keys.
    let written = unsafe { text.dataFromRange_documentAttributes_error(range, &attributes) }
        .map_err(|e| failed(&e))?;
    String::from_utf8(written.to_vec())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the HTML is not UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::AnyThread as _;
    use objc2_foundation::NSKeyedArchiver;

    #[test]
    fn archived_text_becomes_html() {
        let text = NSAttributedString::initWithString(
            NSAttributedString::alloc(),
            &NSString::from_str("Coax & solder"),
        );
        // SAFETY: an attributed string supports secure coding.
        let archive = unsafe {
            NSKeyedArchiver::archivedDataWithRootObject_requiringSecureCoding_error(&text, true)
        }
        .unwrap();
        let html = html_of_archived_text(&archive.to_vec()).unwrap();
        assert!(html.contains("Coax &amp; solder"), "{html}");
        assert!(html_of_archived_text(b"not an archive").is_err());
        let number = NSNumber::new_usize(3);
        // SAFETY: a number supports secure coding.
        let archive = unsafe {
            NSKeyedArchiver::archivedDataWithRootObject_requiringSecureCoding_error(&number, true)
        }
        .unwrap();
        assert!(html_of_archived_text(&archive.to_vec()).is_err());
    }
}
