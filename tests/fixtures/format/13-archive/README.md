# Archive fixtures (format.md §13, ADR-0061)

- `archive/Field Notes 2026-12-08/` is a whole-vault archive, unpacked: history and trash included.
- `Field Notes 2026-12-08.zip` is the same archive, zipped: one folder, UTF-8 names.
- `vault-before/` is a vault to import the archive into.
- `vault-after/` is that vault after the import, with its import log.
- `crates/import/tests/archive_fixtures.rs` checks that these fixtures agree with each other. `crates/import/tests/archive.rs` imports the zip and the unpacked archive into a copy of `vault-before` and finds `vault-after`, file for file. `crates/export/tests/archive.rs` archives the unpacked archive again and finds the same files.

The import is run with the time `2026-12-08T09:15:00Z`. Its ids, in the order they are made, are `01KC0RN0000000000000000001` for the run, then `01KC0NEW000000000000000001`. It writes the notes in the order of their paths in the archive, then the archive's trash.

| Note in the archive  | `id` ends in | In the vault before                                                                       | Rule (§13.3)     | In the vault after                                                                                |
| -------------------- | ------------ | ----------------------------------------------------------------------------------------- | ---------------- | ------------------------------------------------------------------------------------------------- |
| `radio/antenna.md`   | `A`          | —                                                                                         | 2.1 added        | `radio/antenna.md`; its snapshot and its attachment copied                                       |
| `radio/beacon.md`    | `G`          | another note (`H`) at that path                                                           | 2.1 added        | `radio/beacon-2.md`                                                                               |
| `radio/contest.md`   | `E`          | changed differently, neither text in the other's history                                  | 2.6 kept as both | `radio/contest-2.md` beside `radio/contest.md`, same `id`                                         |
| `radio/logbook.md`   | `D`          | a later text, whose history holds the archive's                                           | 2.5 skipped      | unchanged                                                                                         |
| `radio/old-rig.md`   | `F`          | only in the trash                                                                         | 2.3 skipped      | still in the trash                                                                                |
| `radio/qrp-kit.md`   | `C`          | the text in the archive's history, at `qrp/qrp-kit.md`                                    | 2.4 updated      | the archive's text at `qrp/qrp-kit.md`; the replaced text as snapshot `20261208T091500Z`; the archive's snapshot copied |
| `radio/tuner.md`     | `B`          | the same but for `modified` and `pinned`                                                  | 2.2 skipped      | unchanged                                                                                         |
| `scratch.md`         | no `id`      | —                                                                                         | 4 added          | `scratch.md` with front matter: the new `id`, and the import time as `created` and `modified`      |
| trash: `…J.md`       | `J`          | —                                                                                         | 5 into the trash | in the trash                                                                                      |

The archive also holds:

- an attachment whose content does not match its name (`attachments/00/000…0.txt`). Rule 7: it is not copied.
- smart folders. Rule 8: `Radio` is skipped (same `id`), `QRP` is added, and `Contests` is added as `Contests 2`.
- `settings.yaml` and an import log. Rule 8: neither is imported.
- an unknown file at the top of its folder (`README.txt`), as a whole-vault archive of a vault with such a file holds (§13.1 rule 4). Rule 11: it is not imported, the import goes on, and its report names the file.

Snapshots (`*.md.zst`) are compared by their text, not by their bytes: another zstd writer may compress the same text differently.

`manifest/` holds manifests for §13.2:

- `whole-vault.yaml` and `tag.yaml` are complete.
- `minimal.yaml` has only the required keys and one unknown key, which is ignored.
- `newer-format.yaml` is not imported (rule 3).
- `no-vault-id.yaml` is not an archive (rule 2).

`unsafe.zip` has an entry that leaves its folder (`notes/../../escape.md`). Rule 11: the import stops before writing anything.
