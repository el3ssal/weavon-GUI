# Branch protection for `main` — settings the owner must enable

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


> Status 2026-12-06. These settings **cannot** be enabled from here: the
> connector's read tools expose no branch-protection API, and writes are
> blocked (403). The owner must enable them in the GitHub web UI.
> Path: https://github.com/el3ssal/weavon-GUI/settings/branches → *Add branch
> protection rule* (or *Add rule* under Rulesets — use the classic
> *Branch protection rules* section unless the owner prefers rulesets).

## Recommended rule for branch `main`

| Setting | Value | Why |
| --- | --- | --- |
| Branch name pattern | `main` | Protects the default branch only; feature branches stay flexible. |
| Require a pull request before merging | **On** | No direct pushes to `main` — every change arrives as a PR, reviewable and revertable. (This is also a standing rule of the delegation: the agent must never push directly to `main`.) |
| Require approvals | **0 while solo** (see note) | Ahmed is currently the only maintainer. GitHub does not count self-approval, so requiring 1 approval would make his own PRs unmergeable. Set to 0 now; raise to 1 when a second maintainer exists. |
| Dismiss stale pull request approvals when new commits are pushed | On | A review must cover the final code, not an earlier version. |
| Require review from Code owners | On | `.github/CODEOWNERS` lists `@el3ssal` for all paths, so every PR requests his review. |
| Require status checks to pass before merging | **On** — check: `Build Windows (.exe + .msi + portable zip)` | The Windows build is the only compile check for the Tauri app crate. A PR must not merge with a broken Windows build. (The check name is the job name in `.github/workflows/windows.yml`;
corrected 2026-12-11 — verify the live rule in Settings → Branches
uses exactly this name.) |
| Require branches to be up to date before merging | On | Merging only code that was tested against the latest `main`. |
| Require conversation resolution before merging | On | Review comments cannot be left unanswered. |
| Require signed commits | **Off for now** | Ahmed pushes from his PC without signing set up; enabling this would block his pushes. Revisit if he sets up commit signing. |
| Require linear history | Off | Merge commits from PRs are fine; keep history readable via squash or rebase at merge time (owner's choice per PR). |
| Allow force pushes | **Off** (deny) | History rewrites on `main` are forbidden by the delegation. |
| Allow deletions | **Off** (deny) | `main` must never be deletable. |
| Lock branch | Off | The owner must still be able to merge. |

## Do not allow bypassing

- The settings above should apply to everyone, including administrators,
  **except** that the owner needs a way to recover from a bad rule. The
  practical solo-maintainer setup: leave *"Do not allow bypassing the above
  settings"* **unchecked for now** (Ahmed is the only admin), and rely on the
  discipline of using PRs. Once a second maintainer exists, re-check this
  decision and enable enforcement for everyone.
- Never grant a bypass allowance to the Muse GitHub App or any other app.

## After enabling

1. Verify the rule appears on the Branches settings page and shows the
   `Build Windows (.exe + .msi + portable zip)` status check as required.
2. Test it once: open a trivial PR from a feature branch and confirm merging
   is blocked until the Windows check is green.
3. Record the date enabled in `IMPLEMENTATION_TRACKER.md`.

## What the agent will do

The agent works on feature branches (e.g. `docs/open-source-readiness`),
opens PRs against `main`, and never merges. Merging stays the owner's action
until he explicitly delegates it for a specific PR.
