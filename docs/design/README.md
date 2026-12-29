# High-level design

The high-level design is maintained as a living document while the foundations are laid (milestone M0):

**[Markdown Notes App – High-Level Design](https://claude.ai/code/artifact/4099e0ee-346f-428e-80a7-60cabfe47ab6)**

It covers purpose and scope, requirements (F-01 … F-18, N-01 … N-07; F-19 … F-24 added to `hld.md` on 2026-12-04, F-25 on 2026-12-05, from [`next-features.md`](next-features.md)), data model, architecture, technology choices, import and export, virtual folders and the query language, version history, music notation, the development environment and method, and the roadmap.

At the end of every milestone a snapshot is saved as [`hld.md`](hld.md) in this folder (latest: end of M0), so the repository always holds a reviewed snapshot. How the app is measured on devices, and the results, are in [`performance.md`](performance.md). How the Mac app uses Pandoc, for the licence check of ADR-0005, is in [`pandoc-licence.md`](pandoc-licence.md). The analysis behind M8 and M9 (print, the vault archive, documents, the Yojimbo import, diagrams) and the owner's decisions on it are in [`next-features.md`](next-features.md). Ideas from a look at another notes app, with the decisions they wait for, are in [`ideas-from-bobanote.md`](ideas-from-bobanote.md). What still has to be tried by hand on devices before 1.0 is in [`hand-checks.md`](hand-checks.md). Decisions themselves live in [`../adr/`](../adr/README.md) and the on-disk format in [`../format.md`](../format.md); where the design document and an ADR disagree, the ADR wins.
