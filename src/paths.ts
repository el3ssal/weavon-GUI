/**
 * Pure path helpers shared by pages (no Tauri imports, unit-tested).
 * Comparisons are case-insensitive and separator-insensitive: the
 * app is Windows-first, where `C:\Docs\A.md` and `c:/docs/a.md`
 * are the same file. A false positive only ever blocks a write
 * that would have overwritten its own input.
 */

export function normalizePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function samePath(a: string, b: string): boolean {
  return normalizePath(a) === normalizePath(b);
}

function separatorOf(path: string): string {
  return path.includes("\\") && !path.includes("/") ? "\\" : "/";
}

export function dirName(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : i === 0 ? path.slice(0, 1) : "";
}

export function fileStem(path: string): string {
  const name = path.replace(/\\/g, "/").split("/").pop() ?? path;
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(0, i) : name;
}

function joinPath(dir: string, name: string): string {
  if (!dir) return name;
  const sep = separatorOf(dir);
  return dir.endsWith("/") || dir.endsWith("\\") ? `${dir}${name}` : `${dir}${sep}${name}`;
}

/**
 * Planned output path per convert input, mirroring the backend
 * naming (`<output dir or input dir>/<stem>.<to format>`), with
 * same-stem collisions disambiguated as `stem-2`, `stem-3`, …
 * instead of racing onto one file (FE-3).
 */
export function plannedConvertOutputs(
  inputs: string[],
  outputDir: string | null,
  toFormat: string,
): string[] {
  const used = new Set<string>();
  return inputs.map((input) => {
    const dir = outputDir ?? dirName(input);
    const stem = fileStem(input) || "output";
    let candidate = joinPath(dir, `${stem}.${toFormat}`);
    for (let n = 2; used.has(normalizePath(candidate)); n += 1) {
      candidate = joinPath(dir, `${stem}-${n}.${toFormat}`);
    }
    used.add(normalizePath(candidate));
    return candidate;
  });
}

/** Values that occur more than once (case-insensitive), each once. */
export function duplicateValues(values: string[]): string[] {
  const seen = new Set<string>();
  const dupes: string[] = [];
  for (const value of values) {
    const key = value.toLowerCase();
    if (seen.has(key)) {
      if (!dupes.some((d) => d.toLowerCase() === key)) dupes.push(value);
    } else {
      seen.add(key);
    }
  }
  return dupes;
}
