# Diagrams & charts — `x_diagrams` / `x_charts` (item 14)

Convert and the Editor preview can now draw diagram and chart code
blocks to SVG through the engine's native reader extensions. Both
are **opt-in per conversion/preview** and off by default; without
them the blocks stay code blocks, exactly as before.

## What the engine does (verified live, v0.3.0, 2026-12-10)

Probed against the pinned local binary, no network used:

- The extensions are native-only and enabled per conversion with
  the reader spec (`-f markdown+x_diagrams+x_charts`). They render
  for `markdown`, `commonmark`, `commonmark_x`, `gfm`,
  `markdown_mmd` and `markdown_github`. `markdown_strict`,
  `markdown_phpextra` and the `md` alias accept the suffix but
  draw nothing, so the app refuses the toggles there with a clear
  message instead of a silent no-op.
- **Diagrams**: `mermaid` (flowchart, sequence, er, class, state,
  gantt), `dot`/`graphviz` and `d2` fences render to generated
  SVG. An unsupported Mermaid type keeps the code block and warns
  `W_DIAGRAM_UNSUPPORTED` (diagnostics JSON, exit 0).
- **Charts**: `chart` / `weavon-chart` fences (also `{.chart}`)
  with a YAML or JSON spec — `bar`, `line`, `scatter`, `area` —
  from inline `data:`/`series:` or an external `source:`/`file:`
  (CSV/TSV/XLSX/JSON) resolved inside the input document's folder;
  absolute paths and escapes outside that root are refused by the
  engine. A bad spec keeps the block and warns
  `W_CHART_UNSUPPORTED`.
- Output SVG is always engine-generated, never passed through:
  labels are XML-escaped (a `<script>` label renders as text) in
  HTML, PDF and DOCX (rasterised there) alike. Arabic labels
  render in SVG and PDF (acceptance fixture in
  `engine_integration.rs`).
- `--sandbox` blocks external chart sources
  (`W_CHART_UNSUPPORTED: … blocked in sandbox mode`) but also
  blocks local resources generally — verified: `--embed-resources`
  then fails to embed a local image
  (`W_COULD_NOT_FETCH_RESOURCE`). See the security decision below.

## Security decision: external chart data is a separate opt-in

Enabling charts on an untrusted document must not silently embed
CSV/XLSX data from the document's folder into the output (which
the user may then share). Sandboxing every chart conversion would
also break legitimate local resources (above), so instead:

- **Diagrams** and **inline-data charts** need only their own
  toggle — they read nothing outside the document.
- **External chart data** (`source:`/`file:`) needs a second,
  explicit consent in Convert ("Allow charts to read data files
  beside the document", warning always visible while charts are
  on). Without it, the backend pre-scans the document and
  **refuses** the conversion, naming the chart block's line.
- The scan is fail-closed: it recognises every form verified to
  resolve in the engine — bare/quoted/YAML-explicit keys, the
  `file:` alias, JSON specs — and any `\u`/`\x`/`\U` escape in a
  chart block (escape-obfuscated keys such as `"sour\u0063e"`
  resolve in the engine; a label containing an escape is refused
  too — rename it or consent). Chart examples inside a longer
  outer fence are skipped. An unreadable or >32 MiB input is
  refused rather than converted unscanned. The check runs at
  submit and again in the worker (the file may change; retries
  re-enter there).
- **Previews never consent**: the Editor preview refuses external
  chart blocks (their root would be a temp dir anyway) and says to
  use Convert with its consent. Workflow convert steps take the
  same three booleans as params (`diagrams`, `charts`,
  `chart_external_sources`), absent = off, same scan.

The `+x_…` suffixes are built by the backend from booleans only:
the user format token still rejects `+`
(`security::validate_format_token`), and the argv gate
(`validate_input_format_spec`) accepts only a Markdown-family base
plus `+x_diagrams`/`+x_charts`, each once. No other extension can
be smuggled through a format field, and the flag allowlist is
unchanged (98).

## Where it shows

- **Convert**: two toggles in the options panel (disabled with an
  explanation for non-Markdown-family input), the nested
  external-data consent, presets round-trip all three booleans.
  Engine warnings (`W_DIAGRAM_UNSUPPORTED`, `W_CHART_UNSUPPORTED`,
  …) arrive as structured diagnostics in the job result: a count
  pill on the file row and the full list (code, message,
  line:col, help) in the job log.
- **Editor**: Diagrams/Charts checkboxes on the preview card;
  the preview renders as `markdown` while either is on (the `md`
  alias draws nothing), diagnostics list above the preview. The
  generated SVG only ever appears inside the sandboxed preview
  iframe (`sandbox=""`) — it is never injected into the app DOM.

## Deferred

- Reader preview toggles (the backend `render_preview` already
  accepts the booleans and returns diagnostics; the Reader UI
  does not expose them yet).
- Live preview (`weavon preview` session) and project builds keep
  diagram/chart fences as code blocks; the engine's build-time
  auto-enable of diagrams under `--trust-config` is not exposed.
