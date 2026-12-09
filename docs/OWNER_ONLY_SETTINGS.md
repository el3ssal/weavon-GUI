# Owner-only settings — everything Ahmed must do himself

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


> Status 2026-12-06. The agent cannot change any of these: the GitHub
> connector's write path is blocked (403, 5 failures) and its read tools do
> not expose these settings. Each item gives the exact location in the
> GitHub web UI. Nothing here is a secret or a credential — only settings.

## 1. Repository visibility — Settings → General

- **Current intent:** PRIVATE until Ahmed approves going public.
- **Verification needed:** the connector's search index returned
  `private: false` with a stale `updated_at` (2026-12-06T17:38:01Z, before
  the latest push at 20:09:22Z), so visibility could **not** be confirmed
  from here. Ahmed must open Settings → General and confirm the *Danger
  Zone → Change repository visibility* area still shows **Private**.
- **To go public (only when he decides):** same page → *Make public*.
  Do this only after: a `LICENSE` file exists, the README is accurate, and
  branch protection (below) is enabled.

## 2. Branch protection — Settings → Branches

See `docs/BRANCH_PROTECTION.md` for the exact rule. Summary: require PRs to
`main`, require the `Build Windows (.exe + .msi)` status check, no force
pushes, no deletions, 0 required approvals while solo.

## 3. Secret scanning + push protection — Settings → Code security and analysis

- Enable **Secret scanning** (alerts when a secret is pushed).
- Enable **Push protection** (blocks pushes containing secrets).
- Status 2026-12-06: not verifiable from here; presumed off (fresh private
  repo, never configured).

## 4. Dependabot — Settings → Code security and analysis

- Enable **Dependabot alerts** (notifies about vulnerable dependencies).
- Enable **Dependabot security updates** (automatic fix PRs).
- Enable **Dependabot version updates** only if Ahmed wants routine bump PRs
  (optional; the workflow pins actions by SHA, so version-update PRs need
  manual SHA re-pinning — see the workflow header comment).
- Status 2026-12-06: not verifiable from here; presumed off.

## 5. Code scanning — Settings → Code security and analysis

- Enable **Code scanning → Default setup** (CodeQL on push/PR). Free for
  public repos; available on private repos too.
- Status 2026-12-06: not verifiable from here; presumed off.

## 6. Private vulnerability reporting — Settings → Code security and analysis

- Enable **Private vulnerability reporting** so researchers can report
  security issues without opening a public issue. `SECURITY.md` already
  instructs reporters to use it; the button does not exist until this is on.
- Status 2026-12-06: **not enabled** (stated as such in `SECURITY.md`).

## 7. Releases — Releases page / Tags

- **No release exists** (none could be verified via the connector — the
  release/tag read tools are not in the connector's reviewed read-only set —
  but no release was ever created in this project, and the delegation forbids
  publishing one without Ahmed's approval).
- To publish the first release (owner only): draft it from a green CI run's
  artifacts, attach the `.exe`/`.msi` + SHA-256 checksums, and paste the
  release notes prepared from `CHANGELOG.md`.

## 8. Collaborators and permissions — Settings → Collaborators and teams

- Nobody except Ahmed should have write access. Never add a collaborator
  without his explicit instruction.
- **GitHub App access (the 403 problem):** the Meta Muse AI App installation
  can read the repo but cannot write (5 identical 403s on `POST git/trees`).
  To fix: GitHub → Settings (user) → Applications → *Meta Muse AI* →
  *Configure* → *Repository access* → confirm `el3ssal/weavon-GUI` is in the
  selected repositories **and** the App has *Contents: write* permission.
  Ahmed re-did the installation twice on 2026-12-06 and it still 403s; the
  exact grant cannot be distinguished from the agent's side. Until it works,
  pushes go via Ahmed from his PC (zip exports).

## 9. Code signing certificate — future, owner only

- The NSIS/MSI installers are unsigned (SmartScreen warning expected). A
  signing certificate must be bought/issued in Ahmed's name and must never
  be shared with the agent. No action now.

## 10. Funding / sponsorship — later

- `FUNDING.yml` is deliberately not created. Enable only if Ahmed decides to
  accept sponsorship.
