import { reactive, ref, watch } from 'vue'
import { quickFolders, setVisibility } from '../platform'
import { pathKey } from '../utils/pathKey'
import { readJSON, uniquePaths } from '../utils/explorer'
import { useToast } from './useToast'

type Visibility = boolean | null
interface Preferences {
  startup: 'home' | 'restore' | 'folder'
  folder: string
  rememberBounds: boolean
  hidden: Visibility
  system: Visibility
  extensions: Visibility
}
const defaultPrefs: Preferences = {
  startup: 'home', folder: '', rememberBounds: false, hidden: null, system: null, extensions: null,
}
const prefsKey = 'ctp:explorer'
const favoritesKey = 'ctp:quick-access'
const readPreferences = () => ({ ...defaultPrefs, ...readJSON(prefsKey, defaultPrefs) })
export const preferences = reactive(readPreferences())
export const favorites = ref(uniquePaths(readJSON(favoritesKey, [])))
export const showExtensions = ref(true)
export const visibility = reactive({ extensions:true, hidden:false, system:false })
export const revision = ref(0)
export const pinned = (path: string) => favorites.value.some(p => pathKey(p) === pathKey(path))
const { show } = useToast()
export function pin(paths: string[], before?: string) {
  const keys = new Set(paths.map(pathKey))
  const next = favorites.value.filter(p => !keys.has(pathKey(p)))
  const index = before ? next.findIndex(p => pathKey(p) === pathKey(before)) : -1
  if (before && keys.has(pathKey(before))) return
  next.splice(index < 0 ? next.length : index, 0, ...paths)
  favorites.value = uniquePaths(next)
}
export function togglePin(path: string) {
  if (!pinned(path)) pin([path])
  else favorites.value = favorites.value.filter(p => pathKey(p) !== pathKey(path))
}
export async function importPins() {
  try {
    favorites.value = uniquePaths([...favorites.value, ...await quickFolders()])
    localStorage.setItem('ctp:imported-pins', '1')
  } catch (error) { show('無法匯入 Windows 快速存取：' + String(error), 'error') }
}
// 只有總管的 useWindows.start() 會啟用顯示更新，設定視窗只同步偏好。
let visibilityRequest = 0
export async function syncVisibility() {
  const request = ++visibilityRequest
  try {
    const result = await setVisibility(preferences.hidden, preferences.system, preferences.extensions)
    if (request !== visibilityRequest) return
    Object.assign(visibility, result)
    showExtensions.value = result.extensions
    revision.value++
  } catch (error) {
    if (request === visibilityRequest) show('無法更新顯示設定：' + String(error), 'error')
  }
}
// storage 回填時同步更新快照，避免監聽器將收到的偏好寫回其他視窗。
let savedPrefs = JSON.stringify(preferences)
watch(() => JSON.stringify(preferences), value => {
  if (value === savedPrefs) return
  localStorage.setItem(prefsKey, value)
  savedPrefs = value
})
watch(favorites, paths => {
  const value = JSON.stringify(paths)
  if (value !== localStorage.getItem(favoritesKey)) localStorage.setItem(favoritesKey, value)
})
watch(() => [preferences.hidden, preferences.system, preferences.extensions] as const,
  (next, old) => {
    if (visibilityRequest && next.some((v, i) => v !== old[i])) void syncVisibility()
  })
if (typeof window !== 'undefined') window.addEventListener('storage', ({ key }) => {
  if (key === favoritesKey) favorites.value = uniquePaths(readJSON(favoritesKey, []))
  if (key === prefsKey || key === null) {
    Object.assign(preferences, readPreferences())
    savedPrefs = JSON.stringify(preferences)
  }
})
