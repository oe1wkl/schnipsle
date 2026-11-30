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
| `pnpm dev`, then <http://localhost:1420/dev/export.html> | Export dialog with a stand-in backend and a sample report (`?clean`, `?failed`, `?nothing`, `?numbered`, `?warnings`, `?nopandoc`, `?unsaved`, `?nonote`) |
| `pnpm dev`, then <http://localhost:1420/dev/import.html> | Import dialog with a stand-in backend and a sample report for Apple Notes, Simplenote, HTML and Markdown (`?metadata=no` starts without the Notes metadata; `?imports` shows File › Imports… with runs to undo) |
| `pnpm tauri ios dev` | Run in the iOS simulator (pick one from the list) |
| `pnpm tauri ios dev --open --host` | Build for your iPhone and open Xcode; see §6 |
| `cargo test --workspace` | Rust tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lints, as in CI |
| `pnpm check` | TypeScript type check, ESLint, Prettier |
| `cargo deny check` | Dependency licences and security advisories |
| `pnpm licences` | Write `ui/public/third-party-licences.html` again; needed after every dependency change, or CI fails (`--check`, ADR-0054). In a fresh checkout run `cargo fetch --locked` first |
| `node scripts/release-notes.mjs X.Y.Z` | Print the notes of version X.Y.Z from `CHANGELOG.md`, as the release job takes them (§10) |
| `scripts/make-icons.sh` | Regenerate all app icons from the SVG masters in `src-tauri/icons/source/` (macOS grid and full-bleed iOS) |

## 6. iOS

The Xcode project lives in `src-tauri/gen/apple` and is committed. Its "Build Rust Code" phase loads `scripts/hook-env.sh`, because Xcode runs build scripts without your shell's PATH (see `docs/spikes/ios-vault.md`). That change lives in the project template `src-tauri/templates/ios/project.yml` (`bundle.iOS.template`), so it survives `pnpm tauri ios init`. Regenerate only when needed, from the repository root, and review the diff before committing: `ios init` writes your `DEVELOPMENT_TEAM` into `project.yml` (remove it; the team comes from `APPLE_DEVELOPMENT_TEAM`), and it drops the `UIApplicationSceneManifest` from `Info.plist`, which `src-tauri/Info.ios.plist` provides. After a Tauri CLI update, take the new CLI's template and re-apply the PATH change (see the comment at the top of the template).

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

Minimum iOS version: 16 (ADR-0002).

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

A tag `vX.Y.Z` on `main` starts [`.github/workflows/release.yml`](../.github/workflows/release.yml). It builds the app for Apple silicon and signs it with Developer ID, has the app and the DMG notarized and stapled, and signs the update archive. It then makes a **draft** GitHub release. Nothing reaches users until the owner publishes that draft (ADR-0056).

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

1. **Version.** On a branch, set the new version in `Cargo.toml` (`[workspace.package]`), `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/gen/apple/project.yml` and `src-tauri/gen/apple/schnipsle_iOS/Info.plist`. Run `cargo update -w` for `Cargo.lock`. Betas are 0.9.x, and every version is three plain numbers. `pnpm check` fails while the versions differ.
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
