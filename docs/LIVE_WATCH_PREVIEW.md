# Live watch & preview (item 11)

Long-lived engine processes, owned by the backend outside the job
system (jobs have a fixed timeout and captured output; these run
until stopped). New **Live** page (20th page, en/ar) plus a live
preview toggle in the Editor.

## Watch

`weavon watch INPUT -o OUTPUT [-f FROM] [-t TO] --interval=MS [-s]`
converts now and again after each change to the input or anything
the conversion read (includes, templates, bibliographies…). A
failed pass keeps the last good output; the session card shows the
build count, the last `Built/Rebuilt … in N ms` line, the last
error, and a bounded log tail. Interval 50–60000 ms (engine
minimum 50, verified v0.3.0).

## Preview

`weavon preview FILE [-f FROM] --format=html|pdf|slides --port=0`
serves on 127.0.0.1 with reload-on-change. The app reads the URL
from stderr, validates it as exactly `http://127.0.0.1:<port>/`,
and opens it in the default browser itself — `--open` is never
passed, and the port is pinned to `0` (any free port). From the
Editor, cursor movement syncs the preview (`POST /sync`,
debounced) and the preview's visible line is read back
(`GET /cursor`); both calls are made by the backend to the
session's own validated port — the frontend never supplies a URL.
PDF preview reloads but has no scroll sync.

## Security review (before activation)

- **No token, no login upstream.** Any local process can read the
  served document while a preview runs. It binds loopback only
  and the engine rejects foreign `Host` headers (DNS-rebinding
  guard, verified live: 403), so other devices cannot reach it —
  but same-machine access is unrestricted. The UI states this
  before start; sessions are explicit-start, explicit-stop, and
  are killed on app exit.
- **Slides uses the network**: reveal.js loads from unpkg in the
  browser. It requires an explicit per-start acknowledgement in
  the UI and is refused by the backend without it.
- **Argv categories**: new strict `watch`/`preview` gates in
  `security::validate_argv`. Watch accepts the full hardening set
  (`--compat=native --no-config --offline --diagnostics=json`,
  `--data-dir`); preview accepts `--compat=native` only (the rest
  exit 6, verified live). `--once`, `--max-rebuilds` and `--open`
  are not on the allowlist at all; `--trust-config`, `--profile`,
  `--config`, `--output-dir`, fixed `--port` and stdout output
  (`-o -`) are refused in-category. Allowlist grew 94 → 96
  (`interval`, `port`, both value-restricted).
- **Lifecycle**: one live session per target (re-start returns
  the running session), stderr/stdout drained into a bounded log
  tail, stop kills the child and records the real exit code, a
  preview that announces a non-loopback URL is killed and marked
  failed, and `stop_all` runs on app exit (window close, tray
  Quit, OS exit request). No new Tauri capability permissions.
- Offline: `WEAVON_OFFLINE=1` rides on every spawn as usual;
  watch also gets `--offline`. Preview's loopback server is the
  feature itself, not engine network access.

## Deferred

- Embedded WebView preview (the browser is used instead; an
  in-app webview would need new capability surface).
- Watch over a whole folder / multiple outputs (engine watch is
  one input → one output; Library watch folders stay as-is).
- SSE/WebSocket cursor streaming (polling `GET /cursor` is used).
