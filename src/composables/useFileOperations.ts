import { reactive, shallowRef } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Tag } from '../api';
import { tagMenuData, applyTags } from '../tagGroups';
import {folderMode,hasTags,hasThumbs,modeFor,setFolderMode,canReadPath} from '../folderPolicy'
import {pathKey} from '../utils/pathKey'
import {parentOf} from '../utils/explorer'
import {pinned} from './useExplorer'
import {choose,layout,options,shellOptions,type Kind} from '../menu'
import {manualPaths} from '../components/scanPlan'
import { useToast } from './useToast';

type MenuItem = { label: string; action?: string; children?: MenuItem[] };
type Progress = {
  jobId: string; stage: string; source: string; destination: string;
  completed: number; total: number; bytes: number; totalBytes: number;
  speed: number; eta: number; itemBytes: number; itemTotal: number;
};
type Report = {
  completed: {source: string; destination: string}[]; skipped: string[];
  pending: string[]; failed: {path: string; error: string}[]; cancelled: boolean;
};
type Request = { kind: 'folder' | 'tag' | 'search'; paths: string[]; tags?: Tag[] };
export const request = shallowRef<Request | null>(null);
export const job = reactive({
  id: '', title: '', background: false, progress: null as Progress | null, report: null as Report | null,
});
const { show, confirm } = useToast();
export const reportError = (e: unknown) => show(String(e), 'error', 6500);

export async function submitName(input: Request, value: string, ids: number[]) {
  if (input.kind === 'folder') await invoke('create_folder', { parent: input.paths[0], name: value });
  else if (input.kind === 'tag') await applyTags(input.paths, [], 'add', value);
  else await applyTags(input.paths, ids);
  request.value = null;
}

export async function control(command: string, applyAll = false) {
  if (job.id) await invoke('transfer_control', { jobId: job.id, command, applyAll }).catch(reportError);
}
function report(result: Report) {
  if (result.failed.length) {
    job.report = result;
    job.background = false;
    return;
  }
  if (result.cancelled) return;
  if (result.skipped.length || result.pending.length) {
    const counts = ['完成 ' + result.completed.length + ' 項'];
    if (result.skipped.length) counts.push('略過 ' + result.skipped.length + ' 項');
    if (result.pending.length) counts.push('未處理 ' + result.pending.length + ' 項');
    show(counts.join('，'));
    return;
  }
  show('已完成 ' + result.completed.length + ' 個項目', 'success');
}

async function transfer(paths: string[], destination: string, action: string, conflict: 'ask' | 'keepBoth' = 'ask') {
  if (!paths.length) return;
  if (job.id || job.report) {
    job.background = false;
    return show('請先處理目前的傳輸');
  }
  const jobId = crypto.randomUUID();
  job.title = ({ auto: '傳輸', copy: '複製', move: '搬移', link: '建立捷徑' } as Record<string,string>)[action] + '至 ' + destination;
  job.id = jobId;
  job.background = false;
  let stop: (() => void) | undefined;
  try {
    stop = await listen<Progress>('transfer-progress', ({ payload }) => {
      if (payload.jobId !== job.id) return;
      job.progress = payload;
      if (payload.stage === 'conflict') job.background = false;
    });
    report(await invoke<Report>('transfer_files', { jobId, paths, destination, action, conflict }));
  } finally {
    stop?.();
    job.id = '';
    job.progress = null;
  }
}
export async function fileAction(action: string, paths: string[], dir: string | null) {
  try {
    if (action === 'undo' || action === 'redo') {
      const state = await invoke<{undo: string | null; redo: string | null}>('undo_state');
      if (!state[action]) return show(action === 'undo' ? '沒有可復原的操作' : '沒有可重做的操作');
      await invoke(action + '_action');
      show((action === 'undo' ? '已復原 ' : '已重做 ') + state[action]);
    } else if (action === 'newFolder' && dir) {
      request.value = { kind: 'folder', paths: [dir] };
    } else if (action === 'paste' || action === 'pasteLink') {
      if (!dir) return show('請先開啟目的資料夾');
      const clip = await invoke<{ paths: string[]; cut: boolean }>('read_clipboard');
      if (!clip.paths.length) return show('剪貼簿中沒有檔案');
      await transfer(clip.paths, dir, action === 'pasteLink' ? 'link' : clip.cut ? 'move' : 'copy');
    } else if (paths.length) {
      if (['copy','cut','copyPath'].includes(action)) {
        await invoke('write_clipboard', { paths, action });
        show((action === 'cut' ? '已剪下 ' : '已複製 ') + paths.length + (action === 'copyPath' ? ' 個路徑' : ' 個項目'));
      } else if (action === 'properties') await invoke('properties', { path: paths[0] });
      else if (action === 'shortcut') {
        const parent = dir || paths[0].slice(0, paths[0].lastIndexOf('\\') + 1);
        await transfer(paths, parent, 'link');
      } else if (action === 'trash') {
        if (job.id || job.report) return show('請先處理目前的傳輸');
        if (await confirm('將 ' + paths.length + ' 個項目移到資源回收筒？\n' + paths.slice(0,3).join('\n'))) {
          job.title = '移到資源回收筒';
          report(await invoke<Report>('trash_items', { paths }));
        }
      }
    }
  } catch (e) { reportError(e); }
}

function entries(tags: Tag[]): MenuItem[] {
  return tags.map(tag => ({ label: tag.name, action: 'tag:' + tag.id }));
}
export function tagEntries({ groups, tags, frequent }: Awaited<ReturnType<typeof tagMenuData>>) {
  const byId = new Map(tags.map(t => [t.id, t]));
  const nest = (parentId: number | null): MenuItem[] =>
    groups.filter(g => g.parentId === parentId).map(g => ({
      label: g.name, children: [...nest(g.id), ...entries(g.tagIds.map(id => byId.get(id)).filter((t): t is Tag => !!t))],
    }));
  return [
    { label: '搜尋及多選標籤…', action: 'findTags' },
    { label: '常用', children: entries(frequent) }, ...nest(null),
    { label: '全部標籤', children: entries(tags) }, {label: ''},
    { label: '新增標籤…', action: 'newTag' },
  ];
}

let menuRequest=0
export async function contextMenu(paths:string[],dir:string|null,isDir=false,event?:MouseEvent,showTags?:boolean):Promise<string>{
 const turn=++menuRequest
 const kind:Kind=!paths.length?'blank':paths.length>1?'multiple':isDir?'folder':'file'
 const folder=kind==='folder'?paths[0]:kind==='blank'?dir:null
 const native={paths,dir,items:[],custom:false}
 try{
   const [mode,read,shell]=await Promise.all([
     folder?folderMode(folder).then(r=>r.mode).catch(()=>undefined):undefined,
     kind==='folder'?canReadPath(paths[0]):kind==='file'&&/\.(zip|cbz)$/i.test(paths[0]),
     shellOptions(paths,dir).catch(()=>[])
   ])
   if(turn!==menuRequest)return ''
   const items=options(layout(kind),shell,mode,showTags??(mode?hasTags(mode):false),read,!!folder&&pinned(folder))
   const choice=await choose(items.length?items:[{id:'native',label:'顯示更多選項'}],event)
   if(!choice)return ''
   let action=choice.id
   if(choice.native||action==='native'){
     const n=choice.native
     action=await invoke<string>('native_menu',{...native,selected:n?[n.label,n.verb,n.submenu]:null})
   }
   if(!action)return ''
   if(action==='parse'){manualPaths.value=[...paths];return ''}
   if(folder && ['toggleTags','toggleThumbs','batchFeatures'].includes(action)){
     const batch=action==='batchFeatures'
     if(batch&&!await confirm('套用至所有子資料夾？已有的功能開關也會更新。'))return ''
     const current=(await folderMode(folder)).mode
     await setFolderMode(folder,modeFor(hasTags(current)!==(action==='toggleTags'),hasThumbs(current)!==(action==='toggleThumbs')),batch)
     return ''
   }
   if(['cut','copy','paste','pasteLink','copyPath','trash','undo','redo','newFolder','shortcut','properties'].includes(action)){
     await fileAction(action,paths,folder&&action.startsWith('paste')?folder:dir)
     return ''
   }
   return action
 }catch(e){reportError(e);return ''}
}

const mime = 'application/x-ctp-files';
const dragKey = 'ctp:file-drag';
export function beginFileDrag(event: DragEvent, paths: string[]) {
  if (!paths.length || !event.dataTransfer) return;
  const id = crypto.randomUUID();
  event.dataTransfer.effectAllowed = 'all';
  event.dataTransfer.setData(mime, id);
  event.dataTransfer.setData('application/x-ctp-count-' + paths.length, String(paths.length));
  localStorage.setItem(dragKey, JSON.stringify({id, paths, time:Date.now()}));
  window.addEventListener('dragend', () => {
    // WebView2 may dispatch dragend in the source view before drop in the other window.
    window.setTimeout(() => {
      if (localStorage.getItem(dragKey)?.includes(id)) localStorage.removeItem(dragKey);
    }, 1500);
  }, {once:true});
}
export function isFileDrag(event: DragEvent) { return !!event.dataTransfer?.types.includes(mime); }
export function dragPaths(event: DragEvent): string[] {
  const id = event.dataTransfer?.getData(mime);
  if (!id) return [];
  try {
    const data = JSON.parse(localStorage.getItem(dragKey) ?? 'null');
    return data?.id === id && Date.now() - data.time < 300000 && Array.isArray(data.paths) ? data.paths : [];
  } catch { return []; }
}
export function dragAction(event: Pick<DragEvent, 'altKey'|'ctrlKey'|'shiftKey'>) {
  return event.altKey ? 'link' : event.ctrlKey ? 'copy' : event.shiftKey ? 'move' : 'auto';
}
function inFolder(path: string, target: string) {
  const parent = parentOf(path);
  return !!parent && pathKey(parent) === target;
}
export function fileDropPaths(paths: string[], destination: string, action: string): string[] {
  const target = pathKey(destination);
  // A folder in the dragged selection cannot be the target for its siblings.
  if (paths.some(path => pathKey(path) === target)) return [];
  if (action !== 'auto' && action !== 'move') return paths;
  return paths.filter(path => !inFolder(path, target));
}

async function transferDrop(paths: string[], destination: string, action: string) {
  const sources = fileDropPaths(paths, destination, action);
  if (!sources.length) return;
  const target = pathKey(destination);
  const duplicate = action === 'copy' && sources.every(path => inFolder(path, target));
  await transfer(sources, destination, action, duplicate ? 'keepBoth' : 'ask');
}

export async function dropFiles(event: DragEvent, destination: string) {
  if (!isFileDrag(event)) return;
  event.preventDefault();
  event.stopPropagation();
  await transferDrop(dragPaths(event), destination, dragAction(event)).catch(reportError);
}

let selection = (): string[] => [];
export function setSelectionProvider(provider: () => string[]) { selection = provider; }
export function installRightDrag() {
  const controller = new AbortController();
  const opts = { capture: true, signal: controller.signal };
  const key = 'ctp:right-drag';
  let own = '';
  const reset = () => {
    if (own && localStorage.getItem(key) === own) localStorage.removeItem(key);
    own = '';
  };
  window.addEventListener('pagehide', reset, opts);
  let suppress = 0;
  window.addEventListener('mousedown', e => {
    localStorage.removeItem(key);
    suppress = 0;
    if (e.button !== 2) return;
    const path = (e.target as HTMLElement).closest<HTMLElement>('[data-ctp-path]')?.dataset.ctpPath;
    if (!path) return;
    const paths = selection();
    own = JSON.stringify({x:e.screenX, y:e.screenY, paths:paths.includes(path) ? paths : [path], time:Date.now()});
    localStorage.setItem(key, own);
  }, opts);
  window.addEventListener('mouseup', e => {
    if (e.button !== 2) return;
    const raw = localStorage.getItem(key);
    localStorage.removeItem(key);
    if (!raw) return;
    const start = JSON.parse(raw);
    if (Date.now() - start.time > 90000 || Math.hypot(e.screenX-start.x, e.screenY-start.y) < 6) return;
    suppress = Date.now() + 800;
    e.preventDefault();
    e.stopImmediatePropagation();
    const destination = (document.elementFromPoint(e.clientX,e.clientY) as HTMLElement | null)?.closest<HTMLElement>('[data-ctp-dest]')?.dataset.ctpDest;
    if (!destination) return;
    const items = [{label:'搬移到這裡',action:'move'},{label:'複製到這裡',action:'copy'},{label:'在這裡建立捷徑',action:'link'},{label:''},{label:'取消',action:'cancel'}];
    void invoke<string>('native_menu', {paths:[],dir:destination,items,custom:true}).then(action => {
      if (action && action !== 'cancel') return transferDrop(start.paths, destination, action);
    }).catch(reportError);
  }, opts);
  window.addEventListener('contextmenu', e => {
    if (Date.now() < suppress) { e.preventDefault(); e.stopImmediatePropagation(); }
  }, opts);
  return () => controller.abort();
}
