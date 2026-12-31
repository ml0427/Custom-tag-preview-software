import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { folderMode, setFolderMode, listFolderModes } from '../folderPolicy';
import { popup, options, initial, type Option } from '../menu';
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
    call.mockResolvedValue('[]');
    const paths = ['C:/a.txt','D:/b.txt'];
    await pick(contextMenu(paths,null),{id:'cut',label:'剪下'});
    await pick(contextMenu(paths,null));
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
  it('取消傳輸直接關閉，不再顯示未處理清單', async () => {
    const paths = ['C:/a.png'];
    call.mockResolvedValueOnce({ paths, cut:false }).mockResolvedValueOnce({
      completed: [], cancelled:true, skipped:[], pending:paths, failed:[],
    });
    await fileAction('paste', [], 'D:/');
    expect(job.id).toBe('');
    expect(job.progress).toBeNull();
    expect(job.report).toBeNull();
    expect(toast).not.toHaveBeenCalled();
  });
  it.each([
    { skipped:['C:/a.png'], pending:[], failed:[], cancelled:false },
    { skipped:[], pending:['C:/a.png'], failed:[], cancelled:false },
    { skipped:[], pending:[], failed:[{ path:'C:/a.png', error:'讀取失敗' }], cancelled:false },
    { skipped:[], pending:['C:/b.png'], failed:[{ path:'C:/a.png', error:'讀取失敗' }], cancelled:true },
  ])('只在有失敗項目時顯示結果 $cancelled $failed', async result => {
    const report = { completed:[], ...result };
    call.mockResolvedValueOnce({ paths:['C:/a.png'], cut:false }).mockResolvedValueOnce(report);
    await fileAction('paste', [], 'D:/');
    expect(job.report).toEqual(result.failed.length ? report : null);
    job.report = null;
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


async function pick(pending:Promise<string>,item?:Option){
 await vi.waitFor(()=>expect(popup.value).toBeDefined())
 popup.value?.finish(item)
 return pending
}
describe('自訂右鍵選單',()=>{
 const path='D:/books'
 const ids=(mode:'browse'|'thumbs'|'tags'|'full',show:boolean,reader:boolean)=>options(initial('folder'),[],mode,show,reader,false).map(o=>o.id)
 it('隱藏標籤仍可調整規則及功能開關',()=>{
   expect(ids('browse',false,false)).toEqual(expect.arrayContaining(['rules','features','native']))
   expect(ids('thumbs',false,false)).not.toContain('quickTags')
   expect(ids('tags',true,true)).toContain('parse')
 })
 it('書本命令只在可閱讀的單一項目出現',()=>{
   expect(ids('full',true,true).slice(0,2)).toEqual(['open','read'])
   expect(ids('full',true,false)).not.toContain('read')
   expect(options(initial('multiple'),[],'tags',true,true,false).some(i=>i.id==='read')).toBe(false)
 })
 it('切換縮圖保留標籤設定',async()=>{
  vi.mocked(folderMode).mockResolvedValue({mode:'tags',source:null,explicit:false})
  call.mockResolvedValue('[]')
  await pick(contextMenu([],path),{id:'toggleThumbs',label:'縮圖'})
  expect(setFolderMode).toHaveBeenCalledWith(path,'full',false)
 })
 it('Windows 子選單依目前可用名稱比對',()=>{
   const native={label:'7-Zip',submenu:true,verb:''}
   const menu=options(initial('file'),[native],undefined,true,true,false)
   expect(menu.find(i=>i.id==='zip')?.native).toEqual(native)
   expect(menu.some(i=>i.id==='lock')).toBe(false)
 })
 it('找不到的 Windows 功能會消失，不留下空選單及多餘分隔線',()=>{
   expect(options([{id:'-'},{id:'group',children:[{id:'zip'}]},{id:'copy'},{id:'-'}],[],undefined,false,false,false).map(i=>i.id)).toEqual(['copy'])
 })
 it('原生查詢失敗仍有自訂功能',async()=>{
  call.mockRejectedValueOnce(new Error('unavailable'))
  expect(await pick(contextMenu([],path),{id:'rules',label:'規則'})).toBe('rules')
 })
 it('保留完整 Windows 選單並路由標準命令',async()=>{
   call.mockResolvedValueOnce('[]').mockResolvedValueOnce('rename')
   expect(await pick(contextMenu([path],null),{id:'native',label:'更多'})).toBe('rename')
 })
 it('設定儲存失敗不回退到其他選單',async()=>{
   call.mockResolvedValue('[]');vi.mocked(setFolderMode).mockRejectedValueOnce(new Error('儲存失敗'))
   expect(await pick(contextMenu([],path),{id:'toggleTags',label:'標籤'})).toBe('')
   expect(toast).toHaveBeenCalledWith(expect.stringContaining('儲存失敗'),'error',6500)
 })
})
