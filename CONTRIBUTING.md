# Contributing to weavon-GUI

Thank you for considering a contribution. weavon-GUI is an independent
open-source Windows document workspace built around the upstream Weavon engine
(https://github.com/weavon/weavon). It is not affiliated with or endorsed by
the upstream Weavon maintainers.

> **Status:** the repository is private while the first public release is being
> prepared. These guidelines apply once the repository is public. Until then,
> contributions happen by owner invitation only.

## How to contribute

1. **Check first.** Read `README.md`, `docs/IMPLEMENTATION_PLAN.md`, and the
   open issues. If your idea is not covered, open an issue before writing
   code — especially for new features, dependency changes, or anything that
   touches security, the engine, or the installer.
2. **Fork and branch.** Fork the repository, create a descriptive branch from
   `main` (`feat(reader): outline navigation`, `fix(engine): ...`,
   `docs(...)`). Do not commit directly to `main`.
3. **One logical change per pull request.** Keep diffs small enough to review.
4. **Follow the existing architecture.** Shared logic belongs in the
   platform-neutral Rust core (`src-tauri/core/`); the Tauri app crate
   (`src-tauri/src/`) is a thin command layer; the frontend is React +
   TypeScript. Do not introduce Windows-only dependencies into the shared core.
5. **Verify engine capabilities.** Never assume a Weavon feature exists:
   verify it by running the real pinned binary (`docs/ENGINE_AUDIT.md`,
   `docs/ENGINE_PIN.md`). Never advertise a feature the installed engine does
   not confirm.
6. **Test.** Add or update tests for every behaviour change. See "Checks"
   below — a PR that fails them will not be merged.
7. **Document.** Update the relevant docs and `CHANGELOG.md` (under
   `Unreleased`). Update `THIRD_PARTY_NOTICES.md` when adding a dependency.
8. **Open the PR** using the pull-request template. Describe what changed,
   why, and the evidence (tests, build results).

## Checks (must pass)

```bash
npm run build                      # tsc + vite build
CARGO_BUILD_JOBS=1 cargo test -p weavon_gui_core --locked \
  --manifest-path src-tauri/Cargo.toml -- --test-threads=1
cargo clippy -p weavon_gui_core --locked --all-targets \
  --manifest-path src-tauri/Cargo.toml   # 0 warnings
cargo fmt --all --check --manifest-path src-tauri/Cargo.toml
```

The Windows CI workflow (`.github/workflows/windows.yml`) also runs the
frontend checks, Rust tests, and the full Tauri build (NSIS + MSI). A PR is
not complete until CI is green.

## Coding rules

- Rust: argv arrays only for subprocesses — never shell strings, never
  `shell=true`, never string-interpolated commands. Validate every path and
  flag before execution. No auto-run of Lua filters or untrusted scripts.
- TypeScript: typed `api.ts` wrappers for every Tauri command; no untyped
  `invoke` calls from pages. Every page needs empty / loading / error /
  disabled / success states. No dead buttons.
- i18n: every user-visible string needs both `en` and `ar` keys; respect RTL.
- Design: follow the tokens in `docs/DESIGN_REFERENCES.md` (dark `#17171A` /
  light `#FAFAF8`, violet-indigo accent). No generic admin-dashboard styling.
- No secrets, tokens, or API keys in code, tests, fixtures, or logs. AI
  provider keys belong in the OS keyring only.
- Never claim a feature works unless you tested it. GUI behaviour can only be
  verified on Windows; say so when that is the case.

## Reporting bugs and requesting features

Use the issue forms (`.github/ISSUE_TEMPLATE/`): bug report or feature
request. Include steps to reproduce, expected vs actual behaviour, the app
version (or commit), Windows version, and logs where relevant. Security issues
are **not** filed publicly — see `SECURITY.md`.

## License

By contributing, you agree that your contributions are licensed under the
project's license (see `docs/LICENSE_RECOMMENDATION.md` — the owner chooses
the final license; until a `LICENSE` file exists, contributions are accepted
under the terms stated there). You must own the rights to what you submit, or
have permission to submit it. The upstream Weavon engine is a separate project
under MIT OR Apache-2.0 and is not part of this repository's license grant.
