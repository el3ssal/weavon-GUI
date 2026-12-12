# Workflows (deeper steps, item 12)

Saved multi-step workflows run sequentially; the first failure (or a
tripped gate) stops the run and the remaining steps are reported
"skipped". Every step's outcome lands in the job's `result_json`
array: `{kind, status, error, output_path, truncated_*, loss_report,
result}`. `result` is the step-kind report described below (long text
capped at 128 Ki characters; the full text still lands in the step's
output file when it writes one).

## Step kinds

| Kind | What it does | Writes |
| --- | --- | --- |
| convert | Engine conversion with the Convert options its params name; loss report attached | output file |
| chunk | Engine chunking; `max_tokens` (512) + `overlap` | JSONL output |
| merge | Join Markdown documents (pure Rust) | output file |
| split | Split by heading level (pure Rust) | folder of parts |
| build | Plain batch build, never `--trust-config` | output folder |
| diff | Compare two documents (`--stats --exit-code`) | optional export file |
| lint | Engine lint diagnostics (JSON) | — |
| fmt | `fmt --check` only — a workflow never runs `fmt --write` | — |
| inspect | `inspect --json` / `--meta` / `--ast` / `--extensions` | — |
| audit | Conversion loss report for a target format | — |
| extract | Clean / LLM-Markdown / JSON extraction, optional scanned-PDF OCR | optional output file |
| ocr | Image OCR through the detected local Tesseract | optional output file |
| ai | AI edit proposal from a configured provider (or the offline stub) | optional output file, never over the input |

## Chunk overlap

`overlap` is now a stored step parameter. It must be smaller than
`max_tokens` (the engine exits 6 otherwise; the step fails earlier
with the app's own message). New chunk steps default to 64, the
engine/Chunk-page default. Workflows saved before item 12 have no
`overlap` field: they keep the old forced value **0**, including when
opened in the builder and re-saved without touching the field.

## Failure policy: report-only vs gate

Report steps (diff / lint / fmt / audit / extract) are **report-only
by default**: findings are shown in the step results and the workflow
continues. Each step can instead be set to **fail the workflow
(gate)**; the stored params carry the explicit flag
(`fail_on_diff`, `fail_on_findings`, `fail_on_scanned_pages`), and a
gate failure still carries the full report in `result`.

- **diff**: differing documents are a result, not an error. Only
  `fail_on_diff: true` turns "documents differ" into a step failure.
- **lint**: findings at/above `fail_on` (`error` | `warning` |
  `never`) gate only with `fail_on_findings: true`. With
  `fail_on: never` the gate can never trip.
- **fmt**: "would reformat" gates only with `fail_on_findings: true`.
- **audit**: the engine always runs `--fail-on=never` so the full
  loss report survives; the gate is judged from the report summary
  against `fail_on` (`dropped` | `degraded` | `any` | `never`). If
  the report cannot be parsed and a gate was requested, the step
  fails — an unprovable gate never passes silently.
- **extract**: image-only PDF pages (`scanned_pages`) gate only with
  `fail_on_scanned_pages: true`.

No gate turns on for workflows saved before item 12: every new field
is optional and defaults to the previous behaviour.

## AI steps and per-run consent

An AI step with a real provider sends the document text (up to
256 000 characters) to the user's configured endpoint with the user's
own key. That requires **explicit consent for each run**, granted in
the run dialog on the Workflows page. Consent is passed in memory
only: it is never stored in the saved workflow or in the job record,
so retrying a workflow job from History runs without consent and the
AI step refuses until the workflow is run (and approved) again from
the Workflows page. There is no silent network send from a saved
definition.

The built-in `local-stub` provider is offline and deterministic; it
needs no consent and its results are labelled as stub output. Either
way the proposal is written only to a chosen output file — accepting
an AI edit in place stays an interactive decision on the AI page, and
an AI step refuses `output_path` equal to its input.

## OCR inside workflows

- **ocr step**: image OCR through the detected local Tesseract
  (language validated against installed data).
- **extract step with scanned-PDF OCR**: uses only the backend-built
  fixed helper command (this app's own binary in `--weavon-ocr-page`
  mode, item 8). A saved workflow can toggle OCR and name a language;
  it can never supply a command.

## Deliberately not workflow steps (yet)

- **Mail merge** (item 9) and **project build / profiles** (item 10)
  write many files at once, and profile builds depend on a
  content-bound `weavon.yaml` trust grant that must be reviewed per
  run. Folding either into a saved workflow needs its own per-run
  review/consent design (planned files, trust state), so both stay on
  their own pages for now rather than gaining a silent bulk-write
  path through saved definitions.
