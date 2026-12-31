import { shallowRef } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { AppIconName } from './components/AppIcon.vue'
import { hasTags, hasThumbs, type Mode } from './folderPolicy'

export type Kind = 'file' | 'folder' | 'multiple' | 'blank'
export type Native = { label: string; verb: string; submenu: boolean }
export type Row = { id: string; label?: string; native?: Native; children?: Row[] }
export type Option = {
  id: string
  label: string
  icon?: AppIconName
  keys?: string
  children?: Option[]
  native?: Native
  checked?: boolean
}
export const kinds: Record<Kind, string> = {
  file: '檔案',
  folder: '資料夾',
  multiple: '多選',
  blank: '空白處',
}
export const commands: Record<string, [string, AppIconName?, string?]> = {
  open: ['開啟', 'play', 'Enter'],
  read: ['使用漫畫閱讀器開啟', 'book'],
  openTab: ['在新分頁開啟', 'new'],
  openWindow: ['在新視窗開啟', 'panel-right'],
  pin: ['加入我的最愛', 'star'],
  quickTags: ['快速貼標', 'tag'],
  parse: ['從名稱解析標籤…', 'search'],
  rules: ['資料夾標籤套用規則設定…', 'settings'],
  features: ['啟用功能管理', 'adjust'],
  rebuild: ['重建標籤索引…', 'refresh'],
  copy: ['複製', 'copy', 'Ctrl+C'],
  cut: ['剪下', 'cut', 'Ctrl+X'],
  copyPath: ['複製路徑'],
  rename: ['重新命名', 'rename', 'F2'],
  trash: ['刪除', 'trash', 'Del'],
  paste: ['貼上', 'paste', 'Ctrl+V'],
  newFolder: ['新增資料夾…', 'new'],
  properties: ['內容', undefined, 'Alt+Enter'],
  native: ['顯示更多選項', 'more'],
  zip: ['7-Zip', 'archive'],
  defender: ['使用 Microsoft Defender 掃描…', 'shield'],
  lock: ['檢查檔案占用', 'search'],
  openWith: ['開啟方式'],
  shortcut: ['建立捷徑'],
  undo: ['復原', undefined, 'Ctrl+Z'],
  redo: ['重做', undefined, 'Ctrl+Y'],
}
const edit = 'cut copy copyPath rename trash - properties native'
const tools = 'quickTags parse'
const settings = 'rules features rebuild'
const windows = 'zip defender lock'
const defaults: Record<Kind, string> = {
  file: 'open read openWith - ' + tools + ' - ' + windows + ' - ' + edit,
  folder: 'open read openTab openWindow pin - ' + tools + ' ' + settings + ' - ' + windows + ' - ' + edit,
  multiple: tools + ' - ' + windows + ' - cut copy copyPath trash - native',
  blank: 'newFolder paste - ' + settings + ' - undo redo - native',
}
export const initial = (kind: Kind): Row[] => defaults[kind].split(' ').map((id) => ({ id }))
export function available(kind: Kind) {
  return [...initial(kind), ...(['file', 'folder'].includes(kind) ? [{ id: 'shortcut' }] : [])].filter(
    (row) => row.id !== '-',
  )
}
export const pref = (kind: Kind) => 'ctp:context-menu:1:' + kind
export function layout(kind: Kind): Row[] {
  try {
    const rows = JSON.parse(localStorage.getItem(pref(kind)) || 'null')
    if (Array.isArray(rows)) return rows
  } catch {}
  return initial(kind)
}
export async function shellOptions(paths: string[], dir: string | null): Promise<Native[]> {
  return JSON.parse(await invoke<string>('native_menu', { paths, dir, items: [], custom: false, list: true }))
}
const match: Record<string, RegExp> = {
  zip: /^7-zip$/i,
  defender: /defender/i,
  lock: /what is locking|file locksmith|檔案鎖匠|鎖定此|佔用此/i,
  openWith: /^開啟方式|^開啟檔案\(H\)|^open with/i,
}
export function options(
  rows: Row[],
  shell: Native[],
  mode: Mode | undefined,
  tags: boolean,
  read: boolean,
  pinned: boolean,
): Option[] {
  const result: Option[] = []
  for (const row of rows) {
    const id = row.id
    if (id === '-') {
      if (result.length && result.at(-1)?.id !== '-') result.push({ id, label: '' })
      continue
    }
    if ((!tags && ['quickTags', 'parse'].includes(id)) || (id === 'read' && !read)) continue
    const [label, icon, keys] = commands[id] ?? []
    const item: Option = { id, label: row.label || label, icon, keys }
    if (id === 'pin' && pinned) item.label = '從我的最愛移除'
    if (id === 'features') {
      if (!mode) continue
      item.children = [
        { id: 'toggleTags', label: '標籤', checked: hasTags(mode) },
        { id: 'toggleThumbs', label: '縮圖', checked: hasThumbs(mode) },
        { id: '-', label: '' },
        { id: 'batchFeatures', label: '套用至所有子資料夾…' },
      ]
    } else if (row.children) {
      item.children = options(row.children, shell, mode, tags, read, pinned)
      if (!item.children.length) continue
    } else if (row.native || match[id]) {
      const n = shell.find((n) =>
        row.native
          ? n.verb === row.native.verb && n.label === row.native.label && n.submenu === row.native.submenu
          : match[id].test(n.label),
      )
      if (!n) continue
      item.native = n
      item.label = label || n.label
    }
    // A Windows command can also be present as a built-in shortcut.
    if (item.native && result.some((other) => other.native === item.native)) continue
    if (item.label) result.push(item)
  }
  if (result.at(-1)?.id === '-') result.pop()
  return result
}
type Popup = { x: number; y: number; items: Option[]; finish: (item?: Option) => void }
export const popup = shallowRef<Popup>()
let last = { x: 0, y: 0 }
if (typeof window !== 'undefined')
  window.addEventListener(
    'contextmenu',
    (e) => {
      last = { x: e.clientX, y: e.clientY }
    },
    true,
  )
export function choose(items: Option[], event?: MouseEvent) {
  popup.value?.finish()
  return new Promise<Option | undefined>((resolve) => {
    const state: Popup = {
      x: event?.clientX ?? last.x,
      y: event?.clientY ?? last.y,
      items,
      finish(item) {
        if (popup.value === state) popup.value = undefined
        resolve(item)
      },
    }
    popup.value = state
  })
}
