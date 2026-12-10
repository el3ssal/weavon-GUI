/**
 * Frontend unit tests (item 16) — Node's built-in test runner, no
 * extra dependencies. Run: npm test
 * Covers the pure modules (diff, find, errors) and en/ar i18n parity.
 */
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildCompareReport,
  parseCriticMarkup,
  summarizeSegments,
} from "../src/diff.ts";
import { findMatches } from "../src/find.ts";
import { localiseDiagnostic, localiseError } from "../src/errors.ts";
import { en } from "../src/i18n/en.ts";
import { ar } from "../src/i18n/ar.ts";

/* ---------------- diff.ts ---------------- */

test("parseCriticMarkup splits context and every change kind", () => {
  const segs = parseCriticMarkup(
    "a {++new++} b {--old--} {~~x~>y~~} {==hi==} {>>note<<} z",
  );
  assert.deepEqual(
    segs.map((s) => s.kind),
    ["context", "added", "context", "removed", "context",
     "substitution", "context", "highlight", "context", "comment", "context"],
  );
  const sub = segs.find((s) => s.kind === "substitution");
  assert.equal(sub?.oldText, "x");
  assert.equal(sub?.newText, "y");
  // Only added/removed/substitution are navigable changes.
  assert.deepEqual(
    segs.filter((s) => s.changeIndex !== undefined).map((s) => s.changeIndex),
    [0, 1, 2],
  );
});

test("parseCriticMarkup handles empty and plain text", () => {
  assert.deepEqual(parseCriticMarkup(""), []);
  assert.deepEqual(parseCriticMarkup("plain"), [{ kind: "context", text: "plain" }]);
});

test("summarizeSegments counts spans and changes", () => {
  const summary = summarizeSegments(
    parseCriticMarkup("{++a++}{++b++}{--c--}{~~d~>e~~}{==f==}"),
  );
  assert.deepEqual(summary, {
    changes: 4,
    addedSpans: 2,
    removedSpans: 1,
    substitutions: 1,
  });
});

test("buildCompareReport fences CriticMarkup safely", () => {
  const report = buildCompareReport(
    {
      originalName: "a.md",
      revisedName: "b.md",
      date: "2026-12-10",
      blocksAdded: 1,
      blocksRemoved: 0,
      unchanged: 2,
      modified: 1,
      wordsAdded: 3,
      wordsRemoved: 1,
      segments: parseCriticMarkup("{++x++}"),
      criticMarkup: "```\n{++x++}\n```",
    },
    true,
  );
  assert.match(report, /# Document comparison/);
  assert.match(report, /1\. Added: x/);
  assert.match(report, /````\n```/); // fence longer than inner run
});

/* ---------------- find.ts ---------------- */

test("findMatches is case-insensitive by default flag", () => {
  assert.deepEqual(findMatches("Ab ab AB", "ab", false), [
    { start: 0, end: 2 },
    { start: 3, end: 5 },
    { start: 6, end: 8 },
  ]);
  assert.deepEqual(findMatches("Ab ab AB", "ab", true), [{ start: 3, end: 5 }]);
});

test("findMatches handles empty query and non-overlapping hits", () => {
  assert.deepEqual(findMatches("aaa", "", false), []);
  assert.deepEqual(findMatches("aaaa", "aa", true), [
    { start: 0, end: 2 },
    { start: 2, end: 4 },
  ]);
  assert.deepEqual(findMatches("abc", "z", false), []);
});

/* ---------------- errors.ts ---------------- */

test("localiseError translates app_error codes and keeps detail", () => {
  const msg = localiseError("app_error:not_found:C:\\docs\\a.md", ar);
  assert.ok(msg.startsWith(ar.appErrNotFound));
  assert.ok(msg.includes("C:\\docs\\a.md"));
  assert.equal(localiseError("app_error:permission:", en), en.appErrPermission);
});

test("localiseError translates ai_error codes", () => {
  const msg = localiseError("ai_error:rate_limit:429 from provider", ar);
  assert.ok(msg.startsWith(ar.aiErrRateLimit));
  assert.ok(msg.includes("429 from provider"));
});

test("localiseError passes unknown codes and raw text through", () => {
  assert.equal(localiseError("app_error:bogus:x", en), "app_error:bogus:x");
  assert.equal(localiseError("something odd happened", en), "something odd happened");
});

test("localiseError classifies known raw messages as fallback", () => {
  const msg = localiseError("cannot open file: Permission denied (os error 13)", ar);
  assert.ok(msg.startsWith(ar.appErrPermission));
  assert.ok(msg.includes("os error 13"));
});

test("localiseDiagnostic knows engine codes, null otherwise", () => {
  assert.equal(localiseDiagnostic("W_DIAGRAM_UNSUPPORTED", ar), ar.diagWDiagramUnsupported);
  assert.equal(localiseDiagnostic("E_PARSE", en), en.diagEParse);
  assert.equal(localiseDiagnostic("W_SOMETHING_NEW", en), null);
});

/* ---------------- i18n parity ---------------- */

test("en and ar dictionaries have identical keys", () => {
  assert.deepEqual(Object.keys(ar).sort(), Object.keys(en).sort());
});

test("no dictionary value is empty", () => {
  for (const [name, dict] of [["en", en], ["ar", ar]] as const) {
    for (const [key, value] of Object.entries(dict)) {
      assert.ok(value.trim().length > 0, `${name}.${key} is empty`);
    }
  }
});
