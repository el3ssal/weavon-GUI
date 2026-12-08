/**
 * CriticMarkup parsing for the Compare page.
 *
 * The engine's diff output marks changes inline:
 * {++added++}, {--removed--}, {~~old~>new~~}, {==highlight==},
 * {>>comment<<}. Added / removed / substitution segments are the navigable
 * "changes"; highlights and comments are shown but not counted as changes.
 */

export type DiffSegmentKind =
  | "context"
  | "added"
  | "removed"
  | "substitution"
  | "highlight"
  | "comment";

export interface DiffSegment {
  kind: DiffSegmentKind;
  /** Text for context/added/removed/highlight/comment segments. */
  text: string;
  /** Substitution only: the replaced text. */
  oldText?: string;
  /** Substitution only: the replacement text. */
  newText?: string;
  /** 0-based index among navigable changes; undefined for context etc. */
  changeIndex?: number;
}

const CRITIC_RE =
  /\{\+\+([\s\S]*?)\+\+\}|\{--([\s\S]*?)--\}|\{~~([\s\S]*?)~>([\s\S]*?)~~\}|\{==([\s\S]*?)==\}|\{>>([\s\S]*?)<<\}/g;

export function parseCriticMarkup(text: string): DiffSegment[] {
  const segments: DiffSegment[] = [];
  let last = 0;
  let changeIndex = 0;
  let m: RegExpExecArray | null;
  CRITIC_RE.lastIndex = 0;
  while ((m = CRITIC_RE.exec(text)) !== null) {
    if (m.index > last) segments.push({ kind: "context", text: text.slice(last, m.index) });
    if (m[1] !== undefined) {
      segments.push({ kind: "added", text: m[1], changeIndex: changeIndex++ });
    } else if (m[2] !== undefined) {
      segments.push({ kind: "removed", text: m[2], changeIndex: changeIndex++ });
    } else if (m[3] !== undefined) {
      segments.push({
        kind: "substitution",
        text: m[4],
        oldText: m[3],
        newText: m[4],
        changeIndex: changeIndex++,
      });
    } else if (m[5] !== undefined) {
      segments.push({ kind: "highlight", text: m[5] });
    } else if (m[6] !== undefined) {
      segments.push({ kind: "comment", text: m[6] });
    }
    last = m.index + m[0].length;
  }
  if (last < text.length) segments.push({ kind: "context", text: text.slice(last) });
  return segments;
}

export interface DiffSummary {
  changes: number;
  addedSpans: number;
  removedSpans: number;
  substitutions: number;
}

export function summarizeSegments(segments: DiffSegment[]): DiffSummary {
  const summary: DiffSummary = { changes: 0, addedSpans: 0, removedSpans: 0, substitutions: 0 };
  for (const seg of segments) {
    if (seg.kind === "added") summary.addedSpans += 1;
    else if (seg.kind === "removed") summary.removedSpans += 1;
    else if (seg.kind === "substitution") summary.substitutions += 1;
    if (seg.changeIndex !== undefined) summary.changes += 1;
  }
  return summary;
}

function excerpt(text: string, max = 200): string {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length > max ? `${flat.slice(0, max)}…` : flat;
}

export interface CompareReportInput {
  originalName: string;
  revisedName: string;
  date: string;
  blocksAdded: number;
  blocksRemoved: number;
  unchanged: number;
  modified: number;
  wordsAdded: number;
  wordsRemoved: number;
  segments: DiffSegment[];
  criticMarkup: string;
}

/** Markdown (or plain-text) comparison report for export. */
export function buildCompareReport(input: CompareReportInput, markdown: boolean): string {
  const summary = summarizeSegments(input.segments);
  const lines: string[] = [];
  const h = (level: number, text: string) =>
    markdown ? `${"#".repeat(level)} ${text}` : text.toUpperCase();

  lines.push(h(1, "Document comparison"), "");
  lines.push(`- Original: ${input.originalName}`);
  lines.push(`- Revised: ${input.revisedName}`);
  lines.push(`- Date: ${input.date}`, "");

  lines.push(h(2, "Summary"), "");
  const rows: [string, number][] = [
    ["Changes", summary.changes],
    ["Added spans", summary.addedSpans],
    ["Removed spans", summary.removedSpans],
    ["Substitutions", summary.substitutions],
    ["Blocks added", input.blocksAdded],
    ["Blocks removed", input.blocksRemoved],
    ["Blocks modified", input.modified],
    ["Blocks unchanged", input.unchanged],
    ["Words added", input.wordsAdded],
    ["Words removed", input.wordsRemoved],
  ];
  if (markdown) {
    lines.push("| Metric | Count |", "| --- | ---: |");
    for (const [label, value] of rows) lines.push(`| ${label} | ${value} |`);
  } else {
    for (const [label, value] of rows) lines.push(`${label}: ${value}`);
  }
  lines.push("");

  lines.push(h(2, "Changes"), "");
  const changes = input.segments.filter((s) => s.changeIndex !== undefined);
  if (changes.length === 0) {
    lines.push("No changes.", "");
  } else {
    changes.forEach((seg, i) => {
      if (seg.kind === "added") lines.push(`${i + 1}. Added: ${excerpt(seg.text)}`);
      else if (seg.kind === "removed") lines.push(`${i + 1}. Removed: ${excerpt(seg.text)}`);
      else if (seg.kind === "substitution") {
        lines.push(
          `${i + 1}. Changed: ${excerpt(seg.oldText ?? "")} → ${excerpt(seg.newText ?? "")}`,
        );
      }
    });
    lines.push("");
  }

  lines.push(h(2, "Merged diff (CriticMarkup)"), "");
  if (markdown) {
    // Fence longer than any backtick run inside the content.
    const longest = Math.max(0, ...[...input.criticMarkup.matchAll(/`+/g)].map((x) => x[0].length));
    const fence = "`".repeat(Math.max(3, longest + 1));
    lines.push(fence, input.criticMarkup, fence, "");
  } else {
    lines.push(input.criticMarkup, "");
  }
  return lines.join("\n");
}
