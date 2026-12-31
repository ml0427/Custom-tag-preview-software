import { describe, expect, it, vi } from 'vitest';
import type { FolderRulePreset, ItemType } from '../api';
import { invoke } from '@tauri-apps/api/core';
import { boundType, ruleChoice, saveRules } from './scanPlan';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

describe('folder rule plan', () => {
  it('requires both a matching stable id and name when reading assignments from another PC', () => {
    const type = { id: 8, name: 'comic' } as ItemType;
    const preset = { presetTypeId: 8, presetName: 'comic' } as FolderRulePreset;
    expect(boundType([type], preset)).toBe(type);
    expect(boundType([type], { ...preset, presetName: 'other' })).toBeUndefined();
    expect(boundType([type], { ...preset, presetTypeId: 7 })).toBeUndefined();
  });
  it('never clears existing labels when no rules apply or processing is deferred', () => {
    expect(ruleChoice('X:/', 7, false, true, true, false)).toMatchObject({ existing: false, clear: false });
    expect(ruleChoice('X:/', 7, false, false, true, true)).toMatchObject({ existing: false, clear: false });
    expect(ruleChoice('X:/', 7, true, true, true, true)).toMatchObject({ existing: true, clear: true, recursive: true });
  });
  it('passes the reviewed snapshot if present and allows saving without preview', async () => {
    const input = ruleChoice('X:/', 7, false, true, false, true);
    await saveRules(input, { snapshot: 'reviewed', changes: [], files: 4, folders: 1 });
    expect(invoke).toHaveBeenCalledWith('apply_folder_rules', { input, expected: 'reviewed' });
    await saveRules(input, null);
    expect(invoke).toHaveBeenLastCalledWith('apply_folder_rules', { input, expected: null });
  });
});
