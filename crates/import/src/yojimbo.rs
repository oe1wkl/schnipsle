// SPDX-License-Identifier: Apache-2.0
//! The Yojimbo adapter (ADR-0067, format.md §12.1): reads a copy of a
//! Yojimbo 4.7 library's Core Data store and makes one note per item.
//!
//! The store, `Database.bbyojimbostorage/Contents/Database/Database.sqlite`
//! with its WAL, is copied to a temporary folder and opened read-only, so a
//! running Yojimbo is not disturbed (rule 1). Only the data model
//! [`MODEL`] is read (rule 2). Each item's file is a row of `ZBLOB`: a first
//! byte `01` with the bytes after it, or `02` with the name of a file in
//! `.Database_SUPPORT/_EXTERNAL_DATA/`, which is read in place.
//!
//! What only macOS can do, reading a note's archived text and making a PDF
//! of a web archive, comes through [`Helpers`].

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use schnipsle_core::attachments::link_text;
use schnipsle_core::stamp::rfc3339_utc;
use serde::{Deserialize, Serialize};

use crate::html;
use crate::note::{AttachmentData, Batch, ImportedAttachment, ImportedNote, Notice, Source};
use crate::pipeline::ImportError;
use crate::prepare::folder_tag;

/// The only data model read: Yojimbo 4.7's (ADR-0067 rule 2).
pub const MODEL: &str = "YojimboData-v7";

/// The library inside Yojimbo's folder (`~/Yojimbo`).
pub const LIBRARY: &str = "Database.bbyojimbostorage";

/// The store's folder inside the library.
const DATABASE: &str = "Contents/Database";

/// The store's files: the database, its WAL and the WAL's index.
const STORE_FILES: [&str; 3] = [
    "Database.sqlite",
    "Database.sqlite-wal",
    "Database.sqlite-shm",
];

/// Files too large for the database, beside it.
const EXTERNAL: &str = ".Database_SUPPORT/_EXTERNAL_DATA";

/// Core Data's dates count seconds from 2001-01-01, this many seconds after
/// the Unix epoch.
const CORE_DATA_EPOCH: f64 = 978_307_200.0;

/// The tables and columns read; a store without them is refused.
const COLUMNS: &[(&str, &[&str])] = &[
    ("Z_METADATA", &["Z_PLIST"]),
    ("Z_PRIMARYKEY", &["Z_ENT", "Z_NAME"]),
    (
        "ZITEM",
        &[
            "Z_PK",
            "Z_ENT",
            "ZUUID",
            "ZNAME",
            "ZCOMMENTS",
            "ZDATECREATED",
            "ZDATEMODIFIED",
            "ZFLAGGED",
            "ZINTRASH",
            "ZENCRYPTED",
            "ZLABEL",
            "ZBLOB",
            "ZURLSTRING",
            "ZSOURCEURLSTRING",
            "ZIMAGETYPE",
        ],
    ),
    ("ZBLOB", &["Z_PK", "ZBYTES", "ZSTRINGREPSTORAGE"]),
    ("ZBLOBSTRINGREP", &["Z_PK", "ZSTRING"]),
    ("ZTAG", &["Z_PK", "ZNAME"]),
    ("Z_15TAGS", &["Z_15ITEMS1", "Z_25TAGS"]),
    ("ZCOLLECTION", &["Z_ENT"]),
];

/// The kinds of items to import, chosen in the dialog (ADR-0067 rule 5).
/// Serialized with camelCase names; all on by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[allow(clippy::struct_excessive_bools)] // one switch per kind, as in the dialog
pub struct Kinds {
    /// PDF archives.
    pub pdfs: bool,
    /// Images.
    pub images: bool,
    /// Notes.
    pub notes: bool,
    /// Web archives.
    pub web_archives: bool,
    /// Bookmarks.
    pub bookmarks: bool,
}

impl Default for Kinds {
    fn default() -> Self {
        Self {
            pdfs: true,
            images: true,
            notes: true,
            web_archives: true,
            bookmarks: true,
        }
    }
}

/// The choices of the dialog. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// The kinds of items to import.
    pub kinds: Kinds,
    /// The tag that tags made only of digits go below, such as `year`
    /// (`2019` → `#year/2019`), without `#`; levels separated by `/`. Empty
    /// leaves such tags out (ADR-0067 rule 8).
    pub number_prefix: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            kinds: Kinds::default(),
            number_prefix: "year".to_owned(),
        }
    }
}

/// What the adapter needs from the system.
pub trait Helpers {
    /// The HTML of a note's text, an `NSKeyedArchiver` archive of an
    /// `NSAttributedString` (ADR-0067 rule 6).
    ///
    /// # Errors
    /// If it cannot be read.
    fn note_html(&self, archive: &[u8]) -> io::Result<String>;

    /// A PDF of a Safari web archive, made with no network (rule 7): only
    /// `addresses`, those of the resources the archive holds
    /// ([`web_archive_addresses`]), may load.
    ///
    /// # Errors
    /// If none can be made.
    fn web_archive_pdf(
        &self,
        archive: &[u8],
        addresses: &[String],
        title: &str,
    ) -> io::Result<Vec<u8>>;
}

/// No helpers: notes are imported as Yojimbo's plain text, and web archives
/// without a PDF.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoHelpers;

impl Helpers for NoHelpers {
    fn note_html(&self, _archive: &[u8]) -> io::Result<String> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn web_archive_pdf(
        &self,
        _archive: &[u8],
        _addresses: &[String],
        _title: &str,
    ) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// The store's folder for `path`: Yojimbo's folder (holding [`LIBRARY`]) or
/// the library itself.
fn store_dir(path: &Path) -> PathBuf {
    let library = if path.extension().is_some_and(|e| e == "bbyojimbostorage") {
        path.to_owned()
    } else {
        path.join(LIBRARY)
    };
    library.join(DATABASE)
}

/// Reads the Yojimbo library at `path` (Yojimbo's folder, `~/Yojimbo`, or
/// `Database.bbyojimbostorage` in it) into a batch, with what is not
/// imported listed in its notices.
///
/// # Errors
/// [`ImportError::Source`] if `path` holds no library, its model is not
/// [`MODEL`], or the store cannot be read.
pub fn read(path: &Path, options: &Options, helpers: &dyn Helpers) -> Result<Batch, ImportError> {
    let dir = store_dir(path);
    if !dir.join(STORE_FILES[0]).is_file() {
        return Err(ImportError::Source(format!(
            "{} holds no Yojimbo library. Choose the Yojimbo folder in your home folder, or \
             {LIBRARY} in it.",
            path.display()
        )));
    }
    let (_copy, db) = open_copy(&dir)?;
    check_model(&db)?;
    let mut reader = Reader {
        db: &db,
        external: dir.join(EXTERNAL),
        options,
        helpers,
        notes: Vec::new(),
        notices: Vec::new(),
        skipped: BTreeMap::new(),
        no_tag: BTreeMap::new(),
    };
    reader.read().map_err(sql_error)?;
    let Reader {
        mut notes,
        mut notices,
        skipped,
        no_tag,
        ..
    } = reader;
    for (why, count) in skipped {
        notices.push(Notice::general(why.message(count)));
    }
    for (name, count) in no_tag {
        let who = if count == 1 {
            "the item it is on does".to_owned()
        } else {
            format!("the {count} items it is on do")
        };
        notices.push(Notice::general(format!(
            "The Yojimbo tag “{name}” gives no tag here, so {who} not get it."
        )));
    }
    notices.extend(not_imported(&db).map_err(sql_error)?);
    notes.sort_by(|a, b| a.created.cmp(&b.created));
    Ok(Batch {
        source: Source::Yojimbo,
        input: crate::files::display(path),
        notes,
        notices,
    })
}

#[allow(clippy::needless_pass_by_value)] // used with `map_err`
fn sql_error(e: rusqlite::Error) -> ImportError {
    ImportError::Source(format!("The Yojimbo library cannot be read: {e}"))
}

/// `n items`, or `1 item`.
fn items(n: usize) -> String {
    if n == 1 {
        "1 item".to_owned()
    } else {
        format!("{n} items")
    }
}

/// `is` for one, `are` for more.
fn are(n: usize) -> &'static str {
    if n == 1 { "is" } else { "are" }
}

/// Copies the store to a temporary folder and opens the copy read-only. A
/// copy taken while Yojimbo wrote may be torn, so it is checked, and taken
/// once more if it fails (ADR-0067 rule 1).
fn open_copy(dir: &Path) -> Result<(tempfile::TempDir, Connection), ImportError> {
    for _ in 0..2 {
        let copy = tempfile::tempdir()?;
        for name in STORE_FILES {
            let from = dir.join(name);
            if from.is_file() {
                fs::copy(&from, copy.path().join(name))?;
            }
        }
        let db = Connection::open_with_flags(
            copy.path().join(STORE_FILES[0]),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(sql_error)?;
        let check: rusqlite::Result<String> =
            db.query_row("PRAGMA quick_check", [], |row| row.get(0));
        if check.is_ok_and(|c| c == "ok") {
            return Ok((copy, db));
        }
    }
    Err(ImportError::Source(
        "The Yojimbo library changed while it was being read. Quit Yojimbo and try again."
            .to_owned(),
    ))
}

/// Refuses a store whose model is not [`MODEL`], or that lacks a table or
/// column the import reads (ADR-0067 rule 2).
fn check_model(db: &Connection) -> Result<(), ImportError> {
    let unknown = |what: String| {
        ImportError::Source(format!(
            "This Yojimbo library {what}. The import reads only libraries of Yojimbo 4.7 \
             ({MODEL}); nothing was imported."
        ))
    };
    for (table, columns) in COLUMNS {
        let mut statement = db
            .prepare("SELECT name FROM pragma_table_info(?1)")
            .map_err(sql_error)?;
        let found: Vec<String> = statement
            .query_map([table], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(sql_error)?;
        if let Some(missing) = columns.iter().find(|c| !found.iter().any(|f| f == *c)) {
            return Err(unknown(format!("has no {table}.{missing}")));
        }
    }
    let metadata: Vec<u8> = db
        .query_row("SELECT Z_PLIST FROM Z_METADATA LIMIT 1", [], |row| {
            row.get(0)
        })
        .map_err(sql_error)?;
    let models: Vec<String> = plist::Value::from_reader(io::Cursor::new(metadata))
        .ok()
        .as_ref()
        .and_then(plist::Value::as_dictionary)
        .and_then(|d| d.get("NSStoreModelVersionIdentifiers"))
        .and_then(plist::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(plist::Value::as_string)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if models != [MODEL] {
        let found = if models.is_empty() {
            "names no data model".to_owned()
        } else {
            format!("has the data model {}", models.join(", "))
        };
        return Err(unknown(found));
    }
    Ok(())
}

/// Notices for what the library has that is never imported (ADR-0067 rule
/// 10): labels in use and tag collections.
fn not_imported(db: &Connection) -> rusqlite::Result<Vec<Notice>> {
    let mut notices = Vec::new();
    let labelled: i64 = db.query_row(
        "SELECT count(*) FROM ZITEM WHERE ZLABEL > 0 AND ZINTRASH IS NOT 1",
        [],
        |row| row.get(0),
    )?;
    if labelled > 0 {
        notices.push(Notice::general(format!(
            "Yojimbo's labels are not imported; {} {} one.",
            items(usize::try_from(labelled).unwrap_or(usize::MAX)),
            if labelled == 1 { "has" } else { "have" }
        )));
    }
    let collections: i64 = db.query_row(
        "SELECT count(*) FROM ZCOLLECTION c JOIN Z_PRIMARYKEY p ON p.Z_ENT = c.Z_ENT \
         WHERE p.Z_NAME = 'TagCollection'",
        [],
        |row| row.get(0),
    )?;
    if collections > 0 {
        notices.push(Notice::general(format!(
            "Yojimbo's tag collections ({collections}) are not imported; make them again as smart \
             folders."
        )));
    }
    Ok(notices)
}

/// The kinds of Yojimbo items, by the entity names of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pdf,
    Image,
    Note,
    WebArchive,
    Bookmark,
    SerialNumber,
    Password,
    Unknown,
}

impl Kind {
    fn of(entity: &str) -> Self {
        match entity {
            "PDFArchive" => Self::Pdf,
            "ImageArchive" => Self::Image,
            "Note" => Self::Note,
            "WebArchive" => Self::WebArchive,
            "WebBookmark" => Self::Bookmark,
            "SerialNumber" => Self::SerialNumber,
            "Password" => Self::Password,
            _ => Self::Unknown,
        }
    }

    fn chosen(self, kinds: Kinds) -> bool {
        match self {
            Self::Pdf => kinds.pdfs,
            Self::Image => kinds.images,
            Self::Note => kinds.notes,
            Self::WebArchive => kinds.web_archives,
            Self::Bookmark => kinds.bookmarks,
            Self::SerialNumber | Self::Password | Self::Unknown => false,
        }
    }

    /// The kind's name in a sentence, plural.
    fn plural(self) -> &'static str {
        match self {
            Self::Pdf => "PDFs",
            Self::Image => "images",
            Self::Note => "notes",
            Self::WebArchive => "web archives",
            Self::Bookmark => "bookmarks",
            Self::SerialNumber => "serial numbers",
            Self::Password => "passwords",
            Self::Unknown => "items of other kinds",
        }
    }
}

/// Why items are not imported, counted for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Skipped {
    Trash,
    Encrypted,
    /// Serial numbers and passwords (ADR-0067 rule 5).
    Secret(KindKey),
    NotChosen(KindKey),
    Unknown,
}

/// [`Kind`] as an ordered key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct KindKey(u8);

impl KindKey {
    fn of(kind: Kind) -> Self {
        Self(kind as u8)
    }

    fn kind(self) -> Kind {
        [
            Kind::Pdf,
            Kind::Image,
            Kind::Note,
            Kind::WebArchive,
            Kind::Bookmark,
            Kind::SerialNumber,
            Kind::Password,
            Kind::Unknown,
        ]
        .get(usize::from(self.0))
        .copied()
        .unwrap_or(Kind::Unknown)
    }
}

impl Skipped {
    fn message(self, count: usize) -> String {
        let n = items(count);
        match self {
            Self::Trash => format!("{n} in Yojimbo's trash {} not imported.", are(count)),
            Self::Encrypted => format!("{n} encrypted in Yojimbo {} not imported.", are(count)),
            Self::Secret(kind) => format!(
                "Yojimbo's {} ({count}) are not imported: they do not belong in plain files \
                 synced to iCloud.",
                kind.kind().plural()
            ),
            Self::NotChosen(kind) => format!(
                "Yojimbo's {} ({count}) are not imported, as chosen.",
                kind.kind().plural()
            ),
            Self::Unknown => format!(
                "{n} of a kind the import does not know {} not imported.",
                are(count)
            ),
        }
    }
}

/// An item's file.
enum Blob {
    None,
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl Blob {
    /// The file a `ZBYTES` value names: `01` and the bytes, or `02` and a
    /// file name in `external`.
    fn of(bytes: Option<Vec<u8>>, external: &Path) -> Self {
        let Some(bytes) = bytes else {
            return Self::None;
        };
        match bytes.split_first() {
            Some((1, rest)) if !rest.is_empty() => Self::Bytes(rest.to_vec()),
            Some((2, rest)) => {
                let name: String = rest
                    .iter()
                    .take_while(|b| **b != 0)
                    .map(|b| char::from(*b))
                    .collect();
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                    Self::File(external.join(name))
                } else {
                    Self::None
                }
            }
            _ => Self::None,
        }
    }

    /// Its bytes, read if it is a file.
    fn bytes(&self) -> io::Result<Vec<u8>> {
        match self {
            Self::None => Ok(Vec::new()),
            Self::Bytes(bytes) => Ok(bytes.clone()),
            Self::File(file) => fs::read(file),
        }
    }

    /// As attachment data; `None` if there is none or its file is missing.
    fn data(self) -> Option<AttachmentData> {
        match self {
            Self::None => None,
            Self::Bytes(bytes) => Some(AttachmentData::Bytes(bytes)),
            Self::File(file) => file.is_file().then_some(AttachmentData::File(file)),
        }
    }
}

/// One row of `ZITEM` with its file and Yojimbo's text of it.
struct Item {
    pk: i64,
    kind: Kind,
    uuid: String,
    name: String,
    comments: String,
    created: Option<f64>,
    modified: Option<f64>,
    flagged: bool,
    in_trash: bool,
    encrypted: bool,
    url: String,
    image_type: String,
    blob: Option<Vec<u8>>,
    text: Option<String>,
}

struct Reader<'a> {
    db: &'a Connection,
    external: PathBuf,
    options: &'a Options,
    helpers: &'a dyn Helpers,
    notes: Vec<ImportedNote>,
    notices: Vec<Notice>,
    skipped: BTreeMap<Skipped, usize>,
    /// Yojimbo tags that give no tag, with the number of items they are on.
    no_tag: BTreeMap<String, usize>,
}

impl Reader<'_> {
    fn read(&mut self) -> rusqlite::Result<()> {
        let entities: HashMap<i64, String> = self
            .db
            .prepare("SELECT Z_ENT, Z_NAME FROM Z_PRIMARYKEY")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let tags = self.tags()?;
        let mut statement = self.db.prepare(
            "SELECT i.Z_PK, i.Z_ENT, i.ZUUID, i.ZNAME, i.ZCOMMENTS, i.ZDATECREATED, \
             i.ZDATEMODIFIED, i.ZFLAGGED, i.ZINTRASH, i.ZENCRYPTED, \
             coalesce(i.ZURLSTRING, i.ZSOURCEURLSTRING), i.ZIMAGETYPE, b.ZBYTES, s.ZSTRING \
             FROM ZITEM i LEFT JOIN ZBLOB b ON b.Z_PK = i.ZBLOB \
             LEFT JOIN ZBLOBSTRINGREP s ON s.Z_PK = b.ZSTRINGREPSTORAGE \
             ORDER BY i.ZDATECREATED, i.Z_PK",
        )?;
        let rows = statement.query_map([], |row| {
            let entity: i64 = row.get(1)?;
            Ok(Item {
                pk: row.get(0)?,
                kind: entities.get(&entity).map_or(Kind::Unknown, |e| Kind::of(e)),
                uuid: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                comments: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                created: row.get(5)?,
                modified: row.get(6)?,
                flagged: row.get::<_, Option<i64>>(7)?.unwrap_or(0) != 0,
                in_trash: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
                encrypted: row.get::<_, Option<i64>>(9)?.unwrap_or(0) != 0,
                url: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
                image_type: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
                blob: row.get(12)?,
                text: row.get(13)?,
            })
        })?;
        for item in rows {
            let item = item?;
            if let Some(why) = self.skip(&item) {
                *self.skipped.entry(why).or_default() += 1;
                continue;
            }
            let item_tags = tags.get(&item.pk).map(Vec::as_slice).unwrap_or_default();
            let note = self.note(item, item_tags);
            self.notes.push(note);
        }
        Ok(())
    }

    /// Each item's Yojimbo tags, sorted by name.
    fn tags(&self) -> rusqlite::Result<HashMap<i64, Vec<String>>> {
        let mut statement = self.db.prepare(
            "SELECT t.Z_15ITEMS1, g.ZNAME FROM Z_15TAGS t JOIN ZTAG g ON g.Z_PK = t.Z_25TAGS \
             WHERE g.ZNAME IS NOT NULL ORDER BY lower(g.ZNAME), g.ZNAME",
        )?;
        let mut tags: HashMap<i64, Vec<String>> = HashMap::new();
        for row in statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (item, name): (i64, String) = row?;
            tags.entry(item).or_default().push(name);
        }
        Ok(tags)
    }

    fn skip(&self, item: &Item) -> Option<Skipped> {
        if item.in_trash {
            Some(Skipped::Trash)
        } else if item.encrypted {
            Some(Skipped::Encrypted)
        } else if matches!(item.kind, Kind::SerialNumber | Kind::Password) {
            Some(Skipped::Secret(KindKey::of(item.kind)))
        } else if item.kind == Kind::Unknown {
            Some(Skipped::Unknown)
        } else if !item.kind.chosen(self.options.kinds) {
            Some(Skipped::NotChosen(KindKey::of(item.kind)))
        } else {
            None
        }
    }

    /// The tag levels of a Yojimbo tag (ADR-0067 rule 8): itself, or below
    /// the prefix if it is made only of digits; `None` if it gives no tag.
    fn levels(&self, name: &str) -> Option<Vec<String>> {
        let levels = if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) {
            let prefix: Vec<String> = self
                .options
                .number_prefix
                .trim_start_matches('#')
                .split('/')
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            if prefix.is_empty() {
                return None;
            }
            prefix.into_iter().chain([name.to_owned()]).collect()
        } else {
            vec![name.to_owned()]
        };
        folder_tag(&levels).map(|_| levels)
    }

    fn note(&mut self, item: Item, tags: &[String]) -> ImportedNote {
        let mut problems = Vec::new();
        let mut parts = Vec::new();
        if !item.name.trim().is_empty() {
            parts.push(format!("# {}", item.name.trim()));
        }
        if !item.url.trim().is_empty() {
            parts.push(url_line(item.url.trim()));
        }
        if !item.comments.trim().is_empty() {
            parts.push(item.comments.trim_end().to_owned());
        }
        let mut attachments = Vec::new();
        let blob = Blob::of(item.blob.clone(), &self.external);
        if let Blob::File(file) = &blob
            && !file.is_file()
        {
            problems.push(format!(
                "Its file {} is missing from the Yojimbo library; it is imported without it.",
                file.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        let base = file_base(&item.name);
        match item.kind {
            Kind::Pdf | Kind::Image => {
                let ext = if item.kind == Kind::Pdf {
                    Some("pdf")
                } else {
                    image_extension(&item.image_type, &blob)
                };
                match (ext, blob.data()) {
                    (Some(ext), Some(data)) => {
                        let file_name = with_extension(&base, ext);
                        parts.push(file_line(&file_name, attachments.len(), true));
                        attachments.push(attachment(
                            &file_name,
                            attachments.len(),
                            data,
                            item.text,
                        ));
                    }
                    (None, Some(_)) => {
                        problems.push("Its picture is of a kind the import does not know; it is imported without it.".to_owned());
                    }
                    _ => {}
                }
            }
            Kind::WebArchive => self.web_archive(
                &item,
                blob,
                &base,
                &mut parts,
                &mut attachments,
                &mut problems,
            ),
            Kind::Note => {
                let text =
                    self.note_text(&blob, item.text.as_deref(), &mut attachments, &mut problems);
                if !text.trim().is_empty() {
                    parts.push(text.trim_end().to_owned());
                }
            }
            Kind::Bookmark | Kind::SerialNumber | Kind::Password | Kind::Unknown => {}
        }
        let mut tag_levels = Vec::new();
        for name in tags {
            match self.levels(name) {
                Some(levels) => tag_levels.push(levels),
                None => *self.no_tag.entry(name.clone()).or_default() += 1,
            }
        }
        if item.flagged {
            tag_levels.push(vec!["flagged".to_owned()]);
        }
        let source_id = if item.uuid.is_empty() {
            format!("item:{}", item.pk)
        } else {
            item.uuid.clone()
        };
        for problem in problems {
            self.notices.push(Notice {
                source_id: Some(source_id.clone()),
                title: Some(item.name.clone()),
                message: problem,
            });
        }
        let mut body = parts.join("\n\n");
        body.push('\n');
        ImportedNote {
            source_id,
            title: item.name.trim().to_owned(),
            body,
            created: item.created.and_then(date),
            modified: item.modified.or(item.created).and_then(date),
            tag_levels,
            attachments,
            ..ImportedNote::default()
        }
    }

    /// A web archive's parts (ADR-0067 rule 7): a PDF made from it, shown,
    /// and the archive itself, linked.
    fn web_archive(
        &self,
        item: &Item,
        blob: Blob,
        base: &str,
        parts: &mut Vec<String>,
        attachments: &mut Vec<ImportedAttachment>,
        problems: &mut Vec<String>,
    ) {
        let bytes = match blob.bytes() {
            Ok(bytes) if !bytes.is_empty() => bytes,
            Ok(_) => {
                if !matches!(blob, Blob::File(_)) {
                    problems.push(
                        "Its web archive is empty in Yojimbo; it is imported without it."
                            .to_owned(),
                    );
                }
                return;
            }
            Err(_) => return, // reported as missing
        };
        let Some(addresses) = web_archive_addresses(&bytes) else {
            problems.push(
                "Its web archive cannot be read; it is kept, but no PDF is made of it.".to_owned(),
            );
            let file_name = with_extension(base, "webarchive");
            parts.push(file_line(&file_name, attachments.len(), false));
            let n = attachments.len();
            let data = blob.data().unwrap_or(AttachmentData::Bytes(bytes));
            attachments.push(attachment(&file_name, n, data, None));
            return;
        };
        match self
            .helpers
            .web_archive_pdf(&bytes, &addresses, item.name.trim())
        {
            Ok(pdf) => {
                let file_name = with_extension(base, "pdf");
                parts.push(file_line(&file_name, attachments.len(), true));
                let n = attachments.len();
                attachments.push(attachment(
                    &file_name,
                    n,
                    AttachmentData::Bytes(pdf),
                    item.text.clone(),
                ));
            }
            Err(e) => problems.push(format!(
                "No PDF could be made of its web archive ({e}); the note has the web archive alone."
            )),
        }
        let file_name = with_extension(base, "webarchive");
        parts.push(file_line(&file_name, attachments.len(), false));
        let n = attachments.len();
        let data = blob.data().unwrap_or(AttachmentData::Bytes(bytes));
        attachments.push(attachment(&file_name, n, data, None));
    }

    /// A note's text in Markdown (ADR-0067 rule 6), with the pictures its
    /// HTML embeds; Yojimbo's plain text if the archive cannot be read.
    fn note_text(
        &self,
        blob: &Blob,
        plain: Option<&str>,
        attachments: &mut Vec<ImportedAttachment>,
        problems: &mut Vec<String>,
    ) -> String {
        let html = blob
            .bytes()
            .ok()
            .filter(|b| !b.is_empty())
            .map(|archive| self.helpers.note_html(&archive));
        match html {
            Some(Ok(html)) => {
                let converted = html::convert(&html);
                attachments.extend(converted.attachments);
                problems.extend(converted.problems);
                converted.markdown
            }
            _ => {
                if let Some(text) = plain.filter(|t| !t.trim().is_empty()) {
                    problems.push(
                        "Its formatting could not be read; it is imported as plain text."
                            .to_owned(),
                    );
                    text.to_owned()
                } else {
                    problems.push("Its text could not be read.".to_owned());
                    String::new()
                }
            }
        }
    }
}

/// The addresses of the resources a Safari web archive holds: its main
/// page's first, then its other resources, then those of its frames, each
/// once. `None` if it is not a web archive.
#[must_use]
pub fn web_archive_addresses(archive: &[u8]) -> Option<Vec<String>> {
    fn collect(archive: &plist::Dictionary, out: &mut Vec<String>) -> Option<()> {
        let main = archive.get("WebMainResource")?.as_dictionary()?;
        let resources = std::iter::once(main).chain(
            archive
                .get("WebSubresources")
                .and_then(plist::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(plist::Value::as_dictionary),
        );
        for resource in resources {
            if let Some(url) = resource
                .get("WebResourceURL")
                .and_then(plist::Value::as_string)
                && !out.iter().any(|u| u == url)
            {
                out.push(url.to_owned());
            }
        }
        for frame in archive
            .get("WebSubframeArchives")
            .and_then(plist::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(plist::Value::as_dictionary)
        {
            let _ = collect(frame, out);
        }
        Some(())
    }
    let value = plist::Value::from_reader(io::Cursor::new(archive)).ok()?;
    let mut out = Vec::new();
    collect(value.as_dictionary()?, &mut out)?;
    Some(out)
}

/// A Core Data date as RFC 3339; `None` if it is not a date.
fn date(seconds: f64) -> Option<String> {
    let ms = (seconds + CORE_DATA_EPOCH) * 1000.0;
    if (0.0..1.0e15).contains(&ms) {
        // In range, as checked: a time between 1970 and the year 33658.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some(rfc3339_utc(ms.round() as u64))
    } else {
        None
    }
}

/// A URL on a line of its own, as a link when it looks like one.
fn url_line(url: &str) -> String {
    if url.contains("://") && !url.contains(char::is_whitespace) && !url.contains(['<', '>']) {
        format!("<{url}>")
    } else {
        url.to_owned()
    }
}

/// The name an attachment of the item gets, without extension: the item's
/// name on one line, or "Untitled".
fn file_base(name: &str) -> String {
    let one_line: String = name
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if one_line.is_empty() {
        "Untitled".to_owned()
    } else {
        one_line
    }
}

/// `base.ext`, unless `base` ends with `.ext` already (any case).
fn with_extension(base: &str, ext: &str) -> String {
    let suffix = format!(".{ext}");
    if base.len() > suffix.len()
        && base
            .get(base.len() - suffix.len()..)
            .is_some_and(|end| end.eq_ignore_ascii_case(&suffix))
    {
        base.to_owned()
    } else {
        format!("{base}{suffix}")
    }
}

/// The link the body holds until the pipeline points it to the stored
/// attachment.
fn placeholder(n: usize, file_name: &str) -> String {
    let ext = file_name.rsplit('.').next().unwrap_or("bin");
    format!("yojimbo-file-{n}.{ext}")
}

/// The line linking attachment `n`: shown (`![…](…)`) or a plain link.
fn file_line(file_name: &str, n: usize, shown: bool) -> String {
    let bang = if shown { "!" } else { "" };
    format!(
        "{bang}[{}]({})",
        link_text(file_name),
        placeholder(n, file_name)
    )
}

fn attachment(
    file_name: &str,
    n: usize,
    data: AttachmentData,
    text: Option<String>,
) -> ImportedAttachment {
    ImportedAttachment {
        link: placeholder(n, file_name),
        file_name: file_name.to_owned(),
        data,
        text,
    }
}

/// The extension for an image, from Yojimbo's type or its first bytes.
fn image_extension(image_type: &str, blob: &Blob) -> Option<&'static str> {
    let by_type = match image_type {
        "public.jpeg" => Some("jpg"),
        "public.png" => Some("png"),
        "com.compuserve.gif" => Some("gif"),
        "public.tiff" => Some("tiff"),
        "public.heic" => Some("heic"),
        _ => None,
    };
    by_type.or_else(|| {
        let head: Vec<u8> = match blob {
            Blob::Bytes(bytes) => bytes.iter().take(8).copied().collect(),
            Blob::File(file) => {
                use std::io::Read as _;
                let mut head = [0u8; 8];
                let n = fs::File::open(file)
                    .and_then(|mut f| f.read(&mut head))
                    .ok()?;
                head[..n].to_vec()
            }
            Blob::None => return None,
        };
        if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some("jpg")
        } else if head.starts_with(b"\x89PNG") {
            Some("png")
        } else if head.starts_with(b"GIF8") {
            Some("gif")
        } else if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
            Some("tiff")
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_count_from_2001() {
        assert_eq!(date(0.0).as_deref(), Some("2001-01-01T00:00:00Z"));
        assert_eq!(date(788_918_400.5).as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(date(f64::NAN), None);
        assert_eq!(date(-1.0e10), None);
    }

    #[test]
    fn blobs_are_in_the_row_or_beside_the_store() {
        let dir = Path::new("/lib/_EXTERNAL_DATA");
        assert!(matches!(Blob::of(None, dir), Blob::None));
        assert!(matches!(Blob::of(Some(vec![1]), dir), Blob::None));
        assert!(matches!(Blob::of(Some(vec![1, 9, 8]), dir), Blob::Bytes(b) if b == [9, 8]));
        let mut external = vec![2];
        external.extend_from_slice(b"0A1B-2C\0");
        assert!(matches!(Blob::of(Some(external), dir), Blob::File(f) if f == dir.join("0A1B-2C")));
        assert!(matches!(
            Blob::of(Some(b"\x02../x\0".to_vec()), dir),
            Blob::None
        ));
        assert!(matches!(Blob::of(Some(vec![7, 1]), dir), Blob::None));
    }

    #[test]
    fn names_of_attachments() {
        assert_eq!(with_extension("Scan", "pdf"), "Scan.pdf");
        assert_eq!(with_extension("Scan.PDF", "pdf"), "Scan.PDF");
        assert_eq!(with_extension(".pdf", "pdf"), ".pdf.pdf");
        assert_eq!(file_base("  a\tb "), "a b");
        assert_eq!(file_base(" "), "Untitled");
        assert_eq!(
            file_line("a [1].pdf", 0, true),
            "![a \\[1\\].pdf](yojimbo-file-0.pdf)"
        );
        assert_eq!(url_line("https://x.org/a b"), "https://x.org/a b");
        assert_eq!(url_line("https://x.org/a"), "<https://x.org/a>");
    }

    #[test]
    fn number_tags_go_below_the_prefix() {
        let db = Connection::open_in_memory().unwrap();
        let mut options = Options::default();
        let reader = |options: &Options| -> Vec<Option<Vec<String>>> {
            let reader = Reader {
                db: &db,
                external: PathBuf::new(),
                options,
                helpers: &NoHelpers,
                notes: Vec::new(),
                notices: Vec::new(),
                skipped: BTreeMap::new(),
                no_tag: BTreeMap::new(),
            };
            ["2019", "Ham Radio", "ver#", "#"]
                .iter()
                .map(|t| reader.levels(t))
                .collect()
        };
        let s = |v: &[&str]| Some(v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(
            reader(&options),
            [s(&["year", "2019"]), s(&["Ham Radio"]), s(&["ver#"]), None]
        );
        options.number_prefix = "#dates/year".to_owned();
        assert_eq!(reader(&options)[0], s(&["dates", "year", "2019"]));
        options.number_prefix = String::new();
        assert_eq!(reader(&options)[0], None);
    }
}
