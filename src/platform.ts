import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Item } from './api';

export const openSettings = () => invoke<void>('open_settings');
export const newWindow = (payload?: unknown) => invoke<void>('new_window', { payload: payload ?? null });
export const getStartup = () => invoke<{ main: boolean; label: string; payload: unknown }>('startup');
export const watchFolders = (paths: string[]) => invoke<void>('watch_folders', { paths });
export const onChange = (fn: (paths: string[]) => void) =>
  listen<string[]>('library-changed', event => fn(event.payload));
export const quickFolders = () => invoke<string[]>('quick_folders');
export const diskSpace = (path: string) => invoke<{ free: number; total: number }>('disk_space', { path });
export const setVisibility = (hidden: boolean | null, system: boolean | null, extensions: boolean | null) =>
  invoke<{ hidden: boolean; system: boolean; extensions: boolean }>('set_visibility', { hidden, system, extensions });

export async function searchDirectory(path: string, query: string, recursive: boolean, onItems: (items: Item[]) => void, signal: AbortSignal) {
  if (signal.aborted) return 0;
  const id = crypto.randomUUID();
  const results = new Channel<Item[]>();
  results.onmessage = items => { if (!signal.aborted) onItems(items); };
  const cancel = () => { void invoke('cancel_search', { id }).catch(() => {}); };
  signal.addEventListener('abort', cancel, { once: true });
  try {
    return await invoke<number>('search_directory', { id, path, query, recursive, results });
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}

const waiting: (() => void)[] = [];
let available = 4;
export async function nativeImage(path: string, size: number, iconOnly = false): Promise<string> {
  if (available) available--;
  else await new Promise<void>(resolve => waiting.push(resolve));
  try {
    return await invoke<string>('native_image', { path, size: Math.round(size), iconOnly });
  } finally {
    const next = waiting.shift();
    if (next) next();
    else available++;
  }
}
