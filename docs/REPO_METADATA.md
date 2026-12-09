# Repository metadata — prepared, NOT applied

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


> Status 2026-12-06. Applying these settings needs owner write access to the
> repository (Settings → General). The GitHub connector cannot apply them
> from here (writes 403), so this file is a proposal for Ahmed to apply.

## Description (About section)

```
weavon-GUI — a polished Windows document workspace around the Weavon engine. Convert, read, compare, edit, and prepare documents for AI/RAG — local-first, in English and Arabic.
```

Shorter alternative (if the About field truncates):

```
Windows document workspace around the Weavon engine — convert, read, compare, edit, and prepare documents for AI/RAG. Local-first.
```

## Website

Leave empty until the project website exists (launch task, owner approval).
Do not link the upstream `weavon.org` as the project website — the upstream
project is a different project; it is linked from the README instead.

## Topics (suggested)

```
windows, desktop-app, tauri, rust, react, typescript, document-converter,
markdown, pandoc, weavon, rag, sqlite, arabic, rtl, open-source
```

Notes:

- `weavon` as a topic is accurate (the app wraps the Weavon engine) and does
  not imply affiliation; the README states the independence clearly.
- Keep the list to ~10–14 topics; GitHub shows the first ones most prominently.

## Other settings (General)

- **Default branch:** `main` (already set).
- **Releases:** none yet — do not create one until the owner approves the
  first public release.
- **Packages / Pages / Wikis:** leave disabled until needed.
- **Discussions:** enable now that the repository is public (useful for
  questions and support).
- **Sponsorship / Funding:** do not enable until the owner decides
  (`FUNDING.yml` is not created yet, deliberately).
- **Social preview:** add a real screenshot once one exists (pending a
  Windows run). Never use a mockup as the preview image.

## Verification note

Repository facts confirmed 2026-12-06 via the connector and a clean clone:
full name `el3ssal/weavon-GUI`, repo id `1486217843`, created
2026-12-06T20:55:32Z, default branch `main`, language Rust, 0 stars, 0 forks,
0 open issues, 0 open PRs. **Visibility: public** — owner-confirmed permanent
on 2026-12-06 (the project will be published for people to use). HEAD is
`4bc7d9c` ("new"); history was not preserved from the previous repository.
