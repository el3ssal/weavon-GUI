# Testing

## Frontend (no extra dependencies)

- `npm test` — Node 24's built-in test runner over `tests/*.test.ts`
  (pure modules: `src/diff.ts`, `src/find.ts`, `src/errors.ts`, plus
  en/ar i18n key parity). TypeScript sources are imported directly;
  Node strips types.
- `npm run check:contract` — `scripts/check-contract.mjs` compares
  the Tauri commands registered in `src-tauri/src/lib.rs`
  (`generate_handler!` + `#[tauri::command]` parameter names) with
  the `invoke(...)` call sites in `src/api.ts`. Tauri expects
  camelCase argument keys for snake_case Rust parameters; a
  snake_case key is silently ignored, which once left 21 commands
  unreachable (see CHANGELOG 2026-12-10). DTO fields inside a single
  `req` argument are serde's domain (snake_case) and out of scope.
- Both run inside `npm run build`, so the Windows CI workflow
  enforces them with no workflow-file change.

## Rust

- `cargo test --locked --manifest-path src-tauri/Cargo.toml` (CI;
  the app crate needs Windows/WebView2, the core crate also tests
  on Linux: `--manifest-path src-tauri/core/Cargo.toml`).
- `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  runs in the Windows CI workflow after the formatting check and
  fails the build on any warning.
