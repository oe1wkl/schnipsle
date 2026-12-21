// SPDX-License-Identifier: Apache-2.0
//! The folder an app shares with its extensions (ADR-0064 rule 9).

use std::path::PathBuf;

use objc2_foundation::{NSFileManager, NSString};

/// The folder of the app group `id`, such as `group.cc.kraml.schnipsle`;
/// `None` if the app was signed without it. The folder need not exist yet.
#[must_use]
pub fn group_folder(id: &str) -> Option<PathBuf> {
    // The Mac names a folder for any group. Opening one that is not the
    // app's own makes macOS ask the user, so a build without the group, as
    // `pnpm tauri dev` makes, must leave it alone.
    #[cfg(target_os = "macos")]
    if !has_group(id) {
        return None;
    }
    NSFileManager::defaultManager()
        .containerURLForSecurityApplicationGroupIdentifier(&NSString::from_str(id))
        .and_then(|url| url.path())
        .map(|path| PathBuf::from(path.to_string()))
}

/// Whether this process was signed with the app group `id`.
#[cfg(target_os = "macos")]
fn has_group(id: &str) -> bool {
    use objc2_core_foundation::{CFArray, CFString};
    use objc2_security::SecTask;

    // SAFETY: no allocator means the default one.
    let Some(task) = (unsafe { SecTask::from_self(None) }) else {
        return false;
    };
    let key = CFString::from_static_str("com.apple.security.application-groups");
    // SAFETY: `task` is valid, and a null `error` asks for no error.
    let groups = unsafe { task.value_for_entitlement(&key, std::ptr::null_mut()) };
    let Some(groups) = groups.and_then(|value| value.downcast::<CFArray>().ok()) else {
        return false;
    };
    // SAFETY: the system takes this entitlement only as a list of strings.
    let groups = unsafe { groups.cast_unchecked::<CFString>() };
    groups.iter().any(|group| group.to_string() == id)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_process_without_the_group_gets_no_folder() {
        assert_eq!(group_folder("F44LJ6Y4F9.cc.kraml.schnipsle"), None);
    }
}
