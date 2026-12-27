# THIRD_PARTY_NOTICES.md

Third-party software bundled with, or used to build, weavon-GUI.
This file must be updated whenever a bundled binary or a new major
dependency is added. Keep licenses and attribution here, not in code comments.

## Our license

weavon-GUI's own code is licensed **MIT OR Apache-2.0** (dual) — see
`LICENSE-MIT` and `LICENSE-APACHE` at the repository root,
Copyright (c) 2026 Ahmed Ashraf Elassal. That dual license covers only the
original weavon-GUI code. Everything listed below keeps its own license.

## Bundled engine

### Weavon — document conversion engine
- **Version pinned:** 0.3.3 (released 2026-12-27; source pin — the published v0.2.1 download still bundles 0.3.2)
- **Source:** https://github.com/weavon/weavon — https://weavon.org/
- **License:** MIT OR Apache-2.0 (dual). The release archives ship
  `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.html`, and
  `THIRD_PARTY_NOTICES.md`.
- **SHA-256 (official SHA256SUMS.txt):**
  - Windows `weavon-v0.3.3-x86_64-pc-windows-msvc.zip`:
    `a163fe0473328bc8daeb3ae5b842a02f57607dd4573114a800489c69932d10b4`
  - Linux `weavon-v0.3.3-x86_64-unknown-linux-gnu.tar.gz`:
    `01a6ea8d04415f6fe43eb0be061e0eb9e5640bfcd48a2b72b67d6ec1a7a7764a`
- **Linux binary (fetched at setup, not vendored in git):**
  `scripts/fetch-engine.sh` downloads the tarball above and verifies both
  hashes. Extracted binary SHA-256:
  `e5342c50f6534323caad5c1a975c703b345540296dc588bbaef1b366245ce792`
- **Use:** bundled as a sidecar binary; invoked as a subprocess with argv
  arrays. Weavon is a Rust reimplementation compatible with
  Pandoc 3.14. Note: the upstream clean-room/GPL discussion raised on
  Hacker News at launch is a reputational note only; bundling follows the
  stated MIT/Apache license.
- **Installer bundling (current):** the Windows installer ships the
  engine's `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.html`,
  and `THIRD_PARTY_NOTICES.md` (staged from the pinned zip into
  `src-tauri/resources/weavon/` by Windows CI, and by
  `scripts/fetch-engine.sh` for local builds) plus our own
  `LICENSE-MIT` / `LICENSE-APACHE`, via `bundle.resources` in
  `src-tauri/tauri.conf.json`. The portable zip carries the same license
  files next to the executable.

## Direct dependencies (resolved versions, 2026-12-06; global-shortcut + single-instance plugins and ureq added 2026-12-08; autostart plugin added 2026-12-10)

Versions below are the exact resolved versions from `package-lock.json` /
`src-tauri/Cargo.lock` (both committed). The full transitive lists follow.

### Rust (direct + build)

- **tauri** 2.13.0 (Apache-2.0 OR MIT) — Tauri 2 app framework (with the built-in `tray-icon` feature for the system tray; the tray image is embedded as raw RGBA, so the `image` crate is not pulled in)
- **tauri-build** 2.8.0 (Apache-2.0 OR MIT) — Tauri build dependency
- **tauri-plugin-opener** 2.7.3 (Apache-2.0 OR MIT) — Tauri opener plugin
- **tauri-plugin-dialog** 2.9.0 (Apache-2.0 OR MIT) — Tauri dialog plugin
- **tauri-plugin-global-shortcut** 2.4.1 (Apache-2.0 OR MIT) — Tauri global-shortcut plugin (desktop only; registered from Rust, no JS bindings, no frontend permissions granted)
- **tauri-plugin-single-instance** 2.5.5 (Apache-2.0 OR MIT) — Tauri single-instance plugin (desktop only; registered from Rust, no JS bindings, no frontend permissions granted; adds no new transitive crates — its dependencies were already in the tree)
- **tauri-plugin-autostart** 2.7.0 (Apache-2.0 OR MIT) — Tauri autostart plugin (desktop only; registered from Rust, no JS bindings, no frontend permissions granted; opt-in start-with-Windows, item 15). Transitive: `auto-launch` 0.6.1 (MIT), `dirs` 6.0.0 (MIT OR Apache-2.0), `os_info` 3.15.0 (MIT), `windows-registry` 0.6.1 (MIT OR Apache-2.0), `cfg_aliases` 0.2.2 (MIT), `nix` 0.31.4 (MIT), `smappservice-rs` 0.1.3 (MIT), `objc2-security` / `objc2-service-management` 0.3.2 (Zlib OR Apache-2.0 OR MIT) — all permissive, verified by `cargo deny check licenses`.
- **global-hotkey** 0.8.0 (Apache-2.0 OR MIT) — global hotkey registration (transitive, via the plugin; Windows `RegisterHotKey`)
- **tauri-plugin-fs** 2.8.0 (Apache-2.0 OR MIT) — Tauri filesystem plugin (transitive, used by the plugins)
- **serde** 1.0.229 (MIT OR Apache-2.0) — Serialization
- **serde_json** 1.0.156 (MIT OR Apache-2.0) — JSON serialization
- **rusqlite** 0.32.1 (MIT) — SQLite bindings (job store, library, FTS5 search)
- **libsqlite3-sys** 0.30.1 (MIT) — Bundled SQLite (public domain) compiled from source
- **regex** 1.13.2 (MIT OR Apache-2.0) — Regular expressions (search/replace tools)
- **keyring** 3.6.3 (MIT OR Apache-2.0) — OS keyring for AI provider secrets
- **ureq** 3.6.0 (MIT OR Apache-2.0) — blocking HTTP client for the
  OpenAI-compatible AI provider calls (`native-tls-no-default` feature:
  TLS via the OS stack — Schannel on Windows, OpenSSL on Linux — no
  bundled root store, no cookies/gzip/proxy features)
- **native-tls** 0.2.18 (MIT OR Apache-2.0) — OS TLS bindings (transitive, via ureq)
- **tempfile** 3.27.0 (MIT OR Apache-2.0) — Temporary files in tests (dev-only)

### JavaScript / npm (direct + dev)

- **react** 19.3.1 (MIT) — UI library
- **react-dom** 19.3.1 (MIT) — React DOM renderer
- **@tauri-apps/api** 2.13.0 (Apache-2.0 OR MIT) — Tauri frontend API
- **@tauri-apps/plugin-dialog** 2.9.0 (MIT OR Apache-2.0) — Tauri dialog plugin (frontend)
- **@tauri-apps/plugin-opener** 2.7.3 (MIT OR Apache-2.0) — Tauri opener plugin (frontend)
- **@types/react** 19.3.3 (MIT) — React type definitions (dev)
- **@types/react-dom** 19.3.0 (MIT) — React DOM type definitions (dev)
- **@vitejs/plugin-react** 6.3.1 (MIT) — Vite React plugin (dev)
- **typescript** 6.0.3 (Apache-2.0) — TypeScript compiler (dev)
- **vite** 8.4.1 (MIT) — Build tool (dev)
- **@tauri-apps/cli** 2.13.0 (Apache-2.0 OR MIT) — Tauri CLI (dev)

## Other bundled / build-time material

- **NSIS installer template** — `src-tauri/installer/weavon-gui.nsi` is
  Tauri's default `installer.nsi` template as shipped in
  `@tauri-apps/cli` 2.13.0 / tauri-bundler 2.11.0 (MIT OR Apache-2.0),
  extracted byte-for-byte, with only the blocks marked "weavon-GUI:"
  differing (Explorer context menu + Send To). Attribution is in the file
  header.
- **GitHub Actions (CI, SHA-pinned, all MIT)** — `actions/checkout@v5`,
  `actions/setup-node@v6`, `dtolnay/rust-toolchain@stable`,
  `actions/upload-artifact@v6` (see `.github/workflows/windows.yml`).
- **App icons / logo** — original weavon-GUI artwork (slate-blue document
  mark), generated into `src-tauri/icons/` from
  `src-tauri/icons/icons.b64.json`; `public/favicon.svg` is the same mark.
  `src/assets/react.svg` (React logo, MIT) is an unused scaffold leftover.
- **Fonts** — none bundled. Design docs name system fonts as references
  only. One font is downloaded at runtime on explicit user consent (see
  Runtime-downloaded / user-installed components below).
- **Fixtures** — `fixtures/*.md` are original test documents written for
  this project.

## Runtime-downloaded / user-installed components (not bundled)

- **DroidNaskh-Regular.ttf** (Apache-2.0, from google/fonts) — the Arabic
  font for PDF output. Not bundled: downloaded only after explicit user
  consent in Settings → "Arabic font for PDF" (commit-pinned
  `raw.githubusercontent.com/google/fonts` URL, SHA-256 verified by the
  engine before install; an offline folder alternative exists), or
  installed by the engine's `setup --fonts arabic`. See
  `documentation/ENGINE_PIN.md`.
- **reveal.js** (MIT) — loaded from unpkg in the user's browser for the
  Live slides preview, only after a per-start acknowledgement. Not
  bundled or redistributed. See `documentation/LIVE_WATCH_PREVIEW.md`.
- **Tesseract OCR** (Apache-2.0) — never bundled; the OCR page guides the
  user to install it themselves (winget / UB-Mannheim installer) and
  drives the local binary.
- **Microsoft Edge WebView2 runtime** — not bundled; the installer
  downloads Microsoft's Evergreen bootstrapper on demand if missing.

## Complete transitive dependency lists (generated 2026-12-06; Rust list regenerated 2026-12-08 for the global-hotkey plugin and ureq; autostart-plugin crates added 2026-12-11)

Generated from the lockfiles, not hand-curated:

- Rust: `cargo metadata --format-version 1 --locked` over
  `src-tauri/Cargo.lock` — **506 crates.io packages** (plus the 2 local
  workspace crates `weavon-gui` and `weavon_gui_core`, MIT OR Apache-2.0).
  License expressions are the SPDX expressions published by each crate.
- npm: `package-lock.json` (v3) — **65 packages**. License strings are the
  `license` field of each lockfile entry.
- Verdict: **no GPL, AGPL, or LGPL-only license anywhere** in either list.
  Enforced by `cargo deny check licenses` (`deny.toml` at the repo root,
  also a step in `.github/workflows/windows.yml`) and by the npm
  `license-checker --failOn` step in the same workflow.

### Rust crates by license

### MIT OR Apache-2.0 — 217
- ahash 0.8.16
- android_system_properties 0.1.7
- anyhow 1.0.105
- async-broadcast 0.7.2
- async-recursion 1.2.0
- async-trait 0.1.92
- base64 0.21.7
- base64 0.23.1
- bitflags 2.13.2
- block-buffer 0.12.1
- bumpalo 3.20.4
- camino 1.2.6
- cargo-platform 0.3.3
- cc 1.13.0
- cfg-expr 0.20.11
- cfg-if 1.0.5
- chrono 0.4.45
- cookie 0.18.3
- cookie_store 0.22.1
- core-foundation 0.10.1
- core-foundation-sys 0.8.7
- core-graphics 0.25.0
- core-graphics-types 0.2.0
- cpufeatures 0.3.1
- crc32fast 1.5.6
- crossbeam-channel 0.5.17
- crossbeam-utils 0.8.23
- crypto-common 0.2.2
- deranged 0.5.9
- digest 0.11.3
- dirs 6.0.0
- dirs 7.0.0
- dirs-sys 0.5.0
- displaydoc 0.2.7
- document-features 0.2.12
- dtoa 1.0.11
- dyn-clone 1.0.20
- embed_plist 1.2.2
- enumflags2 0.7.12
- enumflags2_derive 0.7.12
- erased-serde 0.4.11
- errno 0.3.15
- fdeflate 0.3.7
- field-offset 0.3.6
- find-msvc-tools 0.1.17
- flate2 1.1.11
- form_urlencoded 1.2.3
- futures-channel 0.3.34
- futures-core 0.3.34
- futures-executor 0.3.34
- futures-io 0.3.34
- futures-macro 0.3.34
- futures-sink 0.3.34
- futures-task 0.3.34
- futures-util 0.3.34
- getrandom 0.3.4
- getrandom 0.4.3
- glob 0.3.4
- hashbrown 0.12.3
- hashbrown 0.14.5
- hashbrown 0.17.2
- hashlink 0.9.1
- heck 0.5.0
- hermit-abi 0.5.3
- hex 0.4.3
- html5ever 0.40.1
- http 1.6.0
- httparse 1.10.1
- hybrid-array 0.4.15
- iana-time-zone 0.1.65
- iana-time-zone-haiku 0.1.2
- idna 1.1.0
- ipnet 2.12.3
- itoa 1.0.19
- jni-sys 0.3.1
- jni-sys 0.4.1
- jni-sys-macros 0.4.1
- js-sys 0.3.107
- jsonptr 0.8.2
- keyboard-types 0.7.0
- keyboard-types 0.8.3
- keyring 3.6.3
- libc 0.2.191
- litrs 1.1.0
- lock_api 0.4.14
- log 0.4.35
- markup5ever 0.40.0
- mime 0.3.18
- native-tls 0.2.18
- ndk 0.9.0
- ndk-context 0.1.1
- ndk-sys 0.6.0+11769913
- num-conv 0.2.2
- num-traits 0.2.19
- once_cell 1.21.4
- openssl-probe 0.2.2
- ordered-stream 0.2.0
- parking_lot 0.12.5
- parking_lot_core 0.9.12
- percent-encoding 2.3.2
- piper 0.2.5
- pkg-config 0.3.34
- png 0.18.1
- powerfmt 0.2.1
- proc-macro-crate 3.5.0
- proc-macro2 1.0.107
- quote 1.0.47
- ref-cast 1.0.27
- ref-cast-impl 1.0.27
- regex 1.13.2
- regex-automata 0.4.19
- regex-syntax 0.8.12
- reqwest 0.13.5
- rustc_version 0.4.1
- rustls-pki-types 1.16.0
- rustversion 1.0.23
- scopeguard 1.2.0
- security-framework 3.7.0
- security-framework-sys 2.17.0
- semver 1.0.28
- serde 1.0.229
- serde-untagged 0.1.9
- serde_core 1.0.229
- serde_derive 1.0.229
- serde_derive_internals 0.29.1
- serde_json 1.0.156
- serde_repr 0.1.21
- serde_spanned 1.1.3
- serde_with 3.25.0
- serde_with_macros 3.25.0
- serialize-to-javascript 0.1.2
- serialize-to-javascript-impl 0.1.2
- servo_arc 0.5.0
- sha2 0.11.3
- shlex 2.0.1
- signal-hook-registry 1.4.9
- siphasher 1.0.4
- smallvec 1.16.6
- socket2 0.6.5
- softbuffer 0.4.8
- stable_deref_trait 1.2.1
- string_cache 0.11.0
- string_cache_codegen 0.11.2
- swift-rs 1.0.9
- syn 2.0.119
- syn 3.0.10
- system-deps 7.0.8
- system-deps 9.0.1
- tao-macros 0.1.4
- tempfile 3.27.0
- tendril 0.5.1
- thiserror 1.0.69
- thiserror 2.0.21
- thiserror-impl 1.0.69
- thiserror-impl 2.0.21
- time 0.3.55
- time-core 0.1.9
- time-macros 0.2.32
- toml 1.2.3+spec-1.1.0
- toml_datetime 1.1.3+spec-1.1.0
- toml_edit 0.25.21+spec-1.1.0
- toml_parser 1.1.7+spec-1.1.0
- toml_writer 1.2.0+spec-1.1.0
- tray-icon 0.27.0
- typeid 1.0.3
- typenum 1.20.1
- unicode-segmentation 1.13.3
- ureq 3.6.0
- ureq-proto 0.7.2
- url 2.5.9
- utf8-zero 0.8.1
- wasm-bindgen 0.2.130
- wasm-bindgen-futures 0.4.80
- wasm-bindgen-macro 0.2.130
- wasm-bindgen-macro-support 0.2.130
- wasm-bindgen-shared 0.2.130
- wasm-streams 0.5.0
- web-sys 0.3.107
- web-time 1.1.0
- web_atoms 0.3.0
- windows 0.62.2
- windows-collections 0.3.2
- windows-core 0.62.2
- windows-future 0.3.2
- windows-implement 0.60.2
- windows-interface 0.59.3
- windows-link 0.101.0
- windows-link 0.2.1
- windows-numerics 0.3.1
- windows-registry 0.6.1
- windows-result 0.4.1
- windows-strings 0.5.1
- windows-sys 0.101.0
- windows-sys 0.45.0
- windows-sys 0.59.0
- windows-sys 0.61.2
- windows-targets 0.42.2
- windows-targets 0.52.6
- windows-threading 0.2.1
- windows-version 0.1.7
- windows_aarch64_gnullvm 0.42.2
- windows_aarch64_gnullvm 0.52.6
- windows_aarch64_msvc 0.42.2
- windows_aarch64_msvc 0.52.6
- windows_i686_gnu 0.42.2
- windows_i686_gnu 0.52.6
- windows_i686_gnullvm 0.52.6
- windows_i686_msvc 0.42.2
- windows_i686_msvc 0.52.6
- windows_x86_64_gnu 0.42.2
- windows_x86_64_gnu 0.52.6
- windows_x86_64_gnullvm 0.42.2
- windows_x86_64_gnullvm 0.52.6
- windows_x86_64_msvc 0.42.2
- windows_x86_64_msvc 0.52.6
- x11rb 0.13.2
- x11rb-protocol 0.13.2

### MIT — 119
- atk 0.19.0
- atk-sys 0.19.0
- auto-launch 0.6.1
- block2 0.6.2
- bytes 1.12.2
- cairo-rs 0.22.11
- cairo-sys-rs 0.22.9
- cargo_metadata 0.23.1
- cfb 0.14.0
- cfg_aliases 0.2.2
- combine 4.6.9
- darling 0.24.1
- darling_core 0.24.1
- darling_macro 0.24.1
- derive_more 2.1.1
- derive_more-impl 2.1.1
- dlopen2 0.8.2
- dlopen2_derive 0.4.3
- dom_query 0.30.0
- embed-resource 3.0.12
- endi 1.1.1
- gdk 0.19.0
- gdk-pixbuf 0.22.11
- gdk-pixbuf-sys 0.22.9
- gdk-sys 0.19.0
- gdkwayland-sys 0.19.0
- gdkx11 0.19.0
- gdkx11-sys 0.19.0
- gio 0.22.11
- gio-sys 0.22.11
- glib 0.22.11
- glib-macros 0.22.11
- glib-sys 0.22.11
- gobject-sys 0.22.9
- gtk 0.19.0
- gtk-sys 0.19.0
- gtk3-macros 0.19.0
- http-body 1.1.0
- http-body-util 0.1.5
- hyper 1.13.0
- hyper-util 0.1.21
- ico 0.6.0
- infer 0.22.0
- is-docker 0.2.0
- is-wsl 0.4.0
- javascriptcore-rs 2.1.0
- javascriptcore-rs-sys 2.1.0
- libredox 0.1.25
- libsqlite3-sys 0.30.1
- memoffset 0.9.1
- mio 1.2.5
- new_debug_unreachable 1.0.6
- nix 0.31.4
- objc2 0.6.5
- objc2-encode 4.1.0
- objc2-foundation 0.3.2
- open 5.4.5
- openssl-sys 0.9.118
- os_info 3.15.0
- pango 0.22.9
- pango-sys 0.22.11
- phf 0.14.0
- phf_codegen 0.14.0
- phf_generator 0.14.0
- phf_macros 0.14.0
- phf_shared 0.14.0
- plist 1.10.5
- precomputed-hash 0.1.1
- quick-xml 0.42.0
- redox_syscall 0.5.18
- redox_users 0.5.3
- rfd 0.18.0
- rusqlite 0.32.1
- schannel 0.1.30
- schemars 0.8.22
- schemars 0.9.0
- schemars 1.2.3
- schemars_derive 0.8.22
- simd-adler32 0.3.10
- slab 0.4.12
- smappservice-rs 0.1.3
- soup3 0.9.0
- soup3-sys 0.9.0
- strsim 0.11.1
- synstructure 0.14.0
- tauri-winres 0.3.7
- tokio 1.54.1
- tokio-util 0.7.20
- tower 0.5.3
- tower-http 0.6.11
- tower-layer 0.3.3
- tower-service 0.3.3
- tracing 0.1.44
- tracing-attributes 0.1.31
- tracing-core 0.1.36
- try-lock 0.2.5
- uds_windows 1.2.1
- urlpattern 0.6.0
- version-compare 0.2.1
- vswhom 0.1.0
- vswhom-sys 0.1.3
- want 0.3.2
- webkit2gtk 3.1.0
- webkit2gtk-sys 3.1.0
- webview2-com 0.39.1
- webview2-com-macros 0.8.1
- webview2-com-sys 0.39.1
- winnow 1.0.5
- winreg 0.56.0
- x11 2.21.0
- x11-dl 2.21.0
- zbus 5.19.0
- zbus_macros 5.19.0
- zbus_names 4.3.5
- zcheapstr 1.4.0
- zmij 1.0.23
- zvariant 5.15.1
- zvariant_derive 5.15.1
- zvariant_utils 4.2.0

### Apache-2.0 OR MIT — 58
- async-channel 2.5.0
- async-executor 1.14.1
- async-io 2.6.0
- async-lock 3.5.0
- async-process 2.6.0
- async-signal 0.2.15
- async-task 4.8.0
- atomic-waker 1.1.2
- autocfg 1.5.1
- base64ct 1.8.3
- bit-set 0.11.1
- bit-vec 0.10.2
- blocking 1.7.0
- cargo_toml 1.0.1
- concurrent-queue 2.5.0
- const-oid 0.10.3
- ctor 1.0.14
- der 0.8.3
- equivalent 1.0.3
- event-listener 5.4.2
- event-listener-strategy 0.5.4
- fastrand 2.5.0
- futures-lite 2.7.0
- global-hotkey 0.8.0
- idna_adapter 1.2.2
- indexmap 1.9.3
- indexmap 2.14.2
- libappindicator 0.10.0
- libappindicator-sys 0.10.0
- link-section 0.19.4
- muda 0.22.2
- parking 2.2.1
- pem-rfc7468 1.0.0
- pin-project-lite 0.2.19
- polling 3.12.0
- portable-atomic 1.15.0
- portable-atomic-util 0.2.8
- rustc-hash 2.1.4
- tauri 2.13.0
- tauri-build 2.8.0
- tauri-codegen 2.8.0
- tauri-macros 2.8.0
- tauri-plugin 2.8.0
- tauri-plugin-autostart 2.7.0
- tauri-plugin-dialog 2.9.0
- tauri-plugin-fs 2.8.0
- tauri-plugin-global-shortcut 2.4.1
- tauri-plugin-opener 2.7.3
- tauri-plugin-single-instance 2.5.5
- tauri-runtime 2.13.0
- tauri-runtime-wry 2.13.0
- tauri-utils 2.11.0
- utf8_iter 1.1.0
- utf_types 1.0.0
- uuid 1.29.3
- window-vibrancy 0.8.1
- wry 0.58.2
- zeroize 1.9.2

### Zlib OR Apache-2.0 OR MIT — 20
- bytemuck 1.25.2
- dispatch2 0.3.1
- objc2-app-kit 0.3.2
- objc2-cloud-kit 0.3.2
- objc2-core-data 0.3.2
- objc2-core-foundation 0.3.2
- objc2-core-graphics 0.3.2
- objc2-core-image 0.3.2
- objc2-core-location 0.3.2
- objc2-core-text 0.3.2
- objc2-exception-helper 0.1.1
- objc2-io-surface 0.3.2
- objc2-quartz-core 0.3.2
- objc2-security 0.3.2
- objc2-service-management 0.3.2
- objc2-ui-kit 0.3.2
- objc2-uniform-type-identifiers 0.3.2
- objc2-user-notifications 0.3.2
- objc2-web-kit 0.3.2
- tinyvec 1.13.3

### Unicode-3.0 — 18
- icu_collections 2.4.0
- icu_locale_core 2.4.0
- icu_normalizer 2.4.0
- icu_normalizer_data 2.4.0
- icu_properties 2.4.0
- icu_properties_data 2.4.0
- icu_provider 2.4.0
- litemap 0.8.3
- potential_utf 0.1.6
- tinystr 0.8.5
- writeable 0.6.4
- yoke 0.8.4
- yoke-derive 0.8.4
- zerofrom 0.1.8
- zerofrom-derive 0.1.8
- zerotrie 0.2.5
- zerovec 0.11.9
- zerovec-derive 0.11.7

### MIT/Apache-2.0 — 17
- bs58 0.5.1
- fallible-iterator 0.3.0
- fallible-streaming-iterator 0.1.9
- foreign-types 0.3.2
- foreign-types 0.5.0
- foreign-types-macros 0.2.4
- foreign-types-shared 0.1.1
- foreign-types-shared 0.3.1
- ident_case 1.0.1
- jni 0.21.1
- json-patch 5.0.0
- openssl-macros 0.1.1
- vcpkg 0.2.15
- version_check 0.9.5
- winapi 0.3.9
- winapi-i686-pc-windows-gnu 0.4.0
- winapi-x86_64-pc-windows-gnu 0.4.0

### Unlicense OR MIT — 14
- aho-corasick 1.1.5
- byteorder 1.5.1
- jiff 0.2.46
- jiff 1.1.0
- jiff-core 0.1.8
- jiff-core 1.1.0
- jiff-static 0.2.46
- jiff-static 1.1.0
- jiff-tzdb 0.1.10
- jiff-tzdb 1.0.0
- jiff-tzdb-platform 0.1.3
- jiff-tzdb-platform 1.0.0
- memchr 2.8.4
- winapi-util 0.1.11

### MPL-2.0 — 5
- cssparser 0.38.0
- cssparser-macros 0.7.1
- dtoa-short 0.3.5
- option-ext 0.2.0
- selectors 0.41.0

### Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT — 5
- linux-raw-sys 0.12.1
- rustix 1.1.6
- wasi 0.11.1+wasi-snapshot-preview1
- wasip2 1.0.4+wasi-0.2.12
- wit-bindgen 0.57.1

### Apache-2.0 — 4
- gethostname 1.1.0
- openssl 0.10.82
- sync_wrapper 1.0.3
- tao 0.38.0

### Apache-2.0/MIT — 3
- cesu8 1.1.0
- dbus 0.9.12
- libdbus-sys 0.2.7

### MIT OR Apache-2.0 OR Zlib — 3
- raw-window-handle 0.6.2
- static_vcruntime 3.0.0
- xkeysym 0.2.1

### BSD-3-Clause — 2
- alloc-no-stdlib 3.0.0
- alloc-stdlib 0.3.0

### Zlib — 2
- foldhash 0.2.0
- zlib-rs 0.6.9

### MIT OR Zlib OR Apache-2.0 — 2
- miniz_oxide 0.8.9
- miniz_oxide 0.9.1

### BSD-3-Clause OR MIT OR Apache-2.0 — 2
- num_enum 0.7.6
- num_enum_derive 0.7.6

### MIT OR Apache-2.0 OR LGPL-2.1-or-later — 2
- r-efi 5.3.0
- r-efi 6.0.0

### Unlicense/MIT — 2
- same-file 1.0.6
- walkdir 2.5.1

### BSD-2-Clause OR Apache-2.0 OR MIT — 2
- zerocopy 0.8.66
- zerocopy-derive 0.8.66

### 0BSD OR MIT OR Apache-2.0 — 1
- adler2 2.0.1

### BSD-3-Clause AND MIT — 1
- brotli 9.1.5

### BSD-3-Clause/MIT — 1
- brotli-decompressor 6.4.2

### Apache-2.0 AND MIT — 1
- dpi 0.1.2

### CC0-1.0 OR MIT-0 OR Apache-2.0 — 1
- dunce 1.0.5

### Apache-2.0 / MIT — 1
- fnv 1.0.7

### ISC — 1
- libloading 0.9.1

### Apache-2.0 WITH LLVM-exception — 1
- target-lexicon 0.13.5

### (MIT OR Apache-2.0) AND Unicode-3.0 — 1
- unicode-ident 1.0.27

### npm packages by license

### MIT — 34

- @oxc-project/types 0.160.0
- @rolldown/binding-android-arm-eabi 1.3.4
- @rolldown/binding-android-arm64 1.3.4
- @rolldown/binding-darwin-arm64 1.3.4
- @rolldown/binding-darwin-x64 1.3.4
- @rolldown/binding-freebsd-x64 1.3.4
- @rolldown/binding-linux-arm-gnueabihf 1.3.4
- @rolldown/binding-linux-arm64-gnu 1.3.4
- @rolldown/binding-linux-arm64-musl 1.3.4
- @rolldown/binding-linux-ppc64-gnu 1.3.4
- @rolldown/binding-linux-s390x-gnu 1.3.4
- @rolldown/binding-linux-x64-gnu 1.3.4
- @rolldown/binding-linux-x64-musl 1.3.4
- @rolldown/binding-openharmony-arm64 1.3.4
- @rolldown/binding-wasm32-wasi 1.3.4
- @rolldown/binding-win32-arm64-msvc 1.3.4
- @rolldown/binding-win32-x64-msvc 1.3.4
- @rolldown/pluginutils 1.1.1
- @types/react 19.3.3
- @types/react-dom 19.3.0
- @vitejs/plugin-react 6.3.1
- csstype 3.2.4
- fdir 6.5.0
- fsevents 2.3.3
- nanoid 3.3.20
- napi-windows-process-start-time 0.1.0
- picomatch 4.0.7
- postcss 8.5.34
- react 19.3.1
- react-dom 19.3.1
- rolldown 1.3.4
- scheduler 0.28.0
- tinyglobby 0.2.17
- vite 8.4.1

### Apache-2.0 OR MIT — 13

- @tauri-apps/api 2.13.0
- @tauri-apps/cli 2.13.0
- @tauri-apps/cli-darwin-arm64 2.13.0
- @tauri-apps/cli-darwin-x64 2.13.0
- @tauri-apps/cli-linux-arm-gnueabihf 2.13.0
- @tauri-apps/cli-linux-arm64-gnu 2.13.0
- @tauri-apps/cli-linux-arm64-musl 2.13.0
- @tauri-apps/cli-linux-riscv64-gnu 2.13.0
- @tauri-apps/cli-linux-x64-gnu 2.13.0
- @tauri-apps/cli-linux-x64-musl 2.13.0
- @tauri-apps/cli-win32-arm64-msvc 2.13.0
- @tauri-apps/cli-win32-ia32-msvc 2.13.0
- @tauri-apps/cli-win32-x64-msvc 2.13.0

### MPL-2.0 — 12

- lightningcss 1.33.0
- lightningcss-android-arm64 1.33.0
- lightningcss-darwin-arm64 1.33.0
- lightningcss-darwin-x64 1.33.0
- lightningcss-freebsd-x64 1.33.0
- lightningcss-linux-arm-gnueabihf 1.33.0
- lightningcss-linux-arm64-gnu 1.33.0
- lightningcss-linux-arm64-musl 1.33.0
- lightningcss-linux-x64-gnu 1.33.0
- lightningcss-linux-x64-musl 1.33.0
- lightningcss-win32-arm64-msvc 1.33.0
- lightningcss-win32-x64-msvc 1.33.0

### Apache-2.0 — 2

- detect-libc 2.1.2
- typescript 6.0.3

### MIT OR Apache-2.0 — 2

- @tauri-apps/plugin-dialog 2.9.0
- @tauri-apps/plugin-opener 2.7.3

### BSD-3-Clause — 1

- source-map-js 1.3.0

### ISC — 1

- picocolors 1.1.1

## Notes on specific licenses

- **MPL-2.0 (weak file-level copyleft)** — `cssparser`, `cssparser-macros`,
  `dtoa-short`, `option-ext`, `selectors` (Rust) and `lightningcss` + its
  11 platform binaries (npm, Vite's CSS engine). MPL-2.0 requires keeping
  the license notice with the covered files; it does not require
  open-sourcing the rest of the application. All are listed above.
- **Unicode-3.0** — the 18 ICU crates (`icu_*`, `zerovec`, `zerotrie`,
  `yoke`, `tinystr`, `litemap`, `writeable`, `potential_utf`, `zerofrom`)
  plus `unicode-ident` (`(MIT OR Apache-2.0) AND Unicode-3.0`).
- **LGPL as an option only** — `r-efi` 5.3.0 and 6.0.0 are
  `MIT OR Apache-2.0 OR LGPL-2.1-or-later`: the permissive alternatives
  satisfy the license, so no LGPL obligations apply.
- **ISC** — `libloading` 0.9.1 is in `Cargo.lock` (all-platforms resolve)
  but not in cargo-deny's Linux-target graph, so `cargo deny check
  licenses` warns `license-not-encountered` for ISC on Linux. ISC stays
  in the `deny.toml` allow-list deliberately: `libloading` is in the
  Windows-target graph, and removing ISC would break the Windows CI
  license check.
- **Unlicense / CC0-1.0 / 0BSD / MIT-0** — public-domain dedications (with
  a permissive alternative where stated). Listed above under their
  published expressions.
- **SQLite** — public domain; `libsqlite3-sys` (MIT) bundles it from
  source (`rusqlite` `bundled` feature).

## Regenerating this file

Everything needed is in this repository:

1. `cargo deny check licenses` from `src-tauri/` — must print
   `licenses ok`. If it fails, a new license landed: update `deny.toml`
   deliberately and regenerate the lists below.
2. Export the Rust inventory and regenerate both transitive lists:

   ```bash
   cargo metadata --format-version 1 --locked \
       --manifest-path src-tauri/Cargo.toml > /tmp/cargo-metadata.json
   python3 scripts/generate-notices.py /tmp/cargo-metadata.json
   ```

   The script prints the "Rust crates by license" and "npm packages by
   license" sections (npm is read from `package-lock.json`); paste them
   over the corresponding sections above, update the package counts in
   the section intro, and review the diff before committing.
