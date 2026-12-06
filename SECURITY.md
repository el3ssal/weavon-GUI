# Security policy

## Supported versions

weavon-GUI has not published a release yet. Once releases exist, security
fixes will be provided for the latest released version only. Pre-release
builds (CI artifacts from `main`) are not supported for security fixes —
update to the latest release.

| Version | Supported |
| ------- | --------- |
| (no release yet) | — |

## Reporting a vulnerability — private only

**Do not open a public issue, pull request, or discussion for a security
vulnerability.** Public disclosure puts users at risk before a fix exists.

Report privately through one of these channels (in order of preference):

1. **GitHub private vulnerability reporting** — once enabled by the owner
   (Settings → Code security and analysis → *Private vulnerability
   reporting*), use the *Report a vulnerability* button on the Security tab
   of https://github.com/el3ssal/weavon-GUI. **Status 2026-12-06: not yet
   enabled — owner action required** (see `docs/OWNER_ONLY_SETTINGS.md`).
2. **Email the owner directly** — Ahmed Ashraf Elassal. (No public security
   contact address is published yet; the owner will add one when the
   repository goes public.)

Include: a description of the issue, the affected version or commit, steps to
reproduce, the impact you believe it has, and any suggested fix. Do not
include exploits against live systems, and do not access or modify other
people's data while investigating.

## What happens after you report

- The report is acknowledged as soon as possible (target: within 3 days).
- The issue is triaged, reproduced, and fixed on a private branch.
- A fix is released and a public advisory is published (GitHub Security
  Advisory) after users have a patched version available.
- Credit is given to the reporter if they want it.

## Scope

In scope: the weavon-GUI application code (Rust core, Tauri app crate,
frontend, installer/NSIS template, GitHub Actions workflow), the bundled
Weavon sidecar invocation, secret handling (OS keyring), and the SQLite store.

Out of scope: the upstream Weavon engine itself — vulnerabilities in the
engine should be reported to https://github.com/weavon/weavon/security.
Vulnerabilities in third-party dependencies are in scope when they affect
weavon-GUI; they are usually fixed by upgrading the dependency.

## Security design (summary)

- The engine is invoked via argv arrays only; paths and flags are validated
  in Rust; no shell execution, no auto-run of Lua filters or untrusted
  scripts.
- Least-privilege Tauri capabilities; preview HTML is sandboxed.
- AI provider keys are stored in the OS keyring, never in plaintext settings,
  the database, or logs.
- No telemetry. No secrets in the repository, workflow files, or CI logs.
- See `docs/SECURITY_REVIEW.md` for the audit record.
