import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { folderMode, setFolderMode, listFolderModes } from '../folderPolicy';
import { applyTags } from '../tagGroups';
import { contextMenu, dragAction, fileAction, fileDropPaths, job, tagEntries } from './useFileOperations';

const toast = vi.hoisted(() => vi.fn());
vi.mock('../folderPolicy', async importActual => ({
  ...await importActual<typeof import('../folderPolicy')>(),
  folderMode: vi.fn(), setFolderMode: vi.fn(), listFolderModes: vi.fn(),
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('../tagGroups', () => ({
  tagMenuData: async () => ({tags:[], groups:[], frequent:[]}),
  applyTags: vi.fn(),
}));
vi.mock('./useToast', () => ({ useToast: () => ({ show: toast, confirm: vi.fn() }) }));
const call = vi.mocked(invoke);
beforeEach(() => {
  vi.clearAllMocks();
  call.mockReset();
  vi.mocked(folderMode).mockResolvedValue({ mode: 'browse', explicit: false, source: null });
  vi.mocked(listFolderModes).mockResolvedValue([]);
  vi.mocked(setFolderMode).mockResolvedValue([]);
});

describe('檔案操作入口', () => {
  it('Windows 的剪下命令只寫入一次，取消選單不改檔', async () => {
    call.mockResolvedValueOnce('cut').mockResolvedValueOnce(undefined).mockResolvedValueOnce('');
    const paths = ['C:/a.txt','D:/b.txt'];
    expect(await contextMenu(paths, null)).toBe('');
    expect(await contextMenu(paths, null)).toBe('');
    expect(call.mock.calls.map(args => args[0])).toEqual(['native_menu','write_clipboard','native_menu']);
    expect(call.mock.calls[1]?.[1]).toEqual({ paths, action:'cut' });
  });
  it('貼上剪下的項目只啟動一次跨目錄搬移', async () => {
    const paths = ['C:/a.txt'];
    call.mockResolvedValueOnce({paths,cut:true}).mockResolvedValueOnce({
      completed: [{ source: paths[0], destination:'D:/a.txt' }], cancelled:false, skipped:[], pending:[], failed:[],
    });
    await fileAction('paste', [], 'D:/');
    expect(call.mock.calls.map(args => args[0])).toEqual(['read_clipboard','transfer_files']);
    expect(call.mock.calls[1]?.[1]).toMatchObject({ paths, destination:'D:/', action:'move', conflict:'ask' });
    expect(job.id).toBe('');
  });
  it('拖放修飾鍵對應預設、複製、搬移、捷徑', () => {
    const plain = {ctrlKey:false,shiftKey:false,altKey:false};
    expect([plain,{...plain,ctrlKey:true},{...plain,shiftKey:true},{...plain,altKey:true}].map(dragAction)).toEqual(['auto','copy','move','link']);
  });
  it('分組和常用可共用標籤，巢狀群組保留順序且忽略已失效識別碼', () => {
    const t = {id:1,name:'重要'};
    const entries = tagEntries({tags:[t], frequent:[t], groups:[
      {id:2,name:'工作',parentId:null,expanded:true,tagIds:[1,3]},
      {id:3,name:'送審',parentId:2,expanded:false,tagIds:[1]},
    ]});
    expect(entries[2]).toEqual({label:'工作',children:[
      {label:'送審',children:[{label:'重要',action:'tag:1'}]},
      {label:'重要',action:'tag:1'},
    ]});
  });
});

describe('檔案拖放目的地', () => {
  it.each(['auto', 'move'])('%s 忽略同目錄項目，混合來源其餘路徑維持原順序', action => {
    const paths = ['C:\\相簿\\A.jpg', 'd:/Books/書.zip', 'D:\\BOOKS\\子目錄\\', 'D:/Books2/B.zip'];
    expect(fileDropPaths(paths, 'd:\\books\\', action)).toEqual(['C:\\相簿\\A.jpg', 'D:/Books2/B.zip']);
  });

  it('拖回磁碟根目錄或 UNC 分享根目錄時也視為原地', () => {
    expect(fileDropPaths(['D:\\book.zip'], 'd:/', 'auto')).toEqual([]);
    expect(fileDropPaths(['\\\\NAS\\Books\\book.zip'], '//nas/books/', 'move')).toEqual([]);
  });

  it('拖進選取中的資料夾時，所有動作都取消整批', () => {
    for (const action of ['auto', 'move', 'copy', 'link']) {
      expect(fileDropPaths(['D:/other.zip', 'C:\\Books', 'E:/folder'], 'c:/books/', action)).toEqual([]);
    }
  });

  it('Ctrl 複製與 Alt 建立捷徑可留在原目錄，其他目的地不限動作', () => {
    const paths = ['D:/Books/封面.jpg', 'D:/Books/第二集'];
    for (const action of ['copy', 'link']) {
      expect(fileDropPaths([...paths], 'd:\\books', action)).toEqual(paths);
    }
    for (const action of ['auto', 'move', 'copy', 'link']) {
      expect(fileDropPaths([...paths], 'E:/備份', action)).toEqual(paths);
    }
  });
});

describe('右鍵資料夾管理', () => {
  type Entry = { label: string; action?: string; children?: Entry[] };
  function entries() {
    const native = call.mock.calls.find(([name]) => name === 'native_menu');
    const args = native?.[1] as { items: Entry[]; custom: boolean };
    expect(args.custom).toBe(false);
    expect(args.items[0].label).toBe('檔案支配者');
    return args.items[0].children!;
  }
  const path = 'D:\\書籍';
  const child = path + '\\相簿';

  it('空白處顯示三種模式，未明確設定時不顯示移除，保留索引重建', async () => {
    call.mockResolvedValueOnce('mode:tags');
    await expect(contextMenu([],path)).resolves.toBe('');
    expect(folderMode).toHaveBeenCalledWith(path);
    const menu = entries();
    expect(menu[0].label).toBe('資料夾管理 · 純瀏覽');
    expect(menu[0].children?.map(entry => entry.action)).toEqual(['mode:browse','mode:tags','mode:full']);
    expect(menu.map(entry => entry.action)).toContain('rebuild');
    expect(menu.map(entry => entry.action)).not.toContain('rules');
    expect(setFolderMode).toHaveBeenCalledWith(path,'tags');
  });

  it('單一資料夾以本身為準，明確設定可改回繼承', async () => {
    vi.mocked(folderMode).mockResolvedValueOnce({ mode:'full', explicit:true, source:child });
    call.mockResolvedValueOnce('mode:inherit');
    await contextMenu([child],path,true);
    expect(folderMode).toHaveBeenCalledWith(child);
    const menu = entries();
    const management = menu.find(entry => entry.label === '資料夾管理 · 完整管理');
    expect(management?.children?.at(-1)?.action).toBe('mode:inherit');
    expect(menu.map(entry => entry.action)).toEqual(expect.arrayContaining(['rules','applyRules','editTags','rebuild']));
    expect(setFolderMode).toHaveBeenCalledWith(child,null);
  });

  it('純瀏覽提示指向左側目錄與資料夾右鍵選單', async () => {
    call.mockResolvedValueOnce('modeHelp');
    await contextMenu([child + '\\book.zip'], path);
    expect(toast).toHaveBeenCalledWith(expect.stringMatching(/左側「目錄」.*「資料夾管理」.*右鍵/), 'info', 6000);
    expect(setFolderMode).not.toHaveBeenCalled();
  });

  it('檔案只查父層，純瀏覽不提供寫入或規則選項，保留閱讀器', async () => {
    call.mockResolvedValueOnce('tag:123');
    await contextMenu([child + '\\book.zip'],path);
    expect(folderMode).toHaveBeenCalledWith(child);
    const menu = entries();
    expect(menu.map(entry => entry.action)).toEqual(['read','modeHelp']);
    expect(applyTags).not.toHaveBeenCalled();
    expect(setFolderMode).not.toHaveBeenCalled();
  });

  it('僅儲存標籤允許直接貼標，不提供自動管理規則', async () => {
    vi.mocked(folderMode).mockResolvedValueOnce({ mode:'tags', source:path, explicit:false });
    call.mockResolvedValueOnce('tag:23');
    await contextMenu([child],path,true);
    expect(entries().map(entry => entry.label)).toContain('貼上標籤');
    expect(entries().some(entry => ['rules','applyRules'].includes(entry.action ?? ''))).toBe(false);
    expect(applyTags).toHaveBeenCalledWith([child],[23]);
  });

  it('多選以最近一層設定為準，遇到純瀏覽時不執行局部貼標', async () => {
    vi.mocked(listFolderModes).mockResolvedValue([{path, mode:'full'}, {path:child, mode:'browse'}]);
    const paths = [path + '\\file.txt', 'd:/書籍/相簿/作品.pdf'];
    call.mockResolvedValueOnce('tag:42');
    await contextMenu(paths,null);
    expect(entries().map(entry => entry.action)).toEqual(['modeHelp']);
    expect(applyTags).not.toHaveBeenCalled();
    expect(listFolderModes).toHaveBeenCalledTimes(1);
    expect(folderMode).not.toHaveBeenCalled();
  });

  it('純瀏覽的原生選單啟動失敗時不顯示含寫入選項的舊選單', async () => {
    call.mockRejectedValueOnce(new Error('無法開啟原生選單'));
    await expect(contextMenu([child],path,true)).resolves.toBe('');
    expect(toast).toHaveBeenCalledWith(expect.stringContaining('無法開啟原生選單'),'error',6500);
  });

  it('模式查詢失敗仍可操作 Windows 選單，拒絕儲存時不重新開啟舊選單', async () => {
    vi.mocked(folderMode).mockRejectedValueOnce(new Error('查詢失敗'));
    call.mockResolvedValueOnce('copy').mockResolvedValueOnce(undefined);
    await expect(contextMenu([child],path,true)).resolves.toBe('');
    expect(call).toHaveBeenCalledWith('write_clipboard',{ paths:[child],action:'copy' });
    expect(toast).toHaveBeenCalledWith(expect.stringContaining('查詢失敗'),'error',6500);
    vi.mocked(setFolderMode).mockRejectedValueOnce(new Error('儲存失敗'));
    call.mockResolvedValueOnce('mode:full');
    await expect(contextMenu([],path)).resolves.toBe('');
    expect(toast).toHaveBeenCalledWith(expect.stringContaining('儲存失敗'),'error',6500);
  });
});
