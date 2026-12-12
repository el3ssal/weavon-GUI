# Deep citeproc — bib library + citations lockfile (item 13)

Convert → **Render with citations** now covers the engine's full
citation surface: a multi-file `.bib` library, an optional `.csl`
style, and the native citations lockfile for external identifiers
(`@doi:…`, `@arxiv:…`, `@pmid:…`, `@isbn:…`).

## What the engine does (verified live, v0.3.0, 2026-12-10)

Probed against the pinned local binary, no network used:

- Repeated `--bibliography` merges every file: two `.bib` files both
  resolved in one `--citeproc` render. The app allows up to 16.
- `--resolve-citations=lockfile --citations-lockfile=<abs>.json`
  resolves external keys from the lockfile alone (no bibliography
  needed) and formats them through citeproc. A missing key exits 4
  with `E_CITATION_UNLOCKED` and writes nothing — read-only.
- `--resolve-citations=update` under `--offline` exits 4 with
  `E_CITATION_FETCH … network access is not available` and leaves
  the lockfile byte-identical: a failed fetch never writes partially.
- A lockfile is `{"entries": {…}, "version": 1}`; each entry is
  bounded CSL JSON (`id`/`type`/`title`/`author[{family,given}]`/
  `issued{date-parts}`), which is what the entry list displays.
- `--resolve-citations=bogus` exits 6. `off` is the engine default.

Per the upstream code audit: update fetches only the identifiers
missing from the lockfile, one request each (60 s timeout, ≤8 MiB
response) to exactly one service per kind — DOI →
`api.crossref.org`, arXiv → `export.arxiv.org`, PMID →
`api.ncbi.nlm.nih.gov`, ISBN → `openlibrary.org`. The lockfile cap
is 64 MiB, written atomically, symlinks refused.

## How the app exposes it

- **Bibliography library**: add/remove `.bib` files; **Check
  citations** cross-checks the document locally — cited-but-missing,
  defined-more-than-once (within and across files), defined-but-
  unused, and the external identifiers with their lock state.
  Nothing is fetched or written by the check.
- **External identifiers** mode: `off` (bibliography only),
  `lockfile` (read-only, forced offline — the Settings network
  toggle cannot change it), or `update`.
- **Update consent**: before any network use, a modal lists every
  identifier that would be fetched and the exact service host it
  goes to, states plainly that the services learn which papers are
  cited (the document itself is never sent), and names the lockfile
  that will be written. Consent covers that one update only and
  never flips the standing engine-network setting — the same pattern
  as the Arabic font download. If everything is already locked, no
  network is enabled at all: the render runs read-only instead.
- **Lockfile entries** are listed (key, author, year, title) when a
  lockfile is chosen. A malformed or wrong-version lockfile is an
  error, never silently shown as empty.

## Guardrails

- Allowlist grew 96 → 98 (`resolve-citations`, `citations-lockfile`),
  both value-restricted: only `=lockfile|update` (never `off`, never
  bare) and only an absolute `.json` path — the engine's
  cwd-relative default lockfile can never be used. The two flags
  only appear together and only with `--citeproc`, only on
  conversion argv; duplicates are refused. Bibliography/CSL values
  must be absolute local paths with the expected extension — a URL
  bibliography is refused even though the engine could fetch one.
- The network is reachable only through the
  `ConsentedCitationUpdate` spawn policy, which the single spawn
  gate rejects for any argv without `--resolve-citations=update`;
  the allowlist alone can never turn the network on. `off` and
  `lockfile` renders are forced offline.
- The lockfile must not alias the input, output or a bibliography,
  and a symlinked lockfile is refused before spawn.
- No core-side fallback in lockfile/update mode: an engine failure
  is surfaced as-is instead of silently dropping locked references.
  The old markdown fallback remains for plain bibliography renders.

## Limits, honestly

- The check parses `[@key]`, `[@a; @b]`, `[-@key]` and bare `@key`;
  exotic Pandoc citation syntax (locators, prefixes) is matched by
  its key only. Email addresses are not treated as citations.
- Library files are `.bib`/`.bibtex` for the check; CSL-JSON/YAML
  bibliographies pass the argv gate but are not key-parsed.
- A real network fetch was not exercised in the cloud build
  environment; the update path is verified up to the consent gate,
  the offline refusal, and the lockfile read/write shapes. The
  first real update happens on the user's machine, with consent.
