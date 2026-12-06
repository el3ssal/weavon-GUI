// prepare-icons.mjs — regenerate binary app-icon files from icons.b64.json.
//
// The GitHub connector can only push text files, so the binary icons are
// stored as base64 text in src-tauri/icons/icons.b64.json and decoded here.
// Runs automatically before every `npm run build` (package.json "prebuild").
// Run manually with: node scripts/prepare-icons.mjs
// The decoded files are git-ignored; only the .b64.json is committed.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "src-tauri",
  "icons",
);
const data = JSON.parse(readFileSync(join(dir, "icons.b64.json"), "utf8"));

for (const [name, b64] of Object.entries(data.files)) {
  writeFileSync(join(dir, name), Buffer.from(b64, "base64"));
  console.log(`wrote ${name}`);
}
console.log("icons ready");
