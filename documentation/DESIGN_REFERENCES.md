# weavon-GUI — Design References

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `documentation/ENGINE_PIN.md`.


**Date:** 2026-12-05 (research) / 2026-12-06 (reference images inspected)
**Status:** 4 user-provided images inspected directly. Direction v2 below is a proposal —
final colours/layout are NOT locked until Ahmed approves them.

## 1. User-provided reference images — INSPECTED 2026-12-06

All four images were read directly from the uploads. Files live in
`workspace/user/media_library/image/` (hash filenames; see tracker evidence log).

### Image 1 — Writer, dark split editor/preview (Stormlight Labs Writer)
- Dark near-black window, rounded corners. Top bar: Search (`⌘⇧F`), Help, Style,
  Show Sidebar / Hide Tab Bar / Hide Status Bar toggles. Second bar: Save, New
  Document, green "✓ Saved", Refresh; segmented Editor / Split / Preview / Focus;
  Export PDF, Settings.
- Tab: "History of Donkey Kong". Left pane: monospace source with line numbers,
  pink `#`/`**` markers, blue headings. Right pane: rendered preview, large white
  headings with hairline rules, generous leading.
- Status bar: "Updated Mar 02 at 11:41 | Words 919 | Chars 5,975" left;
  "Position Ln 7, Col 225 | utf8 | LF" right.

### Image 2 — Markra, light 3-column + AI panel
- Three columns: **Files** sidebar (folder `mock-documents`, `.md` files, active file
  highlighted) | centre WYSIWYG document (huge bold title, hairline rules under
  headings, airy whitespace, near-white background) | **Markra AI** right panel
  (model picker "Qwen · Qwen3.6 Plus", collapsible "Current context", context card,
  "Ask Markra AI…" input, "Deep thinking" / "Web search" chips).
- Lesson: the document breathes; the AI is a side panel, never the main surface.

### Image 3 — "2 Doc Comparison", dark diff concept (Dribbble-style mockup)
- Header tabs by document type: Essay (active, purple underline), Research Paper,
  BRD / PRD / FRD / SRS, Invoices, RFP, More. Two panes: Original Draft vs Revised
  Draft with **red = removed, green = added, purple = moved** bars; "AI Summary"
  strip at the bottom; separate "Diff Summary" panel with `+` / `−` / `⇄` icon rows.
- **Caution:** this is a placeholder mockup (bars, not real text), not a shipping
  product — take the colour grammar and the summary-panel idea, not the layout literally.

### Image 4 — Foliate e-book reader, dark (from linuxphoneapps.org Foliate page)
- **Library** sidebar: book-cover thumbnail (Moby Dick), title + author, Contents
  tree (Titlepage, Imprint, Dedication, Etymology, Extracts, chapters "I: Loomings",
  "II: The Carpetbag"…; active chapter highlighted). Bottom tabs: Contents /
  Annotations / Bookmarks.
- Reading surface: **two-column serif, justified, hyphenated** book text with a
  centred chapter numeral ("I" / "LOOMINGS"); per-column "Loc. 27 of 934".
- Lesson: the Reader must feel like a book — serif, measured line length, calm chrome.

## 2. Named references — live verification (2026-12-05)

| Reference | URL | Status | Verdict |
|---|---|---|---|
| Markra | https://markra.app/ + /en/docs/ | ✅ Reachable | Keep — see Image 2 |
| Writer / Stormlight Labs | https://writer.stormlightlabs.org/ | ✅ Reachable | Keep — see Image 1 |
| Foliate | https://linuxphoneapps.org/apps/com.github.johnfactotum.foliate/ | Link supplied 2026-12-06 by Ahmed | Keep — see Image 4 |
| Dribbble knowledge-mgmt | https://dribbble.com/tags/knowledge-management | Link supplied 2026-12-06 | Inspiration only (gallery, not a product) |
| Dribbble doc-mgmt search | https://dribbble.com/search/document-management-ui | ⚠️ HTTP 200, no extractable text (JS/login wall) | Inspiration only |
| DifitDoc / DiffitDoc | https://difitdoc.com/ / https://diffitdoc.com/ | ❌ DNS fails / 404 | **Drop** |
| Linux Phone Apps (index) | https://linuxphoenapps.org/ | ❌ Misspelled; correct site is an app directory | **Drop as design ref** (kept only as the source of the Foliate page) |

Extra verified references: **Obsidian** (3-column, command palette, "files over app";
don't copy plugin sprawl), **Typora** (seamless live preview, focus/typewriter mode),
**Stirling PDF** (document centre + right tools panel, job-grouped tools; don't copy the
100+ tool grid).

## 3. Patterns selected / rejected

**Selected:** document as hero; quiet file-tree/library sidebar; tabs; resizable split
panes (Editor / Split / Preview / Focus segmented control); focus mode; export-with-
preview; AI proposes, user approves (side panel, Phase 3, opt-in provider only);
command palette (`Ctrl+K`); diff colour grammar red/green/purple + Diff Summary panel
with counts; doc-type tabs for Compare; serif two-column Reader with contents tree,
location indicator, Contents/Annotations/Bookmarks; live status bar (words, chars,
position, encoding, engine/job status); file-type colour coding; honest per-file/job status.
**Rejected:** generic admin-dashboard chrome (stat cards, decorative charts); dense
multi-widget home; 100-item tool grids on first run; Dribbble mockups as interaction
proof; cloning Markra/Writer/Foliate layout, branding, or assets; AI panel as default
surface; macOS traffic-light chrome (Windows target — native Windows controls).

## 4. Weavon visual direction v2 (PROPOSAL — needs Ahmed's approval)

**Identity:** "The document is the product." Dark-first (3 of 4 references are dark),
light equally polished (Markra airy). Calm, precise, spacious, paper-like. One accent,
neutral surfaces, strong typography — not a dashboard, no glassmorphism, no random
gradients, no giant rounded cards, no decorative charts.

**Layout grammar (from the images):**
- Left nav rail (icons + labels, collapsible) → file/library sidebar → central document
  canvas → optional right inspector/AI panel. Top bar: breadcrumbs + contextual actions.
  Bottom status bar: format, word count, engine status, job status.
- Convert: drop zone + format picker + per-file rows (status per file, not one spinner).
- Reader: Foliate model — contents tree left, serif columns centre, location indicator.
- Compare: Image 3 model — doc-type tabs, Original/Revised panes, Diff Summary panel.
- Panels resizable/collapsible; window + panel state remembered.

**Tokens (draft v2 — NOT locked):**

| Token | Light (Markra) | Dark (Writer/Foliate) |
|---|---|---|
| App background | `#FAFAF8` (eye-comfortable white) | `#17171A` |
| Panel / surface | `#FFFFFF` | `#1E1E22` |
| Elevated surface | `#FFFFFF` + hairline border + soft shadow | `#26262B` |
| Border (hairline) | `#E7E5E0` | `#2E2E34` |
| Text primary / secondary / muted | `#1A1A1C` / `#5B5B60` / `#8E8E93` | `#F2F2F0` / `#A8A8AD` / `#6E6E75` |
| Accent (proposed) | Violet-indigo `#5B4BE0` | `#8B7CFF` (lightened for contrast) |
| Syntax blue / pink (editor) | `#2F7ED8` / `#D65A8A` | `#5AA2E8` / `#E87AA8` |
| Diff removed / added / moved | `#C0392B` / `#2E7D32` / `#7E57C2` | `#E57373` / `#81C784` / `#B39DDB` |
| Success / warning / danger / info | `#15803D` / `#B45309` / `#B91C1C` / `#1D4ED8` | lightened equivalents |
| Radius | sm 6 / md 10 / lg 14 (diff cards ~16) | — |
| Spacing | 4/8-based scale; generous doc padding | — |
| Motion | 120–200 ms, purposeful only; respect reduced-motion | — |

**Typography:** UI — Segoe UI Variable (Windows native) with Inter fallback; document —
serif option (Newsreader/Georgia) for the Reader + Inter for UI docs; mono — Cascadia
Mono / JetBrains Mono for the source pane; Arabic — IBM Plex Sans Arabic / Noto Naskh
Arabic fallback. UI font + document font selectable in Settings. Density: Comfortable /
Compact. Themes: Dark / Light / System + custom accent.

**States (every screen):** empty (helpful, with a next action), loading (skeleton),
error (actionable message + log link), disabled (with reason), success (quiet
confirmation). No dead buttons, no fake progress.

**RTL / Arabic:** full mirroring (nav, panes, breadcrumbs), bidi-safe paths/code/URLs,
Arabic filenames tested, Arabic PDF shaping validated before promising it.

## 5. Screens to design first (Phase 0)

Home (recent + quick actions + engine health), Convert (drop zone + format picker +
per-file rows), Reader/Preview (split pane + outline), Compare (side-by-side diff).
Build the design system + these four screens to a polished standard before expanding —
do not build twelve wireframe pages. Screenshots: the Linux VM is headless, so real
screenshots must come from a Windows run / CI artifact — never fake them.
