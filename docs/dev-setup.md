# Development setup (macOS)

Everything needed to build Schnipsle for macOS and iOS on an Apple-silicon or Intel Mac. Linux and Android notes follow at the end.

## 1. Before you start

- macOS with at least 40 GB free disk space (Xcode and the iOS simulator are large).
- An Apple ID. A free account is enough to run the app on your own iPhone; publishing on the App Store needs the paid Apple Developer Program.
- Keep the source tree **outside iCloud Drive** (e.g. `~/Developer/schnipsle`). iCloud syncing build folders and `.git` causes corrupted builds. Test vaults may live in iCloud.

## 2. Install Xcode (manual, once)

1. Install **Xcode** from the App Store (not only the Command Line Tools: iOS builds need full Xcode).
2. Open Xcode once, accept the licence, and install the **iOS** platform when asked (Xcode → Settings → Components).
3. In Terminal:

   ```sh
   sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
   ```

## 3. Get the code

```sh
mkdir -p ~/Developer && cd ~/Developer
git clone https://github.com/oe1wkl/schnipsle.git
cd schnipsle
```

## 4. Run the bootstrap script

```sh
scripts/bootstrap-macos.sh
```

It installs Homebrew (if missing) and everything in [`Brewfile`](../Brewfile), the pinned Rust toolchain with the Apple targets from [`rust-toolchain.toml`](../rust-toolchain.toml), the pinned Node version from [`.nvmrc`](../.nvmrc), the JavaScript dependencies and the git hooks. At the end it runs all checks. The script can be run again at any time, e.g. after the pinned versions change.

Then add the two lines it prints to `~/.zshrc` and open a new terminal.

| Tool | Version source | Purpose |
| --- | --- | --- |
| Xcode | App Store | macOS and iOS SDKs, simulator, signing |
| rustup + Rust | `rust-toolchain.toml` | Rust core and Tauri shell |
| fnm + Node.js | `.nvmrc` | UI build tooling |
| pnpm | `package.json` → `packageManager` | JavaScript dependencies |
| Tauri CLI | `package.json` (dev dependency) | `pnpm tauri …` |
| CocoaPods | Brewfile | iOS dependencies used by Tauri |
| lefthook | Brewfile, `lefthook.yml` | pre-commit and commit-message checks |
| cargo-deny | Brewfile, `deny.toml` | licence and advisory checks |
| cargo-about | Brewfile, `about.toml` | the list of third-party licences (ADR-0054); CI uses 0.9.3 |
| Pandoc, Typst | Brewfile | optional desktop exporter (ADR-0010) |
| gh | Brewfile | GitHub from the command line |

## 5. Everyday commands

| Command | What it does |
| --- | --- |
| `pnpm tauri dev` | Run the desktop app with hot reload |
| `pnpm dev`, then <http://localhost:1420/dev/editor.html> | Editor playground in a browser, with a sample note and no Tauri |
| `pnpm dev`, then <http://localhost:1420/dev/export.html> | Export dialog with a stand-in backend and a sample report (`?clean`, `?failed`, `?nothing`, `?numbered`, `?warnings`, `?nopandoc`, `?unsaved`, `?nonote`, `?ios`; `?print` as File › Print…, `?cancelprint`) |
| `pnpm dev`, then <http://localhost:1420/dev/import.html> | Import dialog with a stand-in backend and a sample report for Apple Notes, Simplenote, HTML and Markdown (`?metadata=no` starts without the Notes metadata; `?imports` shows File › Imports… with runs to undo) |
| `pnpm tauri ios dev` | Run in the iOS simulator (pick one from the list) |
| `pnpm tauri ios dev --open --host` | Build for your iPhone and open Xcode; see §6 |
| `cargo test --workspace` | Rust tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lints, as in CI |
| `cargo clippy --workspace --all-targets --target aarch64-apple-ios -- -D warnings` | The same for the iPhone's code, as in CI |
| `pnpm check` | TypeScript type check, ESLint, Prettier |
| `cargo deny check` | Dependency licences and security advisories |
| `pnpm licences` | Write `ui/public/third-party-licences.html` again; needed after every dependency change, or CI fails (`--check`, ADR-0054). In a fresh checkout run `cargo fetch --locked` first. On Dependabot's pull requests `.github/workflows/dependabot-licences.yml` does it and commits the page; approve the workflows waiting on the pull request so that CI runs on that commit. Dependabot bundles each ecosystem's updates into one pull request (Tauri apart, `.github/dependabot.yml`), so these pages rarely conflict |
| `node scripts/release-notes.mjs X.Y.Z` | Print the notes of version X.Y.Z from `CHANGELOG.md`, as the release job takes them (§10) |
| `scripts/ci-changes.sh origin/main` | Whether CI would build and test this branch: `code=false` when it changes documentation only (`docs/` except `docs/manual/`, Markdown at the top or in `.github/`). Then CI runs only `pnpm check` and the commit check, and the other jobs show as skipped |
| `scripts/make-icons.sh` | Regenerate all app icons from the SVG masters in `src-tauri/icons/source/` (macOS grid and full-bleed iOS) |
| `open 'schnipsle://new?title=Test&tags=radio'` | Try the `schnipsle://new` link (ADR-0064 rule 8). It reaches only a built app that macOS knows (run it once, or `lsregister -f` it), not `pnpm tauri dev`. In the iOS simulator: `xcrun simctl openurl booted 'schnipsle://new?title=Test&tags=radio'` |
| `scripts/mac-share.sh` | Build the Mac's share extension (ADR-0064 rule 9) into `target/mac-share`; `pnpm tauri build` runs it and puts the extension into the app. It works only in an app signed with a certificate of the team: `APPLE_SIGNING_IDENTITY="Developer ID Application: …" pnpm tauri build --debug --bundles app`. The first time, macOS asks whether `codesign` may use the key. `pnpm tauri dev` has no share extension. `pluginkit -m -v -i cc.kraml.schnipsle.share` shows which copy macOS uses |
| `/System/Library/CoreServices/pbs -update` | Make macOS read the Services of a new build at once, after it has run once (ADR-0064 rule 7); `pbs -dump` lists them. A script that calls a service with `NSPerformService` must keep its pasteboard until the app has read it, or the app gets an empty one |

## 6. iOS

The Xcode project lives in `src-tauri/gen/apple` and is committed. Its "Build Rust Code" phase loads `scripts/hook-env.sh`, because Xcode runs build scripts without your shell's PATH (see `docs/spikes/ios-vault.md`). That change lives in the project template `src-tauri/templates/ios/project.yml` (`bundle.iOS.template`), so it survives `pnpm tauri ios init`. Regenerate only when needed, from the repository root, and review the diff before committing: `ios init` writes your `DEVELOPMENT_TEAM` into `project.yml` (remove it; the team comes from `APPLE_DEVELOPMENT_TEAM`), and it drops the `UIApplicationSceneManifest` from `Info.plist`, which `src-tauri/Info.ios.plist` provides. After a Tauri CLI update, take the new CLI's template and re-apply the changes named in the comment at its top.

The project has a second target, `SchnipsleShare`: the share extension (ADR-0064 rule 9), in Swift, in `src-tauri/gen/apple/SchnipsleShare`. It shares the app group `group.cc.kraml.schnipsle` with the app. Xcode registers the group and the extension's App ID when it first signs for a device. Keep "_iOS" out of the target's name: the Tauri CLI signs the first target with it as the app. The Mac's share extension is made from the same files, without Xcode (§5, `scripts/mac-share.sh`).

One-time setup for a real iPhone:

1. Xcode → Settings → Accounts → add your Apple ID. The app uses an iCloud container (`iCloud.cc.kraml.schnipsle`, ADR-0048), which needs a paid Apple Developer Program team; with a free account, remove the iCloud keys from `src-tauri/gen/apple/schnipsle_iOS/schnipsle_iOS.entitlements` locally to build for your own devices.
2. Find your team ID: open `src-tauri/gen/apple/schnipsle.xcodeproj`, target `schnipsle_iOS` → Signing & Capabilities → choose your team; the ID then appears as `DEVELOPMENT_TEAM` in `project.pbxproj`. Put it in `~/.zshrc`, so it survives project regeneration and stays out of the repository:

   ```sh
   echo 'export APPLE_DEVELOPMENT_TEAM=<your team id>' >> ~/.zshrc
   ```

3. On the iPhone: Settings → Privacy & Security → Developer Mode → on; after the first install, trust your certificate under Settings → General → VPN & Device Management.

Running on the iPhone:

```sh
pnpm tauri ios dev --open --host
```

In Xcode, choose the phone as run destination and press ▶. Keep the Terminal command running: the phone loads the UI from the Mac over Wi-Fi (`--host`), and Xcode's build phase talks to it. Phone and Mac must be on the same network.

Troubleshooting:

| Message | Remedy |
| --- | --- |
| `Port 1420 is already in use` | An old dev server is still running: `lsof -nP -iTCP:1420 -sTCP:LISTEN`, then `kill <PID>` |
| `Signing for "schnipsle_iOS" requires a development team` | `APPLE_DEVELOPMENT_TEAM` not set in this shell (`source ~/.zshrc`) |
| App shows a blank screen | Started without `--host`, or the build is older than Tauri 2.12 (iOS 27 needs the UIScene life cycle) |
| Xcode build failed, no details | Xcode → Report navigator (⌘9) → latest build; the red line names the cause |
| `Xcode Simulator SDK 27.2 is not installed` | The simulator runtime of Xcode's SDK is missing: Xcode → Settings → Components → iOS 27.2 Simulator. Then `pnpm tauri ios build --debug --target aarch64-sim` makes `src-tauri/gen/apple/build/arm64-sim/Schnipsle.app` for the simulator, without a dev server. Plain `xcodebuild` cannot build the project, as its Rust phase needs the Tauri CLI running |
| The app freezes or ends when it opens the camera or another protected part of the iPhone | The text saying why is missing from `src-tauri/Info.ios.plist` (`NSCameraUsageDescription` and the like). iOS ends such an app; with Xcode attached it only stands still, and Xcode's console names the key. The simulator does not check this for the camera |
| The page loads anew each time the app comes back to the front on the iPhone | Only with the dev server: iOS cuts its connection while the app is in the background, and Vite then reloads the page. What the page did not keep is gone. To try the app as users get it, `pnpm tauri ios build --debug --open` and run it from Xcode: the pages are then in the app |
| New Note from Clipboard finds nothing in the simulator | The simulator's paste service cannot show the "Allow Paste" question (an entitlement error in its log), so iOS refuses text copied elsewhere. Copy inside Schnipsle to try it, or allow pasting for Schnipsle in the simulator's Settings → Apps |

Minimum iOS version: 16 (ADR-0002).

`Info.plist` keys: `src-tauri/Info.ios.plist` goes into the iPhone app, `src-tauri/Info.macos.plist` into the Mac app (ADR-0058). Do not add a `src-tauri/Info.plist`: Tauri would merge it into both. The build writes the iPhone keys into `src-tauri/gen/apple/schnipsle_iOS/Info.plist`, which is committed with them, so a build leaves no change behind.

## 7. Commit conventions

- [Conventional Commits](https://www.conventionalcommits.org/) subjects: `feat(core): …`, `fix(ui): …`, `docs(adr): …`.
- Every commit is signed off: `git commit -s` (Developer Certificate of Origin, see [CONTRIBUTING.md](../CONTRIBUTING.md)).
- The commit-message hook checks both.
- The hooks load [`scripts/hook-env.sh`](../scripts/hook-env.sh) first, so they also work from Git apps (VS Code, Fork, Tower) that do not read `~/.zshrc`.

## 8. Linux (desirable platform)

Install the WebView and build dependencies (Debian/Ubuntu):

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Then install rustup, Node (per `.nvmrc`) and pnpm, and run `pnpm install && pnpm tauri dev`. The Rust core crates need none of the WebView libraries.

## 9. Android (later)

Android Studio, the NDK and a JDK are only needed once Android work starts; see the [Tauri prerequisites](https://v2.tauri.app/guides/prerequisites/).

## 10. Releasing the Mac app

A tag `vX.Y.Z` on `main` starts [`.github/workflows/release.yml`](../.github/workflows/release.yml). It builds the app for Apple silicon and signs it with Developer ID, has the app and the DMG notarized and stapled, and signs the update archive. It then makes a **draft** GitHub release. Nothing reaches users until the owner publishes that draft (ADR-0056). The same tag uploads the iPhone app to TestFlight (§11).

### 10.1 Once: certificates, keys and secrets

These are the owner's tasks. Keep a copy of every key outside GitHub, and never commit one.

1. **Developer ID Application certificate.** Only the account holder can make it, at <https://developer.apple.com/account/resources/certificates> (Xcode may show the holder as Admin only). Install it in the login keychain. Then export it with its private key as a `.p12` file with a password, from Keychain Access (in German, "Schlüsselbundverwaltung").
2. **App Store Connect API key** for `notarytool`. In App Store Connect › Users and Access › Integrations › Team Keys, add a key with the Developer role. Download `AuthKey_<KEY ID>.p8`, which is offered only once. Note the key ID and the issuer ID shown above the list.
3. **Update key** (ADR-0036). In the repository folder, run `pnpm tauri signer generate -w ~/.tauri/schnipsle-updater.key`. Its public half is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. If the private key or its password is lost, the installed apps accept no further update, so keep both safe.
4. **Environment `release`.** In GitHub › Settings › Environments, make an environment `release`. Under "Deployment branches and tags", choose "Selected branches and tags" and add the tag rule `v*`. Then set its secrets, for example with `gh` from the repository folder:

   | Secret | Value | For example |
   | --- | --- | --- |
   | `APPLE_CERTIFICATE` | the `.p12`, in base64 | `base64 -i DeveloperID.p12 \| gh secret set APPLE_CERTIFICATE --env release` |
   | `APPLE_CERTIFICATE_PASSWORD` | the `.p12`'s password | `gh secret set APPLE_CERTIFICATE_PASSWORD --env release` (asks for it) |
   | `APPLE_API_KEY` | the key ID | `gh secret set APPLE_API_KEY --env release` |
   | `APPLE_API_ISSUER` | the issuer ID | `gh secret set APPLE_API_ISSUER --env release` |
   | `APPLE_API_KEY_P8` | the `.p8` file's text | `gh secret set APPLE_API_KEY_P8 --env release < AuthKey_<KEY ID>.p8` |
   | `TAURI_SIGNING_PRIVATE_KEY` | the update key file's text | `gh secret set TAURI_SIGNING_PRIVATE_KEY --env release < ~/.tauri/schnipsle-updater.key` |
   | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | its password | `gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --env release` |

   The signing identity and the team ID (`F44LJ6Y4F9`) are not secret; they are in the workflow.

### 10.2 Each release

1. **Version.** On a branch, set the new version in `Cargo.toml` (`[workspace.package]`), `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/gen/apple/project.yml` (twice: the app and the share extension), `src-tauri/gen/apple/schnipsle_iOS/Info.plist` and `src-tauri/gen/apple/SchnipsleShare/Info.plist`. Run `cargo update -w` for `Cargo.lock`. Betas are 0.9.x, and every version is three plain numbers. `pnpm check` fails while the versions differ.
2. **Notes.** In `CHANGELOG.md`, move the entries under "Unreleased" into a new section `## [X.Y.Z] - YYYY-MM-DD` below it, and leave "Unreleased" empty. Users read this section in the update dialog and on the release. `node scripts/release-notes.mjs X.Y.Z` prints it as the job will take it.
3. **Merge** the pull request into `main`.
4. **Tag** the merge on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag -a vX.Y.Z -m "Schnipsle X.Y.Z"
   git push origin vX.Y.Z
   ```

5. **Wait for the job** (Actions › Release). Notarization usually takes a few minutes. The job fails if any of these is true:
   - the tag is not on `main`, or is not the version in the files;
   - the CHANGELOG has no section for the version;
   - Apple refuses the app or the DMG;
   - Gatekeeper does not accept what was built.
6. **Check the draft** under Releases. It should hold the DMG, `Schnipsle.app.tar.gz` with its `.sig`, `latest.json` and `third-party-licences.html`.
   - Download the DMG, open it and drag the app to Applications. It must start without a Gatekeeper warning.
   - `spctl -a -vv /Applications/Schnipsle.app` must say "Notarized Developer ID".
   - Read the notes.
7. **Publish** the draft as a normal release: "Set as the latest release" on, "Set as a pre-release" **off**, betas included. The updater reads `releases/latest/download/latest.json`, which skips pre-releases and drafts. Installed apps find the new version at their next daily check, or at once with Check for Updates….

If the job fails, or the draft is wrong, delete the draft and the tag (`git push --delete origin vX.Y.Z && git tag -d vX.Y.Z`). Fix it on `main` and tag again. Once a release is published, never replace its files. Release a new version instead.

## 11. Releasing the iPhone app

The tag of §10.2 also starts the job "iPhone app to TestFlight" in the same workflow (ADR-0058). It builds the app for the App Store, signs it with the Apple Distribution certificate, and checks the version, the build number, the privacy manifest and the iCloud container. It then has App Store Connect validate the app and uploads it. The build number is the workflow's run number. Testers get the build only when you add it to a TestFlight group. The store gets it only when you submit it for review.

### 11.1 Once: App ID, certificate, profile and the store record

These are the owner's tasks: steps 1 to 3 on <https://developer.apple.com/account/resources>, steps 4, 5 and 7 in [App Store Connect](https://appstoreconnect.apple.com), and step 6 in GitHub. Keep a copy of the certificate outside GitHub.

1. **App IDs.** Under Identifiers, `cc.kraml.schnipsle` must exist with the capability iCloud (CloudKit not needed), and the container `iCloud.cc.kraml.schnipsle` assigned to it. The share extension has an App ID of its own, `cc.kraml.schnipsle.share`. Both need the capability App Groups with the group `group.cc.kraml.schnipsle`. Xcode makes all of this for development builds; check that it is there.
2. **Apple Distribution certificate.** Under Certificates, add an "Apple Distribution" certificate. Install it in the login keychain, then export it with its private key as a `.p12` file with a password, from Keychain Access ("Schlüsselbundverwaltung"). It is valid for a year.
3. **Provisioning profile.** Under Profiles, add a profile of the type "App Store Connect" for the App ID `cc.kraml.schnipsle` and the Apple Distribution certificate. Name it "Schnipsle App Store" and download the `.mobileprovision` file. It expires with the certificate. Make it again whenever the certificate or the App ID's capabilities change. Make a second one the same way for `cc.kraml.schnipsle.share`, named "Schnipsle Share App Store".
4. **The app in App Store Connect.** Under Apps, add a new app: platform iOS, name "Schnipsle", the bundle ID `cc.kraml.schnipsle` and the SKU `schnipsle`. Fill in App Information (with the age rating), Pricing and Availability, and App Privacy ("Data Not Collected") from the drafts in [`app-store.md`](app-store.md). The support and marketing URLs, the copyright and the store texts are on the version page under iOS App, needed only for the store.
5. **Check the API key's role.** Nothing to upload here: the release job uploads the iPhone app with the key of §10.1, the one that notarizes the Mac app. Its role is under Users and Access › Integrations › App Store Connect API › Team Keys, in the column Access. Admin, App Manager and Developer may upload builds; the first upload, 0.9.1 on 2026-12-03, was made with a Developer key. If an upload is ever refused for lack of access:
   1. Add a team key with the access App Manager and download its `.p8` file (only possible once).
   2. Replace the secrets `APPLE_API_KEY` (the new key ID), `APPLE_API_ISSUER` (the Issuer ID above the list, unchanged) and `APPLE_API_KEY_P8` (the new `.p8`). The Mac release then uses the new key too.
6. **Secrets in GitHub**, not in App Store Connect. Add them to the environment `release` of §10.1 (step 4), next to the Mac's secrets: on the repository's page under Settings › Environments › `release` › Environment secrets › Add environment secret, or with `gh` from the repository folder. On the web page, paste the base64 text the `base64 -i …` part prints.

   | Secret | Value | For example |
   | --- | --- | --- |
   | `IOS_CERTIFICATE` | the Apple Distribution `.p12`, in base64 | `base64 -i AppleDistribution.p12 \| gh secret set IOS_CERTIFICATE --env release` |
   | `IOS_CERTIFICATE_PASSWORD` | the `.p12`'s password | `gh secret set IOS_CERTIFICATE_PASSWORD --env release` (asks for it) |
   | `IOS_MOBILE_PROVISION` | the app's profile, in base64 | `base64 -i Schnipsle_App_Store.mobileprovision \| gh secret set IOS_MOBILE_PROVISION --env release` |
   | `IOS_SHARE_MOBILE_PROVISION` | the share extension's profile, in base64 | `base64 -i Schnipsle_Share_App_Store.mobileprovision \| gh secret set IOS_SHARE_MOBILE_PROVISION --env release` |

7. **TestFlight.** Under TestFlight, add an internal group (people in your team, up to 100) and turn on automatic distribution if wanted. For testers outside the team, add an external group. Its first build goes through Beta App Review, which needs the beta description, a feedback email and the review notes from [`app-store.md`](app-store.md).

Then the first upload: there is no upload by hand. The next release tag (§10.2) builds the iPhone app and uploads it, as §11.2 describes.

### 11.2 Each release

1. Release as §10.2 says. The tag starts both jobs, and either may fail without the other.
2. **Wait for processing.** After the upload, App Store Connect processes the build, usually within half an hour, and emails you. It shows under TestFlight as `X.Y.Z (build number)`. The export-compliance question does not come up: `Info.ios.plist` answers it.
3. **TestFlight.** Add the build to a group, and write "What to Test" from the version's CHANGELOG section.
4. **The App Store** (from 1.0.0 on, ADR-0056). Under the app's iOS version, add a new version `X.Y.Z` and choose the build. Add the screenshots (iPhone 6.9" and iPad 13", made as [`app-store.md`](app-store.md) says) and "What's New", then submit for review. Choose a manual release, then release the version once the Mac release is published.

If the iPhone job fails after the upload, the build is in App Store Connect anyway. Re-running the job fails, because the build number is used already. A new tag gets a new number. If it fails before the upload, delete the tag and tag again as in §10.2, or run the job again from the Actions page.

The certificate and the profile expire after a year. Make new ones (11.1 steps 2 and 3) and replace the three `IOS_` secrets.

### 11.3 Xcode in CI

From April 2027, App Store Connect takes iPhone and iPad apps only if they are built with the iOS 27 SDK or later (Xcode 27). `macos-latest` has Xcode 26, so every macOS job, in `release.yml` and in `ci.yml`, runs on GitHub's runner `xcode-27` (macOS 27 on Apple silicon, see [its tool list](https://github.com/actions/runner-images/blob/main/images/macos/xcode-27-arm64-Readme.md)). The Mac jobs use it too, so the Mac and the iPhone app of a release come from the same Xcode.

The runner has several Xcode 27 versions. Its default may change with any image update, so each job selects one with `sudo xcode-select -s /Applications/Xcode_27.2.app` and logs it with `xcodebuild -version`. Use the version on your own Mac. To move to another one, check the tool list, change every `Xcode_27.2` and the `xcode-27.2` cache keys in `.github/workflows/`, and let a pull request's CI run. For Xcode 28, change the runner label too.

**"The job was not acquired by Runner of type hosted even after multiple attempts":** GitHub had no free `xcode-27` machine and cancelled the job after 15 minutes. Nothing was built, so it says nothing about the code; the pull request shows the job as failed. Run it again with "Re-run failed jobs". From 2026-12-14 to 2026-12-17 this hit 9 of the 15 jobs created between 14:00 and 22:30 UTC, and none created earlier in the day, so the European morning is the best time. `ci.yml` therefore has one macOS job, with the Rust checks first and the app build last: a run waits for a machine once, not twice.

The deployment targets do not change: iOS 16 (ADR-0002) and macOS 26 (`tauri.conf.json`). Xcode 27 refuses iOS targets below 15; swift-rs raises lower ones to 15, which matters only for the iOS Clippy step without `IPHONEOS_DEPLOYMENT_TARGET`. The macOS job in `ci.yml` sets `MACOSX_DEPLOYMENT_TARGET` to the minimum of `tauri.conf.json`, as Tauri does for the app build; otherwise the checks and the app build rebuild each other's crates. Change it there too if that minimum changes (ADR-0057).

## 12. Reproducible builds (N-07)

A build is reproducible if anyone who builds a release's tag with the same tools gets the same files, bit for bit. Then they can check that a release was made from its published source. This section says how far that holds for Schnipsle: what rebuilds bit for bit, what cannot, and why. Tried on 2026-12-07: v0.9.2 was built twice on one Mac with Xcode 27.2 and compared, as the release job builds it but without keys:

```sh
pnpm install --frozen-lockfile
pnpm tauri build --target aarch64-apple-darwin --bundles app
```

Without a signing identity, Tauri leaves the app unsigned. Each build took about four minutes.

### 12.1 What the build depends on

| Input | Fixed by | Exact? |
| --- | --- | --- |
| The source | the tag | yes |
| Rust 1.97.0 and its standard library | `rust-toolchain.toml` | yes |
| The crates | `Cargo.lock`, checked against crates.io's checksums | yes |
| The npm packages and pnpm 10.33.0 | `pnpm-lock.yaml` (`--frozen-lockfile`), `packageManager` in `package.json` | yes |
| Node | `.nvmrc` says only `22`; the release job takes the newest 22.x and logs it | no |
| The SDK, the compiler, the linker and `strip` | Xcode 27.2, which each job selects (§11.3) | yes, on a Mac with Xcode 27.2 |
| The path of the Cargo home, where the crates' sources are | the build machine (`~/.cargo`; on the runner `/Users/runner/.cargo`) | no |
| The path of the target folder | the build machine (on the runner `/Users/runner/work/schnipsle/schnipsle/target`) | no |

### 12.2 What rebuilds bit for bit

- **The web part** (`dist/`, 95 files): the same in every build.
- **`Info.plist` and the icon** in `Schnipsle.app/Contents`: the same.
- **`third-party-licences.html`**: the committed file itself (ADR-0054).
- **The executable** `Contents/MacOS/schnipsle`, which also carries the web part: the same bit for bit when the Cargo home and the target folder have the same paths. The checkout's own folder does not matter; two checkouts at different paths, built into the same target folder, gave the same file.

What the two paths change:

- **The Cargo home.** The executable names the source files of the crates in its panic messages, with the Cargo home's path: 613 paths such as `/Users/<name>/.cargo/registry/src/index.crates.io-…/…`. A build by another user, or on the runner, has other paths of another length, and everything after them moves. Rust's own files are named `/rustc/<commit>/…` everywhere, and Schnipsle's crates by relative paths. Cargo's `trim-paths`, which would shorten these paths, is not stable in Rust 1.97.
- **The target folder.** Built into target folders at different paths, the executables differ only in their Mach-O UUID (16 bytes) and in the hash of the first page in the linker's ad hoc signature (32 bytes). The linker computes the UUID while the symbol table still names the object files by their paths in the target folder. The `strip` that runs afterwards removes those names, but the UUID stays.

### 12.3 What cannot be rebuilt bit for bit

- **Signatures.** The release's app is signed with the owner's Developer ID and Apple's secure timestamp, and notarized with a stapled ticket. No one else can sign with that key, and each signing differs.
- **The DMG.** `hdiutil` writes times and identifiers of its own each time.
- **The update archive** `Schnipsle.app.tar.gz` holds the times of its files, and its `.sig` signs those bytes. **`latest.json`** holds the time of the release.
- **The iPhone app.** Its build number is the number of the workflow run (ADR-0058), and it is signed with the Apple Distribution certificate. Apple also re-signs and encrypts the app it delivers through TestFlight and the App Store, so the app on an iPhone cannot be compared with any build.

### 12.4 Comparing a build with a release

Signatures are compared by what they sign. Re-sign copies of both executables the same way, ad hoc, then compare their CDHash. That hash covers every page of the executable, the identifier, the flags and the entitlements:

```sh
codesign -f -s - -i cc.kraml.schnipsle -o runtime --entitlements src-tauri/Entitlements.plist <copy>
codesign -dvvv <copy> 2>&1 | grep CDHash
```

`codesign --remove-signature` is not enough: the size of the `__LINKEDIT` segment stays as the old signature left it, so two such files still differ. Compare `Info.plist` and `Contents/Resources` as they are. The release's app is inside `Schnipsle.app.tar.gz`.

A release made today matches such a rebuild only if both use the runner's two paths, which an ordinary Mac does not have. For anyone to check a release, the release job would have to build with a Cargo home and a target folder at fixed paths that any Mac can make. Until then, a rebuild can be compared with another rebuild, not with a release.
