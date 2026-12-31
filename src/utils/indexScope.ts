import { pathKey } from './pathKey';

// Only the global picker can acknowledge that the whole machine was scanned.
export function coversAllDrives(folder: string | null, drives: string[], selected: string[]) {
  const roots = new Set(selected.map(pathKey));
  return !folder && drives.length > 0 && drives.every(drive => roots.has(pathKey(drive)));
}
