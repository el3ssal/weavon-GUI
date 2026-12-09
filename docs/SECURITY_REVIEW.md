# weavon-GUI — Security Review & Environment Identification

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06
**Reviewer:** Muse (static review only — no build, no test, no push was run for the
review itself)
**Commit reviewed:** `3d83b69c24db4f0c38dbf889fae29d0a4a563566` ("Phase 0: scaffold weavon-GUI…")
**Author:** Muse <muse@local>, 2026-12-05 22:09:43 +0000

> **Note on this copy.** This is the repository copy of the review. Internal
> platform details and the verbatim text of platform notices are deliberately
> kept out of this file, by the owner's decision. The full audit record is
> retained outside this repository. Nothing in this review bypasses any
> security gate, and no system-level change was made.

---

## 1. Environment identification

- Development runs on a **cloud VM provided by the Muse platform**, not on the
  owner's personal Windows machine.
- **No filesystem access to the owner's personal machine was found.** The mount
  table was checked: no Windows, SMB/CIFS, or NFS mounts, and no device mounts.
  All project files live in the platform workspace only.
- The only channels through which anything reaches the owner's machine are the
  ones he opens himself: files he uploads in chat, the Muse browser extension
  when he asks for browser work, and connectors he authorized (e.g. GitHub).
  No personal files were inspected.
- (Limit of this claim: it rests on the observed mount table, environment, and
  filesystem — not on an audit of the whole platform.)

## 2. Safety-scanner report — read this first

### 2a. The build agent's earlier claim — original notice NOT available

The Phase 0 build coordinator (report 2026-12-06 00:22 EET) stated that the
scaffolded project content had failed a platform execution-risk check and
refused to run `npm install` / `cargo test` / `tauri build` / push. Everywhere
reachable was searched for the original notice behind that claim:

- the conversation context,
- the coordinator's full final report,
- the subagent records,
- the approval/permission history,
- the implementation tracker.

**Result: the original warning text is NOT available.** It appears nowhere
accessible — only the coordinator's paraphrase exists. So, honestly:

1. Original warning text: **NOT AVAILABLE — not guessed.**
2. Issuing tool/system: **UNKNOWN.**
3. Rule ID / Warning ID: **NONE known.**
4. Files/paths that caused it: **NOT IDENTIFIED** by any source available
   (the coordinator said only "the scaffolded project content", generally).
5. Severity level: **UNKNOWN / not stated anywhere accessible.**
6. Operation blocked (per the coordinator's paraphrase): Build, Test **and**
   Push (`npm install`, `cargo test`, `tauri build`, push). Note: no push was
   actually attempted — no remote is configured on the local repo, and no push
   tool call for weavon-GUI exists in the approval history.
7. Source (script / dependency / workflow / other): **UNKNOWN.** The static
   review (§3) found no malicious script, dependency, or workflow content —
   but that is a review of file contents, not a verdict on the flag, and it is
   not presented as one.

### 2b. A notice received during this review — paraphrased, not quoted

While preparing a backup of the commit for this review, a same-pattern platform
notice was received on that operation. Its full text is **not reproduced here**,
by the owner's decision; it is kept in the local audit record outside this
repository. In substance, the notice:

- flags tool results that can run code during ordinary processing (project
  content can carry hooks and executables), even when they contain no
  instructions;
- prohibits running, cloning, checking out, extracting, unpacking, applying,
  installing, building, testing, importing, loading, or sourcing the flagged
  content; opening it in an editor; running git or package-manager commands
  inside it; and copying or moving it into home, config, a repository, PATH,
  or tools;
- forbids making exceptions or assessing the content's safety unilaterally,
  and requires asking the owner in plain words before any prohibited action;
- states no rule ID, no severity level, and no named scanner product, and
  attributes the flag to no specific script, dependency, or workflow.

The backup file concerned was left untouched after the notice; it was not used,
copied, or opened, and the commit in this repository does not depend on it.

### 2c. What this means for the push decision

- The coordinator's refusal and the notice above are consistent with one
  mechanism: tool results delivering executable project content get flagged,
  and the flag blocks executing / pushing that content until the owner
  explicitly approves.
- This review **does not claim the scaffold is malicious, and does not claim
  it is safe.** The static review (§3) describes what the files contain; the
  go/no-go on processing them is the owner's, in plain words, after reading
  this report.

---

## 3. Static security review of commit `3d83b69`

Method: read-only. `git show --stat`, `git status` (clean), direct reads of every
text file, pattern scans for secrets and dangerous commands, SHA-256 verification
against the official release `SHA256SUMS.txt` (downloaded fresh 2026-12-06).
**No build, test, install, or push was executed.** Disk files equal the commit
(clean working tree).

### 3a. File list — 49 files, 1,248 insertions, 0 deletions (new repo)

| Group | Files |
|---|---|
| Scaffold (official `create-tauri-app@4.7.5`, react-ts template) | `package.json`, `index.html`, `vite.config.ts`, `tsconfig.json`, `tsconfig.node.json`, `src/main.tsx`, `src/App.tsx`, `src/App.css`, `src/vite-env.d.ts`, `src/assets/react.svg`, `public/tauri.svg`, `public/vite.svg`, `.vscode/extensions.json`, `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/.gitignore`, `.gitignore`, 16 default Tauri icon files |
| Project docs (written during audit/Phase 0) | `README.md`, `THIRD_PARTY_NOTICES.md`, `docs/ENGINE_AUDIT.md`, `docs/DESIGN_REFERENCES.md`, `docs/IMPLEMENTATION_PLAN.md`, `docs/ENGINE_PIN.md`, `src-tauri/binaries/README.md` |
| CI | `.github/workflows/windows.yml` (89 lines) |
| Fixtures | `fixtures/sample.md`, `fixtures/malformed.md`, `fixtures/تقرير اختبار Weavon.md` (Arabic filename) |
| Vendored binary | `src-tauri/binaries/weavon-x86_64-unknown-linux-gnu` (13,695,232 bytes, Linux) |

### 3b. Per-file summary (security-relevant)

- **Scaffold code is the stock template.** `src/App.tsx` is the default Tauri
  welcome page (a `greet` demo command, logos linking to vite.dev / tauri.app /
  react.dev with `target="_blank"`). `src-tauri/src/lib.rs` contains only that
  `greet` command. `main.rs` is the standard 6-line entry point.
  The real UI, adapter, SQLite, and job manager **do not exist yet** — they are
  Phase 0 continuation work, not in this commit.
- **`src-tauri/build.rs`** (3 lines): only `tauri_build::build()`. No custom
  commands, no downloads, no code generation beyond Tauri's own.
- **`src-tauri/Cargo.toml`**: `tauri = "2"`, `tauri-plugin-opener = "2"`,
  `serde`, `serde_json`, `tauri-build = "2"`. No network, crypto, or shell
  crates. Release profile: `lto = true, codegen-units = 1, opt-level = 3,
  panic = "abort", strip = true` (standard size settings).
- **`vite.config.ts`**: stock Tauri template — dev server port 1420, HMR,
  `src-tauri` excluded from watching. No proxy, no external host, no injected
  script.
- **`src-tauri/capabilities/default.json`**: only `core:default` and
  `opener:default`, window `main`. Least-privilege as scaffolded. No filesystem,
  shell, dialog, or process permissions granted.
- **`tauri.conf.json`**: `productName`/`title` "weavon-GUI", identifier
  `com.el3ssal.weavon-gui`, 1280×800 window, restrictive CSP
  (`script-src 'self'`, no `unsafe-eval`), `externalBin: ["binaries/weavon"]`,
  NSIS `downloadBootstrapper` for WebView2. No `shell` scope, no plugins beyond
  opener.
- **`package.json` scripts**: `dev` (vite), `build` (`tsc && vite build`),
  `preview`, `tauri`. **No `preinstall` / `postinstall` / `prepare` hooks** —
  nothing runs automatically on `npm install`.
- **`.gitignore`**: ignores `node_modules`, `dist`, `target`, `.env*`, `*.pem`,
  `*.key`, `credentials*.json`, `secrets/`, `*.db`. It deliberately un-ignores
  the vendored Linux engine binary (documented exception).
- **Docs / README**: accurate except two aspirational inaccuracies, fixed in
  the follow-up commit (see §7): the README layout section listed adapter/db/
  jobs files as if present, and `THIRD_PARTY_NOTICES.md` listed `rusqlite` as
  vendored although it is not yet a dependency.
- **Fixtures**: benign Markdown test files (English + Arabic, one deliberately
  malformed). No scripts.
- **Vendored binary**: the extracted Linux `weavon` v0.2.0 binary. Its SHA-256
  (`291b1436…3b8f`, verified) matches `docs/ENGINE_PIN.md`; the tarball it
  came from (`7d85443c…9590`, verified against the official `SHA256SUMS.txt`)
  matches the release. The Windows zip hash in the workflow/pin
  (`8c90513a…a1ea`) also matches the official sums file. The binary itself
  cannot be statically reviewed by reading — its provenance is the verified
  hash chain to the official GitHub release. Keeping a 13.7 MB binary in git
  is a deliberate, documented choice; the Windows binary is NOT vendored
  (downloaded + hash-checked by CI instead).

### 3c. GitHub Actions workflow review (`.github/workflows/windows.yml`)

- Triggers: push to `main`, PRs to `main`, `workflow_dispatch`. **No release
  publishing anywhere in the file.**
- Steps: checkout, setup Node 24, setup Rust, `npm ci`, `npm run build`,
  `cargo test`, download pinned Weavon Windows zip + SHA-256 check (build FAILS
  on mismatch), `npm run tauri build`, upload `.exe` (NSIS) + `.msi` artifacts
  (`if-no-files-found: error`).
- Actions used: `actions/checkout`, `actions/setup-node`,
  `dtolnay/rust-toolchain`, `actions/upload-artifact` — official, pinned to
  commit SHAs in the follow-up commit (see §7).
- No secrets referenced, no `curl | sh`, no `irm | iex`, no inline credentials.
- **Findings (fixed in the follow-up commit, see §7):**
  1. **BUG — wrong extract path:** the zip's `weavon.exe` lives at
     `weavon-v0.2.0-x86_64-pc-windows-msvc/weavon.exe` (verified by listing the
     downloaded zip 2026-12-06), but the first version of the workflow copied
     from `weavon-engine/weavon.exe`. The CI build would have failed at that
     step.
  2. **No explicit `permissions:` block** — the workflow relied on the default
     `GITHUB_TOKEN` permissions. Fixed with `contents: read` + `actions: read`.
  3. Actions pinned by major tag, not SHA — fixed by SHA-pinning (see §7).
  4. No code signing is configured (documented in the file; unsigned installers
     will show a SmartScreen prompt — not faked, correctly disclosed).

### 3d. Secrets / sensitive-data scan

Pattern scan over the whole commit (excluding `.git`, images, and the vendored
binary) for API keys, tokens, passwords, private keys, `ghp_`/`github_pat_`,
`AKIA…`, `sk-…`, bearer tokens: **no real secrets found.** Matches were only the
words "token" in docs (design tokens, token estimates) and `.gitignore` comments.
No `.env`, `.pem`, `.key`, or credentials file exists in the commit.

### 3e. Dangerous-command scan

Scan for `curl|sh`, `irm|iex`, `Invoke-Expression`, `rm -rf /`, `sudo`,
`chmod +x`, `eval(` across `*.yml`/`*.json`/`*.ts`/`*.tsx`/`*.rs`/`*.md`:
**no hits.** The only network fetch in the repo is the workflow's
`Invoke-WebRequest` of the pinned release zip, hash-checked before use.

### 3f. Verdict of the static review

- No malicious code, no secret, no suspicious dependency, no dangerous hook was
  found in commit `3d83b69` by this read-only review. The content is the stock
  Tauri template + audit docs + a pinned CI workflow + a hash-verified engine binary.
- Two real defects were found (workflow extract path — build-breaking;
  missing `permissions:` block) plus doc inaccuracies (README future-state
  listing, `authors = ["you"]`, rusqlite listed early). All were fixed in a
  follow-up commit (see §7); none is evidence of malice.
- This verdict describes **file contents only**. It does not override the
  execution-risk notice in §2b, and it is not a safety clearance to execute,
  build, test, or push the content. That decision is the owner's.

---

## 4. Commit preservation

- Commit `3d83b69` is intact in the local repo (`git cat-file -t` → `commit`;
  working tree clean at review time; no remote configured; nothing pushed).
- A backup bundle file was created outside the repository and verified at the
  time; it is now subject to the §2b notice: left untouched, not used, not
  opened. The commit in `.git` does not depend on it.

## 5. Files still needing handling

1. `.github/workflows/windows.yml` — fixed in the follow-up commit (§7), except
   that CI cannot run until `package-lock.json` exists (see §8).
2. `README.md` — layout/persistence corrected (§7); Tauri version wording
   corrected (§8).
3. `src-tauri/Cargo.toml` — `authors` placeholder fixed (§7).
4. `THIRD_PARTY_NOTICES.md` — dependency list corrected (§7); exact resolved
   versions recorded (§8).
5. `src/App.tsx` — still the stock demo page; the real Home/Convert/Reader/
   Compare UI is not built yet.
6. `src-tauri/src/` — adapter, capability registry, SQLite, job manager not built yet.
7. `src-tauri/binaries/` — see the vendored-binary recommendation in §7c.
8. The flagged backup bundle file — keep untouched or delete, per the owner.
9. Linux build deps — **deferred indefinitely per the owner** (no `libzstd1`
   downgrade, no forced installs, no system-level changes).

## 6. Safe plan to complete Phase 0

1. **No push, no build, no test** until the owner approves in plain words after
   reading §§2–3.
2. Fixes go in as **new commits** (never rewrite `3d83b69`); push `main` to
   `el3ssal/weavon-GUI` only via the GitHub connector after approval, and verify
   by reading the repo back.
3. Windows CI becomes the build path: the first CI run will surface the (fixed)
   workflow's real result; no release is published from CI.
4. On the dev VM, continue only work that needs no execution of flagged content:
   docs, design tokens as pure files, and code review. `npm install`, `cargo
   test`, and `tauri build` stay paused until approved; the Linux desktop build
   stays deferred regardless.
5. Then: design system + app shell (Home/Convert/Reader/Compare) → Rust adapter
   + capability registry + SQLite + jobs → first end-to-end conversion slice
   with real tests → report with real results and real Windows screenshots
   from CI/Windows (never faked).

---

## 7. Addendum — authorized static fixes (2026-12-06, applied under the owner's written scope)

The owner authorized static review + corrective edits on the original repo
(2026-12-06 01:03 EET), explicitly excluding the flagged bundle, any gate
bypass, system changes, `npm install`/`npm ci`/`cargo test`/`tauri build`,
push, and releases. Commit `3d83b69` was preserved untouched; all fixes below
went into the new commit that follows it (see `git log`).

### 7a. Fixes applied

1. **`.github/workflows/windows.yml` — extraction path fixed.** The workflow
   now copies from
   `weavon-engine/weavon-v$env:WEAVON_VERSION-x86_64-pc-windows-msvc/weavon.exe`
   (the real layout inside the zip, verified by listing the downloaded archive)
   with a `Test-Path` guard that fails the build if the exe is not there.
2. **Least-privilege permissions added:** `permissions: contents: read` +
   `actions: read` (checkout needs the first; setup-node's npm cache restore
   needs the second; cache *save* needs `actions: write`, deliberately not
   granted — a failed save only warns). No write permission anywhere.
   Artifact upload uses the runner's runtime token, so it works read-only.
3. **Actions pinned to commit SHAs** (SHAs resolved via the GitHub API,
   2026-12-06; tag shown in a trailing comment next to each SHA):
   `actions/checkout@11d5960a…` (v4), `actions/setup-node@49933ea5…` (v4),
   `dtolnay/rust-toolchain@39008827…` (stable),
   `actions/upload-artifact@ea165f8d…` (v4).
4. **Rust toolchain pinned:** `toolchain: "1.100.1"` (the stable release
   verified on the dev VM on 2026-12-06). Node stays at major version 24.
5. **`src-tauri/Cargo.toml`:** `authors = ["you"]` →
   `authors = ["Ahmed Ashraf Elassal"]` (no email invented — none is on file).
6. **`README.md`:** layout section now describes the actual files
   (`lib.rs`, `main.rs` only; adapter/jobs/db/security marked as Phase 0
   work), and the persistence row no longer claims `db.rs` exists.
7. **`THIRD_PARTY_NOTICES.md`:** dependency list corrected to the actual
   current dependencies (Tauri 2, plugin-opener, @tauri-apps/api/cli/
   plugin-opener, React 19, Vite 8, @vitejs/plugin-react 6, TypeScript ~6.0.3,
   @types/*, serde/serde_json). `rusqlite` moved to "Planned (not yet a
   dependency)" — the earlier claim that it was vendored was incorrect.
8. **`docs/SECURITY_REVIEW.md` (this file):** added this addendum.

### 7b. Findings from the verification steps (2026-12-06)

- **`package-lock.json` was missing.** `npm ci` requires a lockfile; none
  existed in the repo, so the workflow's `npm ci` step could not run until one
  was committed. The workflow kept `npm ci` (with an explanatory comment)
  rather than silently falling back to `npm install`, which would drop
  reproducibility. Resolved by the lockfile step in §8.
- **`src-tauri/Cargo.lock` was also missing.** Cargo generates it on first
  build/test; until it exists and is committed, Rust dependency versions are
  not pinned. Resolved by the lockfile step in §8.
- **Tauri sidecar verified.** `tauri.conf.json` declares
  `externalBin: ["binaries/weavon"]`; the vendored Linux file is correctly
  named `weavon-x86_64-unknown-linux-gnu`, and the workflow now places the
  Windows binary at `weavon-x86_64-pc-windows-msvc.exe` — both match the
  `<name>-<target-triple>[.exe]` convention. `bundle.targets` stays `"all"`
  deliberately (a Windows-only list would break Linux dev builds).
- **No active git hooks.** `.git/hooks/` contains samples only, so the fix
  commit ran no hook code.

### 7c. Vendored Linux binary — recommendation (no removal done)

**Recommendation: keep the current binary in place; do not vendor any further
binaries — fetch future engine versions at setup time with a SHA-256 check,
like the Windows CI path already does.**

Reasoning: removing the binary in a new commit would not shrink the repo —
the 13.7 MB blob stays in history inside `3d83b69`, and removing it from
history would require rewriting that commit, which the owner forbade. The real
choice is about future versions: download-at-setup keeps clones small and
puts hash verification at fetch time, at the cost of requiring network access
on first setup. Keeping the current binary avoids churn and keeps offline dev
setup working. No removal was performed; the `.gitignore` exception stays as is.

---

## 8. Addendum — lockfiles, Tauri version correction, `cargo test` review (2026-12-06)

Authorized scope (owner, 2026-12-06): generate the two lockfiles only
(`npm install --package-lock-only --ignore-scripts --no-audit --no-fund` and
`cargo generate-lockfile --manifest-path src-tauri/Cargo.toml`), clean up this
document, correct the Tauri version wording, review the `cargo test` step, and
commit as a new commit. No push, no `npm ci`, no `cargo check`/`cargo test`,
no `tauri build`, no CI runs, no releases, no system-level changes. No security
gate appeared during the authorized commands.

### 8a. Lockfiles created

| File | Size | Result |
|---|---|---|
| `package-lock.json` | 37,806 bytes | Created by `npm install --package-lock-only --ignore-scripts --no-audit --no-fund` (exit 0, "up to date in 33s"). No lifecycle scripts ran; no `node_modules` installed; `package.json` unchanged. Lockfile version 3. |
| `src-tauri/Cargo.lock` | 113,809 bytes | Created by `cargo generate-lockfile --manifest-path src-tauri/Cargo.toml` (exit 0, "Locking 442 packages to highest Rust 1.100.1 compatible versions"). No compilation, no tests. |

Resolved versions (read from the lockfiles, 2026-12-06):

- Rust: `tauri` **2.13.0**, `tauri-build` 2.8.0, `tauri-plugin-opener` 2.7.3.
- Frontend: `react` / `react-dom` 19.3.1, `vite` 8.4.1, `typescript` 6.0.3,
  `@tauri-apps/cli` 2.13.0, `@tauri-apps/api` 2.13.0, `@vitejs/plugin-react` 6.3.1.

### 8b. Tauri version wording — corrected

`tauri = "2"` in `src-tauri/Cargo.toml` is a **compatible-range requirement**
(`>=2.0.0, <3.0.0`), not an exact pin to 2.13.0. The earlier wording ("Tauri
2.13, pinned") was inaccurate and has been corrected wherever it appeared
(`README.md`, `docs/IMPLEMENTATION_PLAN.md`): the version in use is **2.13.0
as resolved in `src-tauri/Cargo.lock`** — which is also the latest stable that
existed at audit time — while the manifest requirement stays the `2` range.
The exact pin lives in the lockfile, not in `Cargo.toml`. (NOT Tauri 3 alpha.)

### 8c. `cargo test` step review (Windows workflow)

The workflow step is:

```yaml
- name: Rust tests
  run: cargo test --locked --manifest-path src-tauri/Cargo.toml
```

Review result: **correct path.** From the workflow's default working directory
(repo root), `src-tauri/Cargo.toml` is the crate manifest (`package.name =
"weavon-gui"`). `--locked` was added in this round: it makes the run fail if
`Cargo.lock` is out of date with `Cargo.toml`, so CI uses exactly the pinned
versions. Note: no Rust tests exist yet (only the template `greet` command),
so this step currently runs zero tests — real tests land with the adapter and
job manager in Phase 0.

### 8d. Documentation cleanup in this round

- This file was rewritten as the repository copy: the verbatim platform notice,
  its call ID, and internal runtime/platform paths were removed; the technical
  findings, the honest "original notice not available" statement, and the
  paraphrased prohibition were kept. The full pre-cleanup version is retained
  outside the repository in the owner's local audit record.
- `THIRD_PARTY_NOTICES.md`: removed a stale local temp path and recorded the
  exact resolved dependency versions from the lockfiles (§8a).

### 8e. Remaining blockers (after this round)

1. Push/build/test still gated on the owner's explicit approval after review.
2. Linux desktop build deferred indefinitely (no `libzstd1` downgrade, no
   forced installs, per the owner).
3. The flagged backup bundle file is still untouched; the owner decides keep
   or delete.
4. No Rust tests exist yet; the `cargo test` step currently runs zero tests.
