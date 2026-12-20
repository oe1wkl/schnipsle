# ADR-0058: The iPhone app on TestFlight and the App Store

- Status: Accepted
- Date: 2026-12-02
- Deciders: Willi Kraml
- Related: N-02, ADR-0002, ADR-0005, ADR-0036, ADR-0046, ADR-0048, ADR-0056

## Context

ADR-0036 puts the iPhone and iPad app in the App Store, with TestFlight for the beta. ADR-0056 sets the versions (three plain numbers, 0.9.x for the betas) and leaves the iPhone's build number to the iOS packaging. The first Mac beta, 0.9.0, is out. The iPhone app builds and runs on the owner's devices with development signing only.

Some facts bear on how it reaches testers and the store:

- **Build numbers.** App Store Connect identifies an upload by its version (`CFBundleShortVersionString`) and its build number (`CFBundleVersion`). Each upload of a version needs a new build number, and the build number may have at most three numbers. Tauri's `--build-number` appends a fourth one to the version (`0.9.0.N`), which is too many. `bundle.iOS.bundleVersion` sets the build number alone.
- **Privacy manifest.** The App Store refuses an app without a `PrivacyInfo.xcprivacy` that states a reason for each API on Apple's list it uses. The app uses three of them:
  - file timestamps, to detect a note changed elsewhere (format.md §10) and to skip unchanged files (ADR-0046);
  - the system's uptime clock (Rust's `Instant`);
  - `UserDefaults` (the vault-access plugin).
- **Export compliance.** Without `ITSAppUsesNonExemptEncryption` in `Info.plist`, App Store Connect asks about encryption for every build before testers get it. The iPhone app makes no network connection: it has no updater (ADR-0036), and iCloud Drive syncs outside the app.
- **Signing.** A build for the App Store is signed with an Apple Distribution certificate and an App Store provisioning profile. The profile must include the app's iCloud container (ADR-0048). Xcode can make both itself ("automatic signing"), but in CI only with an API key of the Admin role. The key the Mac release uses (ADR-0056) has the Developer role. That role may upload builds: the first upload, 0.9.1, used it. Should that change, a key with the App Manager role replaces it.
- **Tauri merges `src-tauri/Info.plist` into both apps.** The Notes import's explanation (`NSAppleEventsUsageDescription`, ADR-0019) is meant for the Mac only, but it ends up in the iPhone app too.
- **The store needs more than a build:** an App Store Connect record, a privacy policy URL, the privacy answers, screenshots for the iPhone and the iPad, and a description.

## Decision

**The release tag that makes the Mac release also uploads the iPhone app to App Store Connect. Its build number is the release job's run number. Signing is manual, with an Apple Distribution certificate and an App Store profile kept as secrets. The app declares no tracking and no collected data, and has no export-compliance question.**

1. **Upload on the tag.** `.github/workflows/release.yml` gets a second job, `iphone`, next to the Mac job, started by the same tag `vX.Y.Z` on `main`. The job does not depend on the Mac job. It:
   - checks the tag against the version, as the Mac job does;
   - builds the app for the App Store (`--export-method app-store-connect`);
   - checks the version, the build number, the privacy manifest, the Apple Distribution signature and the production iCloud container;
   - has `altool` validate the app, then uploads it.

   Nothing reaches testers until the owner hands the build to a TestFlight group, and nothing reaches the store until the owner submits it for review. Both happen in App Store Connect.
2. **Version and build number.** The version is the tag's version, as on the Mac. The build number (`CFBundleVersion`) is the release workflow's run number (`GITHUB_RUN_NUMBER`), set with `bundle.iOS.bundleVersion`. It only grows, and a tag made again after a failed run gets a new number. Local builds keep the version as the build number, as before.
3. **Signing.** Manual. The owner makes an Apple Distribution certificate and an App Store provisioning profile for `cc.kraml.schnipsle` with its iCloud container. They go into the environment `release` as `IOS_CERTIFICATE` (`.p12` in base64), `IOS_CERTIFICATE_PASSWORD` and `IOS_MOBILE_PROVISION` (the profile in base64), which Tauri reads. The App Store Connect API key from ADR-0056 does the upload.
4. **Privacy manifest.** `src-tauri/gen/apple/schnipsle_iOS/PrivacyInfo.xcprivacy`, part of the app's resources. It says:
   - no tracking, no tracking domains and no collected data;
   - file timestamps with reasons C617.1 (the app's own and its iCloud container) and 3B52.1 (a folder the user picked);
   - system boot time with 35F9.1;
   - user defaults with CA92.1.

   A new use of an API on Apple's list adds its reason here.
5. **Export compliance.** `ITSAppUsesNonExemptEncryption` is `false` in `src-tauri/Info.ios.plist`. This changes if the iPhone app ever opens a network connection of its own.
6. **Mac-only `Info.plist` keys** move to `src-tauri/Info.macos.plist`. `bundle.macOS.infoPlist` names that file, so Tauri no longer adds it to the iPhone app. The committed `src-tauri/gen/apple/schnipsle_iOS/Info.plist` holds what a build writes into it, so a build leaves the checkout unchanged.
7. **The iPhone and the iPad** are both supported (ADR-0002, ADR-0036). The store gets screenshots of both, taken in the simulator with the built-in manual's notes (invented text only).
8. **Store texts and policy.** The privacy policy is `docs/privacy.md`, linked from App Store Connect as it shows on GitHub. The support URL is the project's issues page. Drafts of the listing and the review notes are in `docs/app-store.md`. The privacy answers are "Data Not Collected".

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Upload: by the release job on the tag (chosen) | Mac and iPhone get the same commit and version; built the same way every time; no Xcode steps by hand | A TestFlight build needs a tag, so a Mac beta too |
| Upload: Xcode on the owner's Mac (Archive, Distribute) | No secrets for the iPhone in CI | Each upload by hand; what was built depends on the owner's Mac and Xcode |
| Upload: fastlane | Many store tasks in one tool | A Ruby toolchain to keep; more than this needs |
| Build number: the run number (chosen) | Grows by itself; a tag made again gets a new one | Gaps in the numbers; the number says nothing by itself |
| Build number: the version itself | Readable | A version can be uploaded only once, so a failed upload needs a new version |
| Build number: Tauri's `--build-number` | Built in | Gives four numbers (`0.9.0.N`), which App Store Connect refuses |
| Signing: a manual profile (chosen) | Works with the Developer key; the owner sees what is made | The certificate and profile expire each year and are renewed by hand |
| Signing: automatic in CI | Nothing to renew by hand | Needs an API key with the Admin role in CI |
| The Notes text: a macOS-only plist (chosen) | Each app gets only its own keys | A file name differs from Tauri's default |
| The Notes text: left in the iPhone app | No change | A permission text for a feature the iPhone does not have; noted as a task in the roadmap |

## Consequences

- Positive:
  - A release is still one tag. The Mac draft and the TestFlight build come from the same commit.
  - Testers and the store get the same signed build, and the job checks it before uploading.
  - No export-compliance question for each build. The privacy manifest and answers match the app: nothing is collected.
- Negative:
  - Three more secrets, and a certificate and a profile to renew every year. The job fails when they expire.
  - A TestFlight build needs a tag, and so a Mac release. Betas are frequent enough for this.
  - The privacy manifest is kept by hand. A new API on Apple's list needs a reason, or the upload is refused.
  - `docs/dev-setup.md` and the Mac's `Info.plist` name change. Tauri's default file name no longer applies to the Mac.
- Follow-up work:
  - `docs/dev-setup.md` §11: the owner's setup (App ID, certificate, profile, App Store Connect record, secrets) and the steps of each TestFlight and App Store release.
  - The owner makes the store record, the privacy answers and the screenshots. The API key's Developer role was enough for the first upload.
  - CI runs clippy for iOS too, so the iPhone-only code is checked on every pull request.

## Amendments

- 2026-12-20, with the share extension (ADR-0064 rule 9):
  - Rule 3: the extension has a bundle ID of its own, `cc.kraml.schnipsle.share`, so the owner makes a second App Store profile for it, kept as `IOS_SHARE_MOBILE_PROVISION`. The app's profile must have the app group `group.cc.kraml.schnipsle`, too. The Tauri CLI signs only the app's target, so `scripts/ios-share-signing.mjs` sets the extension's signing before the build. The job fails at once if the secret is missing.
  - Rule 2: the same script gives the extension the app's build number, as the App Store wants both the same. The version is in the extension's `Info.plist` too, and `scripts/check-version.mjs` compares it.
