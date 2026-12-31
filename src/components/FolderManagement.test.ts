import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { folderMode, listFolderModes, modeNames, setFolderMode } from '../folderPolicy';
import FolderManagement from './FolderManagement.vue';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../platform', () => ({ onChange: vi.fn() }));

const call = vi.mocked(invoke);
const parent = 'D:\\收藏';
const child = parent + '\\尚未分類';

describe('資料夾管理', () => {
  beforeEach(() => call.mockReset());

  it('uses the current folder and leaves the dialog closed until requested', async () => {
    const html = await renderToString(createSSRApp(FolderManagement, { selectedPath: child }));
    expect(html).toContain(child);
    expect(html).toContain('aria-haspopup="dialog"');
    expect(html).not.toMatch(/<dialog[^>]* open/);
    expect(html).not.toContain('type="text"');
    expect(html).not.toContain('選擇資料夾');
    expect(html).toContain('已個別設定的資料夾');
    for (const title of Object.values(modeNames)) expect(html).toContain(title);
    expect(html).toMatch(/<input(?=[^>]*checked)(?=[^>]*value="browse")[^>]*>/);
    expect(html).toContain('不新增或修改 .ctp');
    expect(html).toContain('不自動套用規則');
    expect(html).toContain('縮圖快取');
    expect(html).toContain('type="submit" disabled');
    expect(call).not.toHaveBeenCalled();
  });

  it('shows only existing overrides on Home with no folder or write request', async () => {
    const html = await renderToString(createSSRApp(FolderManagement, { selectedPath: null }));
    expect(html).toContain('設定清單');
    expect(html).toContain('已個別設定的資料夾');
    expect(html).toMatch(/<details[^>]* open/);
    expect(html).not.toContain('<form');
    expect(html).not.toContain('<input');
    expect(call).not.toHaveBeenCalled();
  });

  it('distinguishes explicit browsing from inherited full management and the default mode', async () => {
    for (const response of [
      { mode: 'browse', source: null, explicit: false },
      { mode: 'full', source: parent, explicit: false },
      { mode: 'browse', source: child, explicit: true },
    ]) {
      call.mockResolvedValueOnce(response);
      await expect(folderMode(child)).resolves.toEqual(response);
      expect(call).toHaveBeenLastCalledWith('folder_mode', { path: child });
    }
  });

  it('reads and replaces explicit modes and sends null only to remove an override', async () => {
    const original = [{ path: parent, mode: 'full' }];
    call.mockResolvedValueOnce(original);
    await expect(listFolderModes()).resolves.toEqual(original);
    expect(call).toHaveBeenLastCalledWith('list_folder_modes');
    for (const mode of ['tags','browse','full',null] as const) {
      const response = mode ? [...original,{ path: child, mode }] : original;
      call.mockResolvedValueOnce(response);
      await expect(setFolderMode(child,mode)).resolves.toEqual(response);
      expect(call).toHaveBeenLastCalledWith('set_folder_mode', { path: child, mode });
    }
  });

  it('reports failed writes without attempting an alternative storage location', async () => {
    call.mockRejectedValueOnce(new Error('唯讀'));
    await expect(setFolderMode(child,'full')).rejects.toThrow('唯讀');
    expect(call).toHaveBeenCalledTimes(1);
  });
});
