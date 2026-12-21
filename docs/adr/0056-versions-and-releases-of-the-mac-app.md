# ADR-0056: Versions and releases of the Mac app

- Status: Accepted
- Date: 2026-11-30
- Deciders: Willi Kraml
- Related: N-05, N-07, ADR-0036, ADR-0039, ADR-0045, ADR-0054

## Context

ADR-0036 decides how the Mac app is installed and updated: a DMG signed with Developer ID, notarized by a release job in CI, attached to a GitHub release, and Tauri's updater with a manifest next to it. It leaves open what the versions are, what starts a release, and which credentials the job uses.

Some facts bear on this:

- The updater installs a version only if it is higher than the one installed, compared as semantic versions. A beta tester on the Mac gets fixes through the updater only if each beta has a higher version.
- The App Store and TestFlight accept only one to three plain numbers as an iPhone app's version (`CFBundleShortVersionString`); a suffix such as `-beta.1` is refused.
- The updater reads its manifest from a fixed address. GitHub serves the files of the newest published release that is not marked as a pre-release at `releases/latest/download/<file>`. A draft is not served there.
- Notarization needs Apple credentials in CI: either an Apple ID with an app-specific password, or an App Store Connect API key. The same API key can later upload iPhone builds to TestFlight.
- The roadmap's macOS packaging item says "version 1.0.0 everywhere", written before betas on the Mac were thought through.

## Decision

**Versions are plain numbers, the betas 0.9.x and the release 1.0.0; a version tag starts a release job that makes a draft GitHub release, which the owner publishes; notarization uses an App Store Connect API key.**

1. **Versions.** Every version is three plain numbers (`MAJOR.MINOR.PATCH`), with no pre-release suffix, on the Mac and the iPhone alike. The betas are 0.9.0, 0.9.1, …; the first release is 1.0.0. The version is the same in `Cargo.toml` (workspace), `package.json` and `tauri.conf.json`, and a CI check fails when they differ. The iPhone's build number is settled with the iOS packaging.
2. **What starts a release.** Pushing a tag `vX.Y.Z` on a commit of `main` starts the release job. It fails if `X.Y.Z` is not the version in the files.
3. **The release job** runs on a Mac in CI, for Apple silicon (ADR-0045). It:
   - builds the app with the hardened runtime and the Apple Events entitlement, signed with the Developer ID Application certificate;
   - makes the DMG, signs it, has the app and the DMG notarized and staples them;
   - signs the update archive with the update key (ADR-0036) and writes the manifest `latest.json`, with the version's section of `CHANGELOG.md` as its notes;
   - makes a **draft** GitHub release named after the tag, with the DMG, the update archive and its signature, `latest.json` and `third-party-licences.html` (ADR-0054), and the same notes.
4. **The owner publishes.** The draft is checked (the DMG installed and opened), then published as a normal release, betas included; it is never marked as a pre-release, or the updater would not see it. Only then do installed apps learn of it. A release found faulty after publishing is followed by a fixed version, never replaced under the same number.
5. **Credentials.** The job's secrets are kept in a GitHub environment `release` that only tags `v*` may use:
   - the Developer ID Application certificate as a `.p12` file and its password;
   - an App Store Connect API key (the `.p8` file, its key ID and the issuer ID), used by `notarytool`;
   - the update key and its password.

   The team ID is not secret and is written in the workflow. The owner keeps a copy of the certificate and the update key outside GitHub; they are never in the repository.
6. **Release notes.** `CHANGELOG.md` gets a section for each version, betas included, made from "Unreleased" before the tag. The app's update dialog shows these notes (ADR-0036).
7. **The roadmap.** The macOS packaging step sets 0.9.0; "version 1.0.0 everywhere" moves to the Release step.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Versions: 0.9.x for betas, then 1.0.0 (chosen) | The updater brings each beta; plain numbers work on the Mac and in TestFlight | 1.0.0 is set only at the release; the roadmap's wording changes |
| Versions: 1.0.0 now | As the roadmap says | Betas cannot be updated through the updater; testers download each one by hand |
| Versions: 1.0.0-beta.N on the Mac | Says "beta" in the number | Refused by the App Store; the Mac and the iPhone would number differently |
| Start: a tag makes a draft release (chosen) | The tag is the record of what was released; nothing reaches users before the owner checks the draft | A draft to publish by hand each time |
| Start: a manual run in GitHub Actions | Started with a click, version typed in | The job tags itself, so a typo makes a wrong tag; less clear what was built from what |
| Start: a tag publishes at once | No manual step | A faulty build reaches every installed app before anyone tried it |
| Notarizing: App Store Connect API key (chosen) | Not tied to the owner's Apple ID password; can be revoked on its own; serves TestFlight later | One more key to make |
| Notarizing: Apple ID with an app-specific password | Quick to set up | Tied to the owner's personal account |

## Consequences

- Positive:
  - Every beta tester on the Mac gets fixes through the updater, as users will after 1.0.
  - A release is a tag and a click; signing, notarizing and the update files are always made the same way.
  - The licence page goes next to the download (ADR-0054) without extra work.
- Negative:
  - The version is set in three files; the CI check keeps them equal.
  - A beta is a normal GitHub release, so the latest release may be a 0.9.x until 1.0.0.
  - Secrets in CI: a stolen update key could sign a harmful update. The environment limits them to tags, which only the owner can push.
- Follow-up work:
  - The packaging settings: version 0.9.0, the entitlements, the DMG and the update archive, the update key's public half in `tauri.conf.json`.
  - The release workflow and a "Releasing" section in `docs/dev-setup.md`: making the certificate, the API key and the update key, setting the secrets, tagging, checking and publishing.
  - The roadmap's macOS packaging and Release items.

## Amendments

- 2026-12-20, with the Mac's share extension (ADR-0064 rule 9): the release job imports the Developer ID certificate into a keychain of its own before the build (rule 3), instead of handing it to Tauri, as `scripts/mac-share.sh` signs the extension with it, too. The app gets the entitlement for the app group `F44LJ6Y4F9.cc.kraml.schnipsle`. The job checks the extension's version, signature, sandbox and group.
