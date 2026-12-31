import { shallowRef } from 'vue';
export const manualPaths=shallowRef<string[]|null>(null);
import { invoke } from '@tauri-apps/api/core';
import type { FolderRulePreset, ItemType } from '../api';

export interface FolderRuleSettings {
  local: FolderRulePreset | null;
  parent: string | null;
  inherited: FolderRulePreset | null;
}
export interface FolderRuleChoice {
  path: string;
  presetId: number | null;
  presetIds?:number[]; paths?:string[]; excluded?:string[]; files?:boolean; folders?:boolean;
  recursive: boolean;
  existing: boolean;
  clear: boolean;
}
export interface FolderPlan {
  snapshot: string;
  files: number;
  folders: number;
  changes: { path: string; added: string[]; removed: string[] }[];
}

export const boundType = (types: ItemType[], preset?: FolderRulePreset | null) =>
  types.find(t => t.id === preset?.presetTypeId && t.name === preset.presetName);

export function ruleChoice(path: string, presetId: number | null, recursive: boolean, existing: boolean, clear: boolean, hasRules: boolean): FolderRuleChoice {
  return {
    path, presetId, recursive: presetId != null && presetId > 0 && recursive,
    existing: hasRules && existing,
    clear: hasRules && existing && clear,
  };
}

export const loadSettings = (path: string) =>
  invoke<FolderRuleSettings>('folder_rule_settings', { path });
export const previewRules = (input: FolderRuleChoice) =>
  invoke<FolderPlan>('preview_folder_rules', { input });
export const saveRules = (input: FolderRuleChoice, preview?: FolderPlan | null) =>
  invoke<FolderPlan>('apply_folder_rules', { input, expected: preview?.snapshot ?? null });
