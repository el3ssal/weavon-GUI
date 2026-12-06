import { open, save } from "@tauri-apps/plugin-dialog";

/** Pick one or more files. Returns an empty array when the user cancels. */
export async function pickFiles(filters?: { name: string; extensions: string[] }[]): Promise<string[]> {
  const result = await open({ multiple: true, filters });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}

/** Pick a single file. Returns null when the user cancels. */
export async function pickFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
  const result = await open({ multiple: false, filters });
  if (!result) return null;
  return Array.isArray(result) ? (result[0] ?? null) : result;
}

/** Pick a folder. Returns null when the user cancels. */
export async function pickFolder(): Promise<string | null> {
  const result = await open({ multiple: false, directory: true });
  if (!result) return null;
  return Array.isArray(result) ? (result[0] ?? null) : result;
}

/** Show a save-file dialog. Returns null when the user cancels. */
export async function pickSaveFile(
  defaultPath?: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  return await save({ defaultPath, filters });
}
