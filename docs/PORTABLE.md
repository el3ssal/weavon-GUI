# weavon-GUI portable build (Windows)

The portable build is a zip you unzip anywhere — a folder, a USB
stick — and run `weavon-GUI.exe` from. No installer, no admin rights,
no Start-menu entry, no Explorer context menu / Send To / `.md` file
association (those are installer-only integrations). It is published
with each GitHub Release as
`weavon-GUI-<version>-portable-windows-x64.zip` (CI builds it as an
artifact; releases themselves are published manually, never
automatically from CI).

> This file is also shipped inside the portable zip as
> `README-PORTABLE.md`.

## How portable mode works

The zip contains a marker file, **`weavon-gui.portable`**, next to
`weavon-GUI.exe`. When the app starts and sees that marker, it keeps
its data in a **`data\`** folder next to the executable instead of
AppData:

| Data | Installed mode | Portable mode |
|---|---|---|
| Settings, jobs + job logs, presets, library, recent files, templates, workflows, watch folders, snapshots index, search index (all in `weavon-gui.db`, SQLite) | `%APPDATA%\com.el3ssal.weavon-gui\weavon-gui.db` | `data\weavon-gui.db` |
| Plugins + permission policy | `%APPDATA%\com.el3ssal.weavon-gui\plugins\`, `plugin-policy.json` | `data\plugins\`, `data\plugin-policy.json` |
| WebView2 profile/cache | `%LOCALAPPDATA%\com.el3ssal.weavon-gui\` (Tauri default) | `data\webview2\` |
| Weavon engine sidecar | `weavon.exe` next to the app exe | `weavon.exe` next to the app exe (in the zip) |
| Licenses | installed `LICENSE-*`, `weavon\` license files | same files in the zip root / `weavon\` |

There are no separate settings/cache/log files: settings and job
logs live inside the SQLite database, and the frontend keeps no
`localStorage` state, so moving the folder moves everything above.

Deleting `weavon-gui.portable` switches the same copy back to
installed-mode folders (AppData) on next launch; putting an empty
file with that name next to any copy of the exe enables portable
mode for it. Settings → Portable mode shows which layout the current
run is using and the exact data folder.

### Overrides (testing / advanced)

- `WEAVON_GUI_PORTABLE=1` forces portable mode without a marker;
  `=0` forces installed mode even with a marker.
- `WEAVON_GUI_DATA_DIR=<path>` uses that exact folder as the data
  directory (counts as portable mode).

### Read-only folder fallback

If portable mode is on but `data\` cannot be created or written
(read-only USB stick, `Program Files`, a locked-down folder), the
app does **not** crash and does **not** silently lose data: it falls
back to the installed AppData folder for that run and says so —
a warning at startup and in Settings → Portable mode
("Portable requested, but folder not writable — using AppData",
with the reason). Move the folder somewhere writable to get true
portable behaviour.

## What is *not* portable — read this before relying on it

- **WebView2 runtime is still required on the machine.** The zip
  does not bundle Microsoft's WebView2 (Evergreen) runtime; the
  installer downloads it when missing, the portable zip cannot.
  Windows 10/11 machines with Edge normally already have it. On a
  machine without it, the app will not start until WebView2 is
  installed (Microsoft's Evergreen bootstrapper). Only the WebView2
  *profile/cache* is redirected into `data\webview2\`.
- **AI provider API keys stay in the OS credential store**
  (Windows Credential Manager), never in the database — by design,
  so they do not travel with the folder and are not readable from a
  lost USB stick. Re-enter keys on a new machine.
- **Temporary working files** for previews/renders use the OS temp
  folder (`%TEMP%`) during a job and are not part of your data.
- **Single instance is shared with the installed copy.** Portable
  and installed builds have the same app identity: launching one
  while the other runs focuses the running window and forwards file
  arguments to it instead of starting a second copy. Quit the
  running copy first if you want to switch. The global hotkey and
  system tray work the same in portable mode.
- **Unsigned binary:** like the installer, the portable exe is not
  code-signed, so Windows SmartScreen may warn on first run
  (*More info* → *Run anyway*).
- Paths stored inside the database (library items, recent files,
  watch folders, output folders) are absolute paths from the machine
  that created them; they will not resolve on another machine until
  re-added. Use Settings → Backup & restore to move presets/library/
  templates/workflows between machines if needed.

## Verifying the download

The release zip is named `weavon-GUI-<version>-portable-windows-x64.zip`;
verify it against the `SHA256SUMS.txt` attached to the same GitHub
Release before running, e.g. in PowerShell:

```powershell
Get-FileHash .\weavon-GUI-*-portable-windows-x64.zip -Algorithm SHA256
```

CI itself re-opens the zip,
asserts every required file is inside, checks the checksum matches,
and runs the bundled `weavon.exe --version` from the extracted copy
before uploading the artifact.

## Status

Implemented and unit-tested (detection, env overrides, read-only
fallback) plus CI-verified zip contents, and shipped in the v0.1.0
release (2026-12-11). A dedicated first run from a USB stick / clean
machine (WebView2-profile redirection, SmartScreen behaviour) is
still pending the owner's Windows test, like the rest of the GUI.
