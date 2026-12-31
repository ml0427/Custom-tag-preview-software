import { invoke } from '@tauri-apps/api/core';

export type Mode = 'browse' | 'tags' | 'full' | 'thumbs';
export const modeNames: Record<Mode, string> = {
  browse: '皆關閉', tags:'標籤', thumbs:'縮圖', full:'標籤、縮圖',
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

export function setFolderMode(path: string, mode: Mode | null, recursive=false): Promise<FolderSetting[]> {
  return invoke('set_folder_mode', { path, mode, recursive });
}

export function listFolderModes(): Promise<FolderSetting[]> {
  return invoke('list_folder_modes');
}

export const hasTags = (mode:Mode) => mode==='tags'||mode==='full'
export const hasThumbs = (mode:Mode) => mode==='thumbs'||mode==='full'
export const modeFor = (tags:boolean,thumbs:boolean):Mode => tags ? thumbs?'full':'tags' : thumbs?'thumbs':'browse'
export const canReadPath = (path:string) => invoke<boolean>('readable_path',{path}).catch(()=>false)
