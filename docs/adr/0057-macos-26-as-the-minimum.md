# ADR-0057: macOS 26 as the minimum

- Status: Accepted
- Date: 2026-11-30
- Deciders: Willi Kraml
- Related: N-05, ADR-0002, ADR-0019, ADR-0024, ADR-0045, ADR-0056

## Context

ADR-0002 sets the minimum iOS version (16.0) but not the minimum macOS version. Without one, Tauri writes its default, macOS 10.13, into the app's `Info.plist` (`LSMinimumSystemVersion`) and builds the Rust code for it. That number promises more than is true:

- The Mac build is for Apple silicon only (ADR-0045), and no Apple silicon Mac runs anything older than macOS 11.
- The app has only been built and tried on macOS 26 and 27. Older versions bring older WebKit, PDFKit and file-coordination behaviour; ADR-0024 already found PDFKit to differ between macOS 26.6 and 27.
- Import from Apple Notes needs the Markdown export of Notes, which macOS 26 brought (ADR-0019).
- macOS 26 runs on every Apple silicon Mac, so the minimum leaves out only Macs not updated.

## Decision

**The Mac app needs macOS 26 or later.**

1. `bundle.macOS.minimumSystemVersion` in `tauri.conf.json` is `26.0`. Tauri writes it into `LSMinimumSystemVersion` and builds the Rust code for it (`MACOSX_DEPLOYMENT_TARGET`).
2. A Mac with an older macOS refuses to open the app and says which version it needs.
3. A later minimum is a new ADR, decided when a feature needs it, and named in the release notes of the version that raises it.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| macOS 26 (chosen) | What the app is tested on; the Notes import works on every supported version; every Apple silicon Mac can run it | Leaves out Apple silicon Macs that stay on macOS 15 or older |
| macOS 11, the oldest on Apple silicon | Reaches every Apple silicon Mac | Never tried; older WebKit and PDFKit; the Notes import cannot work there |
| macOS 15 | One version further back | Never tried; no Notes import there |
| Tauri's default (10.13) | Nothing to set | Says nothing true; macOS would open the app where it may fail |

## Consequences

- Positive:
  - The version the app says it needs is the one it is tested on.
  - Code can use the APIs of macOS 26 without availability checks.
- Negative:
  - Users on macOS 15 or older cannot use the app until they update macOS.
- Follow-up work:
  - `tauri.conf.json`, the HLD's platform table, and the ADR-0002 status line.
