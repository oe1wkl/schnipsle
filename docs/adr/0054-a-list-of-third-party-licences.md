# ADR-0054: A list of third-party licences, made by a script and shown in the app

- Status: Proposed
- Date: 2026-11-29
- Deciders: Willi Kraml
- Related: N-07, ADR-0005, ADR-0010, ADR-0045

## Context

The app is built from about 300 Rust crates, 26 JavaScript packages, two Swift packages and the piano sounds of the Fluid R3 SoundFont. Most of them are under MIT, BSD or Apache-2.0 licences, which ask that their licence text and copyright notice go with every copy of the program, the compiled app included. The sounds are under Creative Commons Attribution 3.0, which asks for attribution. Until now `NOTICE` pointed to the dependency manifests and named the sounds; no licence text went with the app, and nothing would go next to the download.

The list has to follow the dependencies: a crate added, updated or dropped changes it. Written by hand it would soon be wrong.

## Decision

**A script writes one HTML page with every third-party licence text; it is committed, checked in CI, shown in the app and put next to the download.**

1. **What it lists.** Everything the app is built from on the Mac and the iPhone, other than its own crates:
   - the Rust crates of `src-tauri` for `aarch64-apple-darwin` and `aarch64-apple-ios` (Apple silicon only, ADR-0045), without build and dev dependencies, read by **cargo-about** (`about.toml`). Where a crate offers a choice of licences, the first in the order of `about.toml` that it offers is used;
   - the production JavaScript packages, from `pnpm licenses list --prod`, each with the licence file in its package;
   - a short list kept by hand in the script for what is neither: the piano sounds, SQLite (public domain, built into `libsqlite3-sys`) and the Swift packages of the iPhone plugin, which come from the projects of the crates `swift-rs` and `tauri`.
2. **How it is made.** `scripts/third-party-licences.mjs` (`pnpm licences`) writes `ui/public/third-party-licences.html`. Each licence text is printed once, after the components that use it; texts differing only in white space count as the same. cargo-about runs with `--frozen`, so it reads only the licence files in the downloaded crates and the page is the same on every machine.
3. **Committed and checked.** The page is committed. A CI job runs the script with `--check` and fails when the page is out of date, as after a dependency update; then `pnpm licences` is run and the page committed with the update. cargo-about's version is pinned in CI, since its own fallback texts are part of the page.
4. **In the app.** Vite bundles the page with the app. Settings has a Licences part with **Show the licences**, on the Mac and the iPhone; on the Mac **Help › Third-Party Licences** opens it too. The page is shown in the app, in a dialog.
5. **Next to the download.** The release job attaches the same page to the GitHub release and puts it into the disk image, once there is a release job (macOS packaging, M7).
6. `NOTICE` points to the page instead of to the manifests.

The legal check of how Pandoc is called (ADR-0005, ADR-0010) is a separate task; Pandoc is not part of the app and is not on the page.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| cargo-about plus a script for the rest (chosen) | Maintained, by the authors of cargo-deny; reads licence files and licence choices in each crate; runs offline | Another tool to install (Homebrew, CI) |
| Our own reading of `cargo metadata` | No extra tool | Licence choices, odd file names and crates without a licence file all need code of our own |
| `cargo deny list` | Already installed | Lists licence names only, not their texts |
| Generated at build time, not committed | Never out of date | Every build needs cargo-about; a change of the page is not seen in review |
| A file of Markdown or plain text | Simple | Not shown as easily in the app; HTML reads well in the dialog and in a browser |

## Consequences

- Positive: the licence texts go with the app and with the download, as the licences ask.
- Positive: a dependency change that changes the licences shows up in review, as a change of the page.
- Negative: a dependency update needs `pnpm licences` too, or CI fails.
- Negative: the page is about 380 KB, in the app's bundle.
- Follow-up work: the release job attaches the page (macOS packaging); a desktop build for Linux adds its target to `about.toml`.
