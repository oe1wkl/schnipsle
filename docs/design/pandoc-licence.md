# How Schnipsle uses Pandoc, for the licence check

- Status: Reviewed by the owner on 2026-11-29 (section 7)
- Date: 2026-11-29
- Related: ADR-0005, ADR-0010, ADR-0025, ADR-0054, ADR-0055

ADR-0005 asks for a short legal check, before the first desktop release, of how Schnipsle calls Pandoc. Pandoc is under the GPL, version 2 or later; Schnipsle is under Apache-2.0 and its iPhone app is sold through the App Store. This memo states the facts of the arrangement, the sources it was compared with, the conclusion, and what must stay true for the conclusion to hold. It is not legal advice; it is written so that a lawyer or the FSF's licensing team can confirm it quickly.

## 1. The question

Does Schnipsle, by running a Pandoc that the user installed, take on any duty under Pandoc's licence, or become a work based on Pandoc?

## 2. The facts

As of `main` on 2026-11-29, after ADR-0055 (code in `crates/export/src/pandoc.rs`, `docx_reference.rs`, `docx_package.rs`; settings in `src-tauri/src/settings.rs`):

1. **Schnipsle does not ship Pandoc.** Neither the Mac app nor the iPhone app contains Pandoc, its source, its libraries or its data files. Nothing in the app downloads or installs Pandoc. The release on GitHub will not carry it either (the third-party licence list, ADR-0054, does not list it because it is not there).
2. **The user installs Pandoc.** The manual's Export part says Pandoc is "a free program that Schnipsle uses if it is on your Mac; it is not part of Schnipsle", and suggests `brew install pandoc`. Settings shows which Pandoc is used and lets the user choose another file.
3. **Schnipsle finds it and runs it as a separate program.** It looks for an executable called `pandoc` on `PATH` and in Homebrew's folders, runs it once with `--version`, and runs it again for each export. It starts it with `std::process::Command`: a new process, no linking, no shared memory, no library calls.
4. **What passes between them is files and command-line arguments.** Schnipsle writes into a temporary folder a Markdown file (CommonMark with a few extensions), the note's pictures, for DOCX a reference document of its own and for EPUB a style sheet of its own (both Apache-2.0, ADR-0055). It passes options such as `--from`, `--to`, `--output`, `--toc`, `--metadata=title:…`, `--reference-doc=reference.docx`, `--css=style.css`. Pandoc writes a `.docx` or `.epub` file and, on failure, an error text. Schnipsle reads those back.
5. **Schnipsle hands Pandoc nothing of Pandoc's.** It passes no Pandoc templates, Lua filters or data folder; its reference DOCX and EPUB style sheet are written from scratch, never derived from Pandoc's (ADR-0055). Pandoc uses its own templates, which are also under BSD 3-clause. For DOCX, Schnipsle then changes the finished package itself (title and page styles in `word/styles.xml`), in its own code.
6. **The iPhone app never uses Pandoc.** iOS does not let apps start other programs; the iPhone exports HTML, PDF and ODT with Schnipsle's own code (ADR-0010). Pandoc only matters for the Mac app, which is distributed with Developer ID, outside the Mac App Store.
7. **Without Pandoc nothing breaks.** DOCX and EPUB are simply not offered; every other format works.

## 3. The sources

- **GPL version 2**, <https://www.gnu.org/licenses/old-licenses/gpl-2.0.html>. Section 0: "The act of running the Program is not restricted", and the output is covered only if it is a work based on the Program. The duties of sections 1 to 3 arise from copying, distributing or modifying the Program. Section 2, last paragraph: mere aggregation of another work with the Program "does not bring the other work under the scope of this License".
- **Pandoc's `COPYRIGHT`**, <https://github.com/jgm/pandoc/blob/main/COPYRIGHT>: Pandoc is under the GPL, version 2 or later. Its templates in `data/templates` are dual-licensed, GPL or (at the user's option) BSD 3-clause. The file says nothing about the other data files that can end up in the output, such as the default reference DOCX and the EPUB style sheet.
- **The FSF's GPL FAQ**, <https://www.gnu.org/licenses/gpl-faq.html>:
  - `#GPLPlugins`: a program that starts another with fork and exec, and talks to it through pipes, files or command-line arguments, normally stays a separate program; only very intimate exchange of complex internal data structures could make them one.
  - `#MereAggregation`: separate programs put side by side stay separate works.
  - `#GPLOutput` and `#WhatCaseIsOutputGPL`: the GPL does not cover a program's output, except where the output copies substantial parts of the program itself.
  - `#ClickThrough`: using GPL software requires accepting nothing; duties come with modifying or distributing it.
- **The owner's research, 2026-11-29**: Pandoc's default reference DOCX and its default EPUB style sheet are both published under the GPL, version 2 (links to add). Unlike the templates, they have no second, permissive licence.

## 4. The conclusion

1. **Schnipsle is not a work based on Pandoc.** The two are separate programs that exchange files and command-line arguments, which the FSF itself counts as communication between separate programs (`#GPLPlugins`). Schnipsle contains no Pandoc code and is not linked with it.
2. **Schnipsle does not distribute Pandoc**, so none of the GPL's conditions on copying and distributing (sections 1 to 3) apply to it. Running Pandoc is not restricted (section 0), whether the user starts it or Schnipsle does on the user's Mac.
3. **The App Store is not concerned**: the iPhone app has no Pandoc and does not run it.
4. **The exported documents are where the GPL reaches.** Every DOCX and EPUB that Pandoc writes carries parts of its default files: the styles, numbering, theme and settings of its reference DOCX, and the EPUB style sheet. Both are under the GPL, version 2, with no permissive alternative (unlike the templates, which are also under BSD 3-clause). By `#WhatCaseIsOutputGPL`, output that copies parts of the program is covered by the program's licence to that extent. So a document exported to Word or EPUB holds GPL material, and whoever passes the document on distributes that material. That is the user, not Schnipsle: Schnipsle neither ships nor distributes the documents. Schnipsle's own DOCX finishing (`docx_package.rs`) adds styles of its own and copies nothing of Pandoc's into Schnipsle's code. Settled by ADR-0055: Schnipsle now gives Pandoc a reference DOCX and an EPUB style sheet of its own, so exported documents carry none of these files.

So Schnipsle itself may stay under Apache-2.0, and the Mac app may run a Pandoc the user installed, with no change. What remains is a question for Schnipsle's users rather than for Schnipsle: a Word file exported to be "edited further", or an EPUB given to others, should not carry duties the user does not expect. Section 6 lists the ways to settle it.

## 5. What must stay true

The conclusion holds only while:

- the app and its release never contain, download or install Pandoc, or a copy of any of its files;
- Schnipsle passes Pandoc no modified Pandoc templates, filters or data files (its own reference DOCX and style sheet, written from scratch under Apache-2.0, are fine);
- Pandoc is run as a separate program, never linked or loaded as a library;
- the app's text keeps saying that Pandoc is a separate program the user installs.

Bundling Pandoc for convenience, or offering to download it, would change the answer and needs a new check (and an ADR).

## 6. Open questions for a reviewer

1. Is anything in the arrangement above enough to make Schnipsle and Pandoc one combined work, despite running as separate processes?
2. Does telling the user how to install Pandoc (`brew install pandoc`) and pointing Settings at it create any duty?
3. Do the styles, theme and settings that Pandoc's reference DOCX and EPUB style sheet put into each exported document carry enough of those files to be covered by their licence, or are they too small or too functional to be protected?

How to settle what documents carry (point 4 of the conclusion), from the least work up. The owner chose C on 2026-11-29, to play it safe, with fonts under a free licence that are named, not embedded: ADR-0055 (accepted 2026-11-29).

| Option                                            | What it takes                                                                                                                                                                                                                                                                                          | What it leaves                                                                                                                  |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------- |
| A. Ask Pandoc's author                            | An issue or a mail to John MacFarlane: are the default reference DOCX and EPUB style sheet meant to bind documents made with them, and could they be dual-licensed like the templates?                                                                                                                 | Nothing, if they are not meant to bind documents or their licence is widened; otherwise B or C                                  |
| B. Say so in the manual                           | A sentence in the Export part: DOCX and EPUB made by Pandoc carry Pandoc's default styles, which are under the GPL                                                                                                                                                                                     | Users with a duty they may not want, in the very formats meant for sharing                                                      |
| C. Schnipsle's own reference DOCX and style sheet | Write both from scratch under Apache-2.0, never derived from Pandoc's; pass them with `--reference-doc` and `--css`; an ADR amending ADR-0025. To check first: whether Pandoc still adds parts of its own default reference DOCX that ours lacks, so ours must define every style and part Pandoc uses | Only the templates, which are also under BSD 3-clause. It also settles the fonts of DOCX (Pandoc's Aptos and Consolas, roadmap) |

## 7. Result

Reviewed by the owner, Willi Kraml, on 2026-11-29. The answers to section 6:

1. Schnipsle and Pandoc are not one combined work: they run as separate processes and exchange only files and command-line arguments.
2. Telling users how to install Pandoc, and pointing Settings at it, creates no duty.
3. The default styles, theme and settings that Pandoc's reference DOCX and EPUB style sheet put into a document are not protected.

So the conclusion of section 4 holds, and the legal check that ADR-0005 asks for before the first desktop release is done, as long as section 5 stays true. Point 4 is settled besides by ADR-0055, built on 2026-11-29: exported DOCX and EPUB carry Schnipsle's own reference document and style sheet, and a test in CI checks that no part of Pandoc's defaults gets in. ADR-0055 stays as the safe course the owner chose, whatever the answer to question 3.
