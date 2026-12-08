// SPDX-License-Identifier: Apache-2.0
//! The manifest of a Schnipsle archive (format.md §13.2, ADR-0061).
//!
//! An archive is a vault in a zip file; `.notesapp/archive.yaml` says where its
//! notes come from and what was chosen. Only `format`, `created` and `vault.id`
//! are required; the rest is for display. The exporter (`schnipsle-export`)
//! writes it with [`Manifest::to_yaml`], the importer reads it with
//! [`Manifest::parse`].

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use yaml_rust2::{Yaml, YamlLoader};

use crate::flat_yaml;
use crate::stamp::is_ulid;

/// The manifest, relative to the vault root of an unpacked archive (§13.1).
pub const ARCHIVE_FILE: &str = ".notesapp/archive.yaml";

/// The highest `format` of an archive this version writes and reads (§13.2).
pub const ARCHIVE_FORMAT: u32 = 1;

/// What an archive holds (§13.2 `chosen`). Named in kebab case, in the
/// manifest as for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Chosen {
    /// The whole vault: a backup.
    Vault,
    /// One note, or the notes of a list that is none of the others.
    Notes,
    /// The notes of a tag folder.
    Tag,
    /// The notes of a smart folder.
    SmartFolder,
    /// The notes a search found.
    Search,
}

impl Chosen {
    /// The name in the manifest.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vault => "vault",
            Self::Notes => "notes",
            Self::Tag => "tag",
            Self::SmartFolder => "smart-folder",
            Self::Search => "search",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [
            Self::Vault,
            Self::Notes,
            Self::Tag,
            Self::SmartFolder,
            Self::Search,
        ]
        .into_iter()
        .find(|chosen| chosen.as_str() == name)
    }
}

/// `.notesapp/archive.yaml` (format.md §13.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// The archive's format; one greater than [`ARCHIVE_FORMAT`] is not imported.
    pub format: u32,
    /// When the archive was written, RFC 3339.
    pub created: String,
    /// What wrote it, e.g. `Schnipsle 0.9.3`.
    pub app: Option<String>,
    /// The `id` of the vault the notes come from.
    pub vault_id: String,
    /// The name of that vault.
    pub vault_name: Option<String>,
    /// What was chosen; `None` if the manifest names nothing this version knows.
    pub chosen: Option<Chosen>,
    /// The tag (without `#`), smart folder or search chosen.
    pub name: Option<String>,
    /// Whether the archive holds the history of its notes.
    pub history: Option<bool>,
    /// Whether it holds the vault's trash.
    pub trash: Option<bool>,
    /// The number of notes in its `notes/`.
    pub notes: Option<u64>,
}

/// Why a manifest is not one an archive can be imported with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// Not YAML, or not a map: not an archive (§13.2 rule 2).
    NotYaml(String),
    /// A required key is missing or not valid: not an archive (§13.2 rule 2).
    Missing(&'static str),
    /// Written by a newer version of the app (§13.2 rule 3).
    NewerFormat(u32),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotYaml(why) => write!(f, "its manifest is not readable: {why}"),
            Self::Missing(key) => write!(f, "its manifest has no valid `{key}`"),
            Self::NewerFormat(format) => write!(
                f,
                "it was written in archive format {format}, which this version of Schnipsle \
                 does not know yet; update Schnipsle to import it"
            ),
        }
    }
}

impl std::error::Error for ManifestError {}

impl Manifest {
    /// Reads a manifest. Unknown keys are ignored (§13.2 rule 4).
    ///
    /// # Errors
    /// [`ManifestError`] if it is not a manifest (§13.2 rule 2) or one of a
    /// newer format (rule 3).
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let docs =
            YamlLoader::load_from_str(text).map_err(|e| ManifestError::NotYaml(e.to_string()))?;
        let Some(doc @ Yaml::Hash(_)) = docs.into_iter().next() else {
            return Err(ManifestError::NotYaml("not a map".to_owned()));
        };
        let format = doc["format"]
            .as_i64()
            .and_then(|f| u32::try_from(f).ok())
            .filter(|&f| f >= 1)
            .ok_or(ManifestError::Missing("format"))?;
        let created = scalar(&doc["created"])
            .filter(|c| !c.is_empty())
            .ok_or(ManifestError::Missing("created"))?;
        let vault = &doc["vault"];
        let vault_id = scalar(&vault["id"])
            .filter(|id| is_ulid(id))
            .ok_or(ManifestError::Missing("vault.id"))?;
        if format > ARCHIVE_FORMAT {
            return Err(ManifestError::NewerFormat(format));
        }
        let text = |value: &Yaml| scalar(value).filter(|s| !s.is_empty());
        Ok(Self {
            format,
            created,
            app: text(&doc["app"]),
            vault_id,
            vault_name: text(&vault["name"]),
            chosen: scalar(&doc["chosen"]).and_then(|c| Chosen::from_name(&c)),
            name: text(&doc["name"]),
            history: doc["history"].as_bool(),
            trash: doc["trash"].as_bool(),
            notes: doc["notes"].as_i64().and_then(|n| u64::try_from(n).ok()),
        })
    }

    /// The manifest as written into an archive, keys in the order of §13.2.
    #[must_use]
    pub fn to_yaml(&self) -> String {
        let mut yaml = format!(
            "format: {}\ncreated: {}\n",
            self.format,
            plain_or_quoted(&self.created)
        );
        if let Some(app) = &self.app {
            let _ = writeln!(yaml, "app: {}", plain_or_quoted(app));
        }
        let _ = writeln!(yaml, "vault:\n  id: {}", self.vault_id);
        if let Some(name) = &self.vault_name {
            let _ = writeln!(yaml, "  name: {}", plain_or_quoted(name));
        }
        if let Some(chosen) = self.chosen {
            let _ = writeln!(yaml, "chosen: {}", chosen.as_str());
        }
        if let Some(name) = &self.name {
            let _ = writeln!(yaml, "name: {}", plain_or_quoted(name));
        }
        if let Some(history) = self.history {
            let _ = writeln!(yaml, "history: {history}");
        }
        if let Some(trash) = self.trash {
            let _ = writeln!(yaml, "trash: {trash}");
        }
        if let Some(notes) = self.notes {
            let _ = writeln!(yaml, "notes: {notes}");
        }
        yaml
    }
}

/// A scalar as text: a string, or a number or date YAML read as one.
fn scalar(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(n) => Some(n.to_string()),
        _ => None,
    }
}

/// `text` as a YAML value: plain if it reads back as the same string, as most
/// names do, else double-quoted.
fn plain_or_quoted(text: &str) -> String {
    let plain = !text.is_empty()
        && !text.contains(['\n', '\r', '\t'])
        && YamlLoader::load_from_str(&format!("v: {text}"))
            .ok()
            .and_then(|docs| docs.into_iter().next())
            .is_some_and(|doc| doc["v"].as_str() == Some(text));
    if plain {
        text.to_owned()
    } else {
        flat_yaml::quote(text)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn fixture(name: &str) -> String {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/format/13-archive/manifest");
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn a_complete_manifest_is_read_and_written_back_as_it_was() {
        for name in ["whole-vault.yaml", "tag.yaml"] {
            let text = fixture(name);
            let manifest = Manifest::parse(&text).unwrap();
            assert_eq!(manifest.to_yaml(), text, "{name}");
        }
        let tag = Manifest::parse(&fixture("tag.yaml")).unwrap();
        assert_eq!(
            tag,
            Manifest {
                format: 1,
                created: "2026-12-08T10:15:00+01:00".to_owned(),
                app: Some("Schnipsle 0.9.3".to_owned()),
                vault_id: "01KC0SRC0000000000000000V1".to_owned(),
                vault_name: Some("Field Notes".to_owned()),
                chosen: Some(Chosen::Tag),
                name: Some("radio/qrp".to_owned()),
                history: Some(false),
                trash: Some(false),
                notes: Some(3),
            }
        );
    }

    #[test]
    fn only_three_keys_are_required_and_unknown_ones_are_ignored() {
        let minimal = Manifest::parse(&fixture("minimal.yaml")).unwrap();
        assert_eq!(minimal.vault_id, "01KC0SRC0000000000000000V1");
        assert_eq!(minimal.created, "2026-12-08T10:15:00+01:00");
        assert_eq!(
            (minimal.app, minimal.chosen, minimal.history, minimal.notes),
            (None, None, None, None)
        );
    }

    #[test]
    fn what_is_not_a_manifest_is_refused() {
        assert_eq!(
            Manifest::parse(&fixture("no-vault-id.yaml")),
            Err(ManifestError::Missing("vault.id"))
        );
        assert_eq!(
            Manifest::parse(&fixture("newer-format.yaml")),
            Err(ManifestError::NewerFormat(2))
        );
        assert!(matches!(
            Manifest::parse("- a list"),
            Err(ManifestError::NotYaml(_))
        ));
        assert!(matches!(
            Manifest::parse("format: [1"),
            Err(ManifestError::NotYaml(_))
        ));
        assert_eq!(
            Manifest::parse("created: x\nvault:\n  id: 01KC0SRC0000000000000000V1\n"),
            Err(ManifestError::Missing("format"))
        );
        assert_eq!(
            Manifest::parse("format: 1\nvault:\n  id: 01KC0SRC0000000000000000V1\n"),
            Err(ManifestError::Missing("created"))
        );
        // A newer format is named only for a manifest that is one otherwise.
        assert_eq!(
            Manifest::parse("format: 2\ncreated: x\n"),
            Err(ManifestError::Missing("vault.id"))
        );
    }

    #[test]
    fn names_yaml_would_read_otherwise_are_quoted() {
        let manifest = Manifest {
            format: ARCHIVE_FORMAT,
            created: "2026-12-08T09:15:00Z".to_owned(),
            app: None,
            vault_id: "01KC0SRC0000000000000000V1".to_owned(),
            vault_name: Some("Notes: \"mine\"".to_owned()),
            chosen: Some(Chosen::SmartFolder),
            name: Some("2026".to_owned()),
            history: Some(true),
            trash: None,
            notes: Some(0),
        };
        let yaml = manifest.to_yaml();
        assert_eq!(
            yaml,
            "format: 1\ncreated: 2026-12-08T09:15:00Z\nvault:\n  id: 01KC0SRC0000000000000000V1\n  \
             name: \"Notes: \\\"mine\\\"\"\nchosen: smart-folder\nname: \"2026\"\nhistory: true\n\
             notes: 0\n"
        );
        assert_eq!(Manifest::parse(&yaml).unwrap(), manifest);
        for odd in [
            "#radio", "yes", "null", "- x", " lead", "a # b", "1.5", "~", "[x]",
        ] {
            let quoted = Manifest {
                name: Some(odd.to_owned()),
                ..manifest.clone()
            };
            let back = Manifest::parse(&quoted.to_yaml()).unwrap();
            assert_eq!(back.name.as_deref(), Some(odd), "{odd}");
        }
    }

    #[test]
    fn chosen_is_named_alike_for_the_ui() {
        let names = serde_json::to_string(&[Chosen::Vault, Chosen::SmartFolder]).unwrap();
        assert_eq!(names, r#"["vault","smart-folder"]"#);
        let chosen: Chosen = serde_json::from_str(r#""search""#).unwrap();
        assert_eq!(chosen, Chosen::Search);
    }
}
