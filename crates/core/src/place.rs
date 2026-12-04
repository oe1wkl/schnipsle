// SPDX-License-Identifier: Apache-2.0
//! Where a vault is, in the words of the Files app on the iPhone and iPad.
//!
//! A vault's path there is a long container path that means nothing to the
//! user and, in the Simulator, holds the Mac's account name. The app shows
//! the place as Files does instead: "iCloud Drive › Schnipsle › Schnipsle",
//! "On My iPhone › Schnipsle › Schnipsle". A folder of another app or another
//! file provider (Dropbox, a server) shows by its name only, as its place in
//! Files cannot be told from the path.
//!
//! [`place_of`] only reads the path; the UI words the [`Root`] in its own
//! language and says "iPhone" or "iPad".

use std::path::{Component, Path};

use serde::Serialize;

/// The top of a place in Files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Root {
    /// iCloud Drive.
    #[serde(rename = "iCloudDrive")]
    ICloudDrive,
    /// "On My iPhone" or "On My iPad".
    #[serde(rename = "onDevice")]
    OnDevice,
}

/// A vault's place: its [`Root`], if known, and the folders down to the
/// vault's own folder, which is last. Without a root, only the vault's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    /// iCloud Drive or the device; `None` where the path does not tell.
    pub root: Option<Root>,
    /// Folder names from the root down to the vault's folder, as Files shows them.
    pub folders: Vec<String>,
}

/// The app's own folders, which Files shows under the app's name.
#[derive(Debug, Clone, Copy)]
pub struct AppFolders<'a> {
    /// The app's Documents folder on the device ("On My iPhone › name").
    pub documents: &'a Path,
    /// The name of the app's iCloud container in `Library/Mobile Documents`,
    /// e.g. `iCloud~cc~kraml~schnipsle`; its `Documents` is "iCloud Drive › name".
    pub container: &'a str,
    /// The app's name, as Files shows both.
    pub name: &'a str,
}

/// iCloud Drive's own folder in `Library/Mobile Documents`.
const ICLOUD_DRIVE: &str = "com~apple~CloudDocs";

/// Where the vault at `path` is, as Files would say it.
#[must_use]
pub fn place_of(path: &Path, app: &AppFolders<'_>) -> Place {
    let parts = names(path);
    let documents = names(app.documents);
    if !documents.is_empty() && parts.starts_with(&documents) {
        return Place {
            root: Some(Root::OnDevice),
            folders: under_app(app.name, &parts[documents.len()..]),
        };
    }
    let cloud = parts
        .windows(2)
        .position(|w| w[0] == "Library" && w[1] == "Mobile Documents")
        .map(|i| &parts[i + 2..]);
    match cloud {
        Some([drive, rest @ ..]) if drive == ICLOUD_DRIVE => Place {
            root: Some(Root::ICloudDrive),
            folders: rest.to_vec(),
        },
        Some([container, docs, rest @ ..]) if container == app.container && docs == "Documents" => {
            Place {
                root: Some(Root::ICloudDrive),
                folders: under_app(app.name, rest),
            }
        }
        _ => Place {
            root: None,
            folders: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .into_iter()
                .collect(),
        },
    }
}

fn under_app(name: &str, rest: &[String]) -> Vec<String> {
    std::iter::once(name.to_owned())
        .chain(rest.iter().cloned())
        .collect()
}

/// The folder names of `path`, without a leading `/private`: iOS reports the
/// same folder with and without it (`/var` links to `/private/var`).
fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if names.first().is_some_and(|n| n == "private") {
        names.remove(0);
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENTS: &str = "/var/mobile/Containers/Data/Application/0A1B-2C3D/Documents";
    const SIMULATOR: &str = "/Users/someone/Library/Developer/CoreSimulator/Devices/ABCD/data";

    fn app(documents: &str) -> AppFolders<'_> {
        AppFolders {
            documents: Path::new(documents),
            container: "iCloud~cc~kraml~schnipsle",
            name: "Schnipsle",
        }
    }

    fn place(root: Option<Root>, folders: &[&str]) -> Place {
        Place {
            root,
            folders: folders.iter().map(|&f| f.to_owned()).collect(),
        }
    }

    #[test]
    fn default_vault_in_icloud() {
        let path = Path::new(
            "/private/var/mobile/Library/Mobile Documents/iCloud~cc~kraml~schnipsle/Documents/Schnipsle",
        );
        assert_eq!(
            place_of(path, &app(DOCUMENTS)),
            place(Some(Root::ICloudDrive), &["Schnipsle", "Schnipsle"])
        );
    }

    #[test]
    fn default_vault_on_the_device() {
        let path = Path::new(DOCUMENTS).join("Schnipsle");
        assert_eq!(
            place_of(&path, &app(DOCUMENTS)),
            place(Some(Root::OnDevice), &["Schnipsle", "Schnipsle"])
        );
    }

    #[test]
    fn with_and_without_private() {
        let picked = format!("/private{DOCUMENTS}/Notes/Vault");
        assert_eq!(
            place_of(Path::new(&picked), &app(DOCUMENTS)),
            place(Some(Root::OnDevice), &["Schnipsle", "Notes", "Vault"])
        );
        let documents = format!("/private{DOCUMENTS}");
        let path = Path::new(DOCUMENTS).join("Vault");
        assert_eq!(
            place_of(&path, &app(&documents)),
            place(Some(Root::OnDevice), &["Schnipsle", "Vault"])
        );
    }

    #[test]
    fn documents_folder_itself() {
        assert_eq!(
            place_of(Path::new(DOCUMENTS), &app(DOCUMENTS)),
            place(Some(Root::OnDevice), &["Schnipsle"])
        );
    }

    #[test]
    fn simulator_paths_hide_the_mac_account() {
        let documents = format!("{SIMULATOR}/Containers/Data/Application/EF01/Documents");
        let local = format!("{documents}/Schnipsle");
        assert_eq!(
            place_of(Path::new(&local), &app(&documents)),
            place(Some(Root::OnDevice), &["Schnipsle", "Schnipsle"])
        );
        let cloud = format!(
            "{SIMULATOR}/Library/Mobile Documents/iCloud~cc~kraml~schnipsle/Documents/Schnipsle 1"
        );
        assert_eq!(
            place_of(Path::new(&cloud), &app(&documents)),
            place(Some(Root::ICloudDrive), &["Schnipsle", "Schnipsle 1"])
        );
    }

    #[test]
    fn folder_in_icloud_drive() {
        let path = Path::new(
            "/private/var/mobile/Library/Mobile Documents/com~apple~CloudDocs/Texte/Vault",
        );
        assert_eq!(
            place_of(path, &app(DOCUMENTS)),
            place(Some(Root::ICloudDrive), &["Texte", "Vault"])
        );
        let top = Path::new("/var/mobile/Library/Mobile Documents/com~apple~CloudDocs");
        assert_eq!(
            place_of(top, &app(DOCUMENTS)),
            place(Some(Root::ICloudDrive), &[])
        );
    }

    #[test]
    fn other_places_show_the_folder_name() {
        for path in [
            // Another app's iCloud folder, whose name in Files is not known.
            "/var/mobile/Library/Mobile Documents/iCloud~com~example~app/Documents/Vault",
            // Another file provider.
            "/private/var/mobile/Containers/Shared/AppGroup/1234/File Provider Storage/x/Vault",
            // Another app's folder on the device.
            "/var/mobile/Containers/Data/Application/9999/Documents/Vault",
            // The app's container outside Documents.
            "/var/mobile/Library/Mobile Documents/iCloud~cc~kraml~schnipsle/Vault",
        ] {
            assert_eq!(
                place_of(Path::new(path), &app(DOCUMENTS)),
                place(None, &["Vault"]),
                "{path}"
            );
        }
        assert_eq!(place_of(Path::new("/"), &app(DOCUMENTS)), place(None, &[]));
    }
}
