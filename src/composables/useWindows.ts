import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { availableMonitors, getCurrentWindow, PhysicalPosition, PhysicalSize } from '@tauri-apps/api/window'
import { getStartup, newWindow, watchFolders } from '../platform'
import { makeTab, normalizeTabPanes, readJSON, uniquePaths, type ExplorerTab, type Panel } from '../utils/explorer'
import { importPins, preferences, syncVisibility } from './useExplorer'
import { job } from './useFileOperations'
import { useToast } from './useToast'

type Bounds = { x: number; y: number; width: number; height: number }
type Snapshot = { tabs: ExplorerTab[]; current: number; bounds?: Bounds }
const sessionPrefix = 'ctp:window:'
function sessionKeys() {
  return Object.keys(localStorage).filter(k => k.startsWith(sessionPrefix))
}
function restoreSession(data: unknown): Snapshot | undefined {
  const session = data as Snapshot
  if (!Array.isArray(session?.tabs) || !session.tabs[session.current]) return
  for (const tab of session.tabs) {
    if (!tab || !['workspace', 'tags'].includes(tab.mode)) return
    for (const key of ['workspace', 'tags'] as Panel[]) {
      const history = tab[key]
      if (!history?.current?.view || !Array.isArray(history.current.selected) ||
        !Array.isArray(history.back) || !Array.isArray(history.forward)) return
    }
    normalizeTabPanes(tab)
  }
  return session
}
export function useWindows() {
  const { show } = useToast()
  const tabs = ref<ExplorerTab[]>([])
  const current = ref(0)
  const active = computed(() => tabs.value[current.value])
  const win = getCurrentWindow()
  const bounds = ref<Bounds>()
  const unlisten: (() => void)[] = []
  const key = sessionPrefix + win.label
  let timer = 0
  const save = () => {
    window.clearTimeout(timer)
    try {
      if (preferences.startup !== 'restore') {
        localStorage.removeItem(key)
        if (preferences.rememberBounds && bounds.value)
          localStorage.setItem('ctp:bounds', JSON.stringify(bounds.value))
        return
      }
      if (tabs.value.length) localStorage.setItem(key, JSON.stringify({
        tabs: tabs.value, current: current.value,
        bounds: preferences.rememberBounds ? bounds.value : undefined,
      }))
    } catch (error) { show('無法儲存工作階段：' + String(error), 'error') }
  }
  const queueSave = () => {
    window.clearTimeout(timer)
    timer = window.setTimeout(save, 350)
  }
  const add = (tab = makeTab()) => {
    tabs.value.push(tab)
    current.value = tabs.value.length - 1
  }
  const close = (index: number) => {
    if (tabs.value.length <= 1) {
      save()
      return win.close()
    }
    tabs.value.splice(index, 1)
    if (index < current.value || current.value >= tabs.value.length) current.value--
  }
  const spawn = async (tab: ExplorerTab, detach = false) => {
    try {
      await newWindow({ tabs: [tab], current: 0 })
      const index = tabs.value.findIndex(t => t.id === tab.id)
      if (detach && index !== -1) {
        if (tabs.value.length === 1) {
          tabs.value = []
          localStorage.removeItem(key)
        }
        await close(index)
      }
    } catch (error) { show('無法開啟視窗：' + String(error), 'error') }
  }
  const move = (id: string, to: number) => {
    const from = tabs.value.findIndex(t => t.id === id)
    if (from < 0) return
    const [tab] = tabs.value.splice(from, 1)
    tabs.value.splice(to, 0, tab)
    current.value = to
  }
  const setupBounds = async (box?: Bounds) => {
    if (box && preferences.rememberBounds) {
      const displays = await availableMonitors()
      const monitor = displays.find(({ position: p, size: s }) =>
        box.x + 80 < p.x + s.width && box.x + box.width > p.x + 80 &&
        box.y >= p.y && box.y < p.y + s.height - 60)
      if (monitor) {
        await win.setSize(new PhysicalSize(Math.min(box.width, monitor.size.width), Math.min(box.height, monitor.size.height)))
        await win.setPosition(new PhysicalPosition(box.x, box.y))
      }
    }
    const [pos, size] = await Promise.all([win.outerPosition(), win.innerSize()])
    bounds.value = { x: pos.x, y: pos.y, width: size.width, height: size.height }
    unlisten.push(await win.onMoved(({ payload: p }) => {
      if (bounds.value && p.x > -32000) Object.assign(bounds.value, { x: p.x, y: p.y })
    }))
    unlisten.push(await win.onResized(async ({ payload: s }) => {
      if (bounds.value && s.width && s.height && !await win.isMaximized())
        Object.assign(bounds.value, { width: s.width, height: s.height })
    }))
  }
  async function start() {
    await syncVisibility()
    const info = await getStartup()
    let session = restoreSession(info.payload)
    if (info.main) {
      if (!localStorage.getItem('ctp:imported-pins')) void importPins()
      const keys = sessionKeys().sort((a,b) => Number(b === key) - Number(a === key))
      const previous = keys.flatMap(k => restoreSession(readJSON(k, null)) ?? [])
      keys.forEach(k => localStorage.removeItem(k))
      if (preferences.startup === 'restore') {
        session = previous.shift()
        for (const other of previous) {
          try { await newWindow(other) }
          catch (error) {
            if (session) session.tabs.push(...other.tabs)
            show('無法還原獨立視窗，改在本視窗開啟：' + String(error), 'error')
          }
        }
      }
    }
    if (session) {
      tabs.value = session.tabs
      current.value = session.current
    } else add(makeTab(info.main && preferences.startup === 'folder' ? preferences.folder || null : null))
    void setupBounds(session?.bounds ?? (info.main ? readJSON('ctp:bounds', undefined) : undefined))
      .catch(error => show('無法讀取視窗位置：' + String(error), 'error'))
    watch([tabs, current, bounds, preferences], queueSave, { deep: true, immediate: true })
    watch(() => uniquePaths(tabs.value.map(t => t.workspace.current.path ?? '')), paths => {
      void watchFolders(paths).catch(error => show('目錄監聽失敗：' + String(error), 'error'))
    }, { immediate: true })
    window.addEventListener('pagehide', save)
    window.addEventListener('blur', save)
    // Native close must still work if the webview cannot respond.
    unlisten.push(await win.listen('file-operation-close-blocked', () => {
      if (job.id) job.background = false
      else show('檔案操作進行中，請稍後再關閉視窗')
    }))
    return info.main
  }
  onBeforeUnmount(() => {
    save()
    window.removeEventListener('pagehide', save)
    window.removeEventListener('blur', save)
    unlisten.forEach(fn => fn())
  })
  return { tabs, active, current, start, add, close, spawn, move }
}
