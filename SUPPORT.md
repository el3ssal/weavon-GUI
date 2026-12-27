# Support

## Getting help

- **Bugs and feature requests:** open an issue using the forms in
  `.github/ISSUE_TEMPLATE/` (bug report or feature request).
- **Questions about using the app:** open a *feature request* issue with the
  title starting `[Question]` — or use GitHub Discussions once enabled.
- **Security issues:** do **not** open a public issue. See `SECURITY.md` for
  private reporting.

## Before you ask

1. Check `README.md` (install steps, known limits) and `CHANGELOG.md`.
2. Check the open issues — your question may already be answered.
3. Include: app version or commit, Windows version, what you did, what you
   expected, what happened, and any error message or log.

## What is supported

- The latest published release only (currently v0.2.1). Pre-release CI
  artifacts from `main` are development builds and are not supported.
- Windows 10/11 64-bit. Linux/macOS builds are not provided.
- The bundled Weavon v0.3.3 engine (source pin; the v0.2.1 download bundles v0.3.2). Other engine versions are not supported.

## What is not supported

- The upstream Weavon engine itself — engine bugs belong at
  https://github.com/weavon/weavon/issues.
- Third-party OCR engines, AI providers, or TTS tools the user configures.
- Unsigned-installer SmartScreen prompts are expected (the installer is not
  code-signed yet) — click *More info* → *Run anyway*.

## Project status

The project is in active development; v0.1.0 was published on 2026-12-11.
Response times are best-effort; the maintainer is a full-time student.
