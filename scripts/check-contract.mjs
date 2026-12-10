#!/usr/bin/env node
/**
 * TS <-> Rust Tauri contract check (item 16).
 *
 * Tauri deserialises command arguments by name. Without
 * `#[tauri::command(rename_all = "...")]` it expects camelCase keys
 * for snake_case Rust parameters (`from_dir` -> `fromDir`). A
 * snake_case key from TypeScript is silently ignored, so a required
 * argument fails the whole invoke and an Option argument silently
 * becomes None. This script fails the build on any drift:
 *
 *  - every command registered in `generate_handler!` is defined with
 *    `#[tauri::command]` and invoked from `src/api.ts`, and vice versa;
 *  - every argument key passed to `invoke(...)` is exactly the key
 *    Tauri expects for that command's parameters (no missing
 *    required keys, no unknown keys).
 *
 * DTO struct fields inside a single `req` argument are serde's domain
 * (snake_case) and are not checked here.
 *
 * Run: node scripts/check-contract.mjs   (also wired into npm build)
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const libRs = readFileSync(join(root, "src-tauri/src/lib.rs"), "utf8");
const apiTs = readFileSync(join(root, "src/api.ts"), "utf8");

const problems = [];

/* ---------------- Rust side ---------------- */

// Tauri-injected parameters never come from the frontend.
const INJECTED = /\b(State|AppHandle|Window|WebviewWindow|Channel|Request)\b/;

function camel(snake) {
  return snake.replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase());
}

/** Split on commas that are not nested in <>, () or []. */
function splitTopLevel(text) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "<" || c === "(" || c === "[") depth++;
    else if (c === ">" || c === ")" || c === "]") depth--;
    else if (c === "," && depth === 0) {
      parts.push(text.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(text.slice(start));
  return parts.map((p) => p.trim()).filter(Boolean);
}

/** Read a balanced (...) group starting at the '(' index. */
function balanced(text, openIdx, open, close) {
  let depth = 0;
  for (let i = openIdx; i < text.length; i++) {
    if (text[i] === open) depth++;
    else if (text[i] === close) {
      depth--;
      if (depth === 0) return { body: text.slice(openIdx + 1, i), end: i };
    }
  }
  throw new Error(`unbalanced ${open}${close} at offset ${openIdx}`);
}

/** command name -> { expectedKeys: Map<key, {param, optional}> } */
const rustCommands = new Map();
const cmdRe = /#\[tauri::command(\(([^)]*)\))?\]\s*(?:pub\s+)?(?:async\s+)?fn\s+([a-z0-9_]+)\s*\(/g;
for (const m of libRs.matchAll(cmdRe)) {
  const attr = m[2] ?? "";
  const name = m[3];
  const renameAll = /rename_all\s*=\s*"([^"]+)"/.exec(attr)?.[1];
  const { body } = balanced(libRs, m.index + m[0].length - 1, "(", ")");
  const expectedKeys = new Map();
  for (const param of splitTopLevel(body)) {
    const colon = param.indexOf(":");
    if (colon === -1) continue;
    const paramName = param.slice(0, colon).trim().replace(/^mut\s+/, "");
    const type = param.slice(colon + 1).trim();
    if (INJECTED.test(type)) continue;
    const key =
      renameAll === "snake_case" ? paramName : camel(paramName);
    expectedKeys.set(key, {
      param: paramName,
      optional: /^Option\s*</.test(type),
    });
  }
  rustCommands.set(name, { expectedKeys });
}

const handlerMatch = /generate_handler!\[([\s\S]*?)\]/.exec(libRs);
if (!handlerMatch) problems.push("generate_handler! not found in lib.rs");
const registered = new Set(
  (handlerMatch?.[1] ?? "")
    .split(",")
    .map((s) => s.trim())
    .filter((s) => /^[a-z0-9_]+$/.test(s)),
);

/* ---------------- TypeScript side ---------------- */

/** command name -> Set of argument keys passed to invoke() */
const tsInvokes = new Map();
const invokeRe = /invoke\s*(?:<[^;()]*?>)?\s*\(\s*"([a-z0-9_]+)"/g;
for (const m of apiTs.matchAll(invokeRe)) {
  const name = m[1];
  let rest = apiTs.slice(m.index + m[0].length);
  const keys = new Set();
  const argMatch = /^\s*,\s*\{/.exec(rest);
  if (argMatch) {
    const openIdx = m.index + m[0].length + argMatch[0].length - 1;
    const { body } = balanced(apiTs, openIdx, "{", "}");
    // Depth-1 keys only: `key:`, shorthand `key,` / `key }`, "key":
    let depth = 0;
    let i = 0;
    while (i < body.length) {
      const c = body[i];
      if (c === "{" || c === "[" || c === "(") depth++;
      else if (c === "}" || c === "]" || c === ")") depth--;
      else if (depth === 0) {
        const keyMatch = /^([A-Za-z_$][A-Za-z0-9_$]*)\s*(?::|,|$)/.exec(
          body.slice(i),
        );
        const prev = body.slice(0, i).trimEnd().at(-1);
        if (keyMatch && (prev === undefined || prev === ",")) {
          keys.add(keyMatch[1]);
          i += keyMatch[1].length;
          continue;
        }
      }
      i++;
    }
  }
  if (tsInvokes.has(name)) problems.push(`api.ts invokes "${name}" twice`);
  tsInvokes.set(name, keys);
}

/* ---------------- Compare ---------------- */

for (const name of registered) {
  if (!rustCommands.has(name))
    problems.push(`registered command "${name}" has no #[tauri::command] fn`);
  if (!tsInvokes.has(name))
    problems.push(`registered command "${name}" is never invoked in api.ts`);
}
for (const name of rustCommands.keys()) {
  if (!registered.has(name))
    problems.push(`command "${name}" is defined but not registered`);
}
for (const [name, keys] of tsInvokes) {
  const rust = rustCommands.get(name);
  if (!rust) {
    problems.push(`api.ts invokes unknown command "${name}"`);
    continue;
  }
  for (const key of keys) {
    if (!rust.expectedKeys.has(key)) {
      const hint = [...rust.expectedKeys.entries()]
        .find(([, v]) => v.param === key)
        ? ` (Tauri expects "${camel(key)}" for Rust parameter \`${key}\`)`
        : "";
      problems.push(`${name}: api.ts passes unknown key "${key}"${hint}`);
    }
  }
  for (const [key, { param, optional }] of rust.expectedKeys) {
    if (!keys.has(key) && !optional)
      problems.push(
        `${name}: api.ts does not pass required key "${key}" (Rust parameter \`${param}\`)`,
      );
  }
}

if (problems.length > 0) {
  console.error(`Tauri contract check FAILED (${problems.length} problem(s)):`);
  for (const p of problems) console.error(`  - ${p}`);
  process.exit(1);
}
console.log(
  `Tauri contract check OK: ${registered.size} commands, argument keys match.`,
);
