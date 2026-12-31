import { invoke } from '@tauri-apps/api/core';

export type Mode = 'browse' | 'tags' | 'full';
export const modeNames: Record<Mode, string> = {
  browse: '純瀏覽',
  tags: '僅儲存標籤',
  full: '完整管理',
};

export interface FolderSetting {
  path: string;
  mode: Mode;
}

export interface EffectiveMode {
  mode: Mode;
  source: string | null;
  explicit: boolean;
}

export function folderMode(path: string): Promise<EffectiveMode> {
  return invoke('folder_mode', { path });
}

export function setFolderMode(path: string, mode: Mode | null): Promise<FolderSetting[]> {
  return invoke('set_folder_mode', { path, mode });
}

export function listFolderModes(): Promise<FolderSetting[]> {
  return invoke('list_folder_modes');
}
