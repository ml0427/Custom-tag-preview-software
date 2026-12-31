import { reactive, shallowRef } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Tag } from '../api';
import { tagMenuData, applyTags } from '../tagGroups';
import { folderMode, listFolderModes, modeNames, setFolderMode, type EffectiveMode, type Mode } from '../folderPolicy';
import { parentOf } from '../utils/explorer';
import { pathKey } from '../utils/pathKey';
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
  if (result.cancelled || result.pending.length || result.failed.length || result.skipped.length) {
    job.report = result;
    job.background = false;
  } else show('已完成 ' + result.completed.length + ' 個項目', 'success');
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

const modes: Mode[] = ['browse', 'tags', 'full'];

function managementEntry(policy: EffectiveMode): MenuItem {
  const children: MenuItem[] = modes.map(mode => ({
    label: (policy.mode === mode ? '✓ ' : '') + modeNames[mode],
    action: 'mode:' + mode,
  }));
  if (policy.explicit) children.push({ label: '' }, { label: '改回繼承／預設', action: 'mode:inherit' });
  return { label: '資料夾管理 · ' + modeNames[policy.mode], children };
}

// Global tag searches can select many folders at once. Read the settings once
// rather than issuing an IPC request per item. The backend enforces writes.
async function batchCanEdit(paths: string[]) {
  const settings = new Map((await listFolderModes()).map(entry => [pathKey(entry.path), entry.mode]));
  return paths.every(path => {
    for (let current: string | null = path; current; current = parentOf(current)) {
      const mode = settings.get(pathKey(current));
      if (mode) return mode !== 'browse';
    }
    return false;
  });
}

async function changeMode(folder: string, policy: EffectiveMode, action: string) {
  const chosen = modes.find(mode => action === 'mode:' + mode);
  const remove = action === 'mode:inherit' && policy.explicit;
  if (!chosen && !remove) return;
  await setFolderMode(folder, chosen ?? null);
  show(chosen ? '已將「' + folder + '」設為' + modeNames[chosen] : '已移除「' + folder + '」的設定，改回繼承或預設模式。', 'success');
}

export async function contextMenu(paths: string[], dir: string | null, isDir = false): Promise<string> {
  const children: MenuItem[] = [];
  const singleFolder = paths.length === 1 && isDir;
  const folder = singleFolder ? paths[0] : !paths.length ? dir : null;
  let policy: EffectiveMode | undefined;
  let canEdit = false;
  let policyError = false;
  try {
    if (paths.length > 1) canEdit = await batchCanEdit(paths);
    else {
      const location = folder ?? parentOf(paths[0]);
      if (location) {
        policy = await folderMode(location);
        canEdit = policy.mode === 'tags' || policy.mode === 'full';
      }
    }
  } catch (error) {
    policyError = true;
    reportError('無法確認資料夾管理模式：' + String(error));
  }

  if (singleFolder) children.push(
    {label:'在新分頁開啟',action:'openTab'}, {label:'在新視窗開啟',action:'openWindow'},
    {label:'切換快速存取釘選',action:'pin'}, {label:''},
  );
  if (folder && policy) children.push(managementEntry(policy));
  if (paths.length === 1 && !isDir && /\.(cbz|zip)$/i.test(paths[0])) children.push({label:'漫畫閱讀器',action:'read'});
  if (paths.length && canEdit) {
    try {
      const data = await tagMenuData();
      children.push({label:'貼上標籤', children:tagEntries(data)});
    } catch (error) { reportError('無法讀取標籤清單：' + String(error)); }
    children.push({label:'編輯標籤與備註…',action:'editTags'}, {label:'清除所有標籤…',action:'clearTags'});
  } else if (paths.length && !folder) {
    children.push({
      label: policyError ? '無法確認資料夾管理模式' : paths.length > 1 ? '選取範圍包含純瀏覽位置' : '純瀏覽 · 如何啟用貼標？',
      action: 'modeHelp',
    });
  }
  if (paths.length === 1 && policy?.mode === 'full') children.push({label:'套用標籤規則…',action:'applyRules'});
  if (folder) {
    if (policy?.mode === 'full') children.push({label:'資料夾規則…',action:'rules'});
    children.push({label:'重建標籤索引…',action:'rebuild'});
  }
  if (!paths.length && dir) children.push({label:'新增資料夾…',action:'newFolder'}, {label:'貼上',action:'paste'});

  let action: string;
  try {
    action = await invoke<string>('native_menu', { paths, dir, items: [{label:'檔案支配者',children}], custom:false });
  } catch (e) {
    reportError(e);
    // The legacy menu exposes all write actions and cannot represent read-only locations.
    return policy?.mode === 'full' ? 'fallback' : '';
  }
  if (!action) return '';
  try {
    if (action.startsWith('mode:')) {
      if (folder && policy) await changeMode(folder,policy,action);
      return '';
    }
    if (action === 'modeHelp') {
      show('請開啟要貼標的資料夾，在左側「目錄」的「資料夾管理」選擇「僅儲存標籤」或「完整管理」。也可以在資料夾上按右鍵設定。', 'info', 6000);
      return '';
    }
    if (!canEdit && (action.startsWith('tag:') || ['newTag','findTags','editTags','clearTags'].includes(action))) return '';
    if (policy?.mode !== 'full' && ['rules','applyRules'].includes(action)) return '';
    if (action.startsWith('tag:')) await applyTags(paths, [Number(action.slice(4))]);
    else if (action === 'newTag') request.value = {kind:'tag',paths};
    else if (action === 'findTags') request.value = {kind:'search',paths,tags:(await tagMenuData()).tags};
    else if (action === 'clearTags') {
      if (await confirm('清除這 ' + paths.length + ' 個項目的所有標籤？')) await applyTags(paths, [], 'clear');
    } else if (['cut','copy','paste','pasteLink','copyPath','trash','undo','redo','newFolder','shortcut'].includes(action)) {
      await fileAction(action, paths, isDir && paths.length === 1 && action.startsWith('paste') ? paths[0] : dir);
    } else return action;
    return '';
  } catch (e) { reportError(e); return ''; }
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
