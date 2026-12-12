# Mail merge (item 9)

One template rendered once per data row into many documents — letters,
certificates, invoices — via the engine `merge` subcommand. This is
**not** the Editor's document merge (pure-Rust joining of Markdown
files into one); the names are kept distinct in code
(`MailMergeRequest`, job kind `mail_merge`), in the UI ("Mail merge" /
«دمج بريدي») and in the docs.

## What the page does

- **Template**: a document with Mustache placeholders — `{{field}}`,
  `{{customer.name}}`, `{{#if vip}}…{{else}}…{{/if}}`, `{{#unless}}`,
  `{{#each items}}`, filters `slug|upper|lower|trim`, `{{@index}}`
  (0-based). Template format auto-detected or chosen.
- **Data**: CSV/TSV (header row required), JSON (array, or a
  `rows|records|items|data` wrapper), YAML, or XLSX with optional
  worksheet (name or 1-based index) and A1 cell range. Format override
  for extensionless/misnamed files. Engine limits: 64 MiB, 50 000 rows.
- **Output**: folder + filename pattern (placeholders work there too,
  e.g. `{{name | slug}}-{{@index}}.pdf`; subfolders allowed; empty =
  engine default `row-{{@index}}.EXT`) + output format, standalone,
  strict placeholders (default on: an undefined `{{placeholder}}` fails
  the row instead of rendering blank; `{{#if}}` guards are exempt),
  optional **local** layout template and **local** `.css` stylesheet
  (URLs are refused), PDF preset/standard for PDF output.
- **Preview first, always**: the dry run renders every row and lists
  the planned files and per-row errors; it writes nothing — the output
  folder is not even created. Generation unlocks only for exactly the
  previewed setup (any option change needs a new preview), because the
  engine overwrites same-named outputs without asking. Generation is a
  background job (cancellable, in History, retryable) whose
  `result_json` is the engine's report: rendered / failed / total,
  written files, row errors. A partial failure marks the job failed
  but keeps the report and the written files.

Drag and drop: dropping files on the page routes a data file to Data
and anything else to Template.

## Security shape

- One argv shape only (`argv::mail_merge_argv`), gated by the `merge`
  category in `security::validate_argv` at the single spawn gate
  (`Engine::command`): `--sandbox`, `--keep-going` and `--json` are
  mandatory; `--css`/`--template` accept absolute local paths only (a
  `--css` URL — which the engine would fetch — is refused before
  spawn); sheet/range are XLSX-only; PDF flags are PDF-only; duplicate
  flags, `--jobs`, `-s` and every conversion-only flag are refused.
- The sandbox blocks external processes (including external PDF
  engines — `--pdf-engine` is pinned to `embedded`), network and
  filesystem reads beyond the explicit inputs.
- Merge rejects `--no-config`, `--offline`, `--diagnostics=json`,
  `--data-dir` and `--force` with exit 6 (verified live v0.3.0), so
  hardening appends `--compat=native` only and offline rides on
  `WEAVON_OFFLINE=1` — even when the Settings network toggle is on,
  mail merge stays offline and sandboxed.
- Filename patterns are validated in the app (relative, no `..`, no
  Windows-reserved characters outside `{{…}}`), and the engine
  re-checks every *rendered* name: duplicates, `..` from data values
  and names that would overwrite an input are row errors, checked
  before any write. Writes are atomic.
- Allowlist: 89 long flags (+7 item 9: `data`, `data-format`, `sheet`,
  `range`, `filename`, `css`, `strict`), each value- and
  category-restricted. See `documentation/ENGINE_PIN.md`.

## Known limits (stated in the UI)

- **Arabic font + PDF**: merge rejects `--data-dir`, so the Arabic
  font pack installed into the app data dir for Convert does not reach
  mail-merge PDFs; the engine uses its own default data folder. The
  page warns about this when PDF output is chosen. DOCX/HTML output is
  unaffected.
- `--jobs` (worker threads) is not exposed; the engine default (CPUs
  up to 8) applies.
- The preview renders in full, so a very large dataset previews at
  roughly generation cost (minus writes). The report lists at most 200
  files/errors in the UI, with a "+N more" line; counts are exact.

## Verification

Engine behaviour was verified live against the pinned v0.3.0 binary
before implementation (dry-run JSON shape, exit 0/1 semantics,
strict/`#if` interaction, duplicate/traversal/input-overwrite row
errors, bare-only booleans, `-t=FORMAT` rejection, hardening-flag
rejections, `--css` URL acceptance upstream — hence the local-only
gate). Covered by unit tests (builder snapshot, category gate,
validators, JSON parser, preview-writes-nothing preparation) and
integration tests against the real binary (CSV preview → job → files;
JSON strict partial failure + retry).
