import { emptyFilter, type GalleryFilter } from './galleryFilters'
import { pathKey } from './pathKey'
import type { Density } from '../composables/useGalleryViewState'

export type Panel = 'workspace' | 'tags'
export type Layout = 'extraLarge' | 'large' | 'medium' | 'small' | 'list' | 'details' | 'tiles' | 'content'
export interface View {
  layout?: Layout
  pane?: 'preview' | null
  sortBy: 'name' | 'date' | 'size'
  sortDir: 'asc' | 'desc'
  viewMode: 'list' | 'grid'
  density: Density
  coverSize: number
  columns: string[]
  widths: Record<string, number>
}
const iconSizes = { extraLarge: 200, large: 120, medium: 72 } as const
export function iconLayout(size: number): Layout {
  return size >= 175 ? 'extraLarge' : size >= 100 ? 'large' : 'medium'
}
export function currentLayout(view: View): Layout {
  return view.viewMode === 'list' ? 'details' : view.layout ?? iconLayout(view.coverSize)
}
export function changeLayout(view: View, layout: Layout) {
  view.layout = layout
  view.viewMode = layout === 'details' ? 'list' : 'grid'
  if (layout === 'extraLarge' || layout === 'large' || layout === 'medium') view.coverSize = iconSizes[layout]
}
export function resizeIcons(view: View, size: number) {
  view.viewMode = 'grid'
  view.coverSize = size
  view.layout = iconLayout(size)
}
export interface Location extends GalleryFilter {
  path: string | null
  selected: string[]
  page: number
  scroll: Record<string, number>
  recursive: boolean
  view: View
}
export interface History {
  back: Location[]
  current: Location
  forward: Location[]
}
export interface ExplorerTab {
  id: string
  mode: Panel
  visited: boolean
  workspace: History
  tags: History
}
export const label = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path
export function parentOf(path: string | null) {
  if (!path) return null
  const p = path.replace(/\//g, '\\').replace(/\\+$/, '')
  if (/^\\\\[^\\]+\\[^\\]+$/.test(p)) return null
  const i = p.lastIndexOf('\\')
  return i === 2 && p[1] === ':' ? p.slice(0, 3) : i > 0 ? p.slice(0, i) : null
}
export function crumbs(path: string | null) {
  const result: string[] = []
  for (let p = path; p; p = parentOf(p)) result.unshift(p)
  return result
}
export function uniquePaths(paths: string[]) {
  const seen = new Set<string>()
  return paths.filter(path => {
    if (!path || /(^|[\\/])\.ctp([\\/]|$)/i.test(path) || seen.has(pathKey(path))) return false
    seen.add(pathKey(path))
    return true
  })
}
export function readJSON<T>(key: string, fallback: T): T {
  try { return JSON.parse(localStorage.getItem(key) ?? 'null') ?? fallback } catch { return fallback }
}
const viewKey = (path: string | null, descendants = false) =>
  'ctp:view:' + (descendants ? 'children:' : 'one:') + (path ? pathKey(path) : 'tags')

// Older snapshots used "details" for both a table layout and a side pane.
// Preserve explicit layouts, including the compact list (distinct from details).
function normalizeViewPane(view: View): View {
  if (view.viewMode !== 'list' && view.viewMode !== 'grid') {
    view.viewMode = view.layout && view.layout !== 'details' ? 'grid' : 'list'
  }
  const storedPane: unknown = view.pane
  if (storedPane === 'details') view.pane = 'preview'
  return view
}
export function normalizeTabPanes(tab: ExplorerTab): void {
  for (const history of [tab.workspace, tab.tags]) {
    for (const location of [...history.back, history.current, ...history.forward]) {
      if (location?.view) normalizeViewPane(location.view)
    }
  }
}

export function readView(path: string | null): View {
  const scope = 'gallery:' + (path ? 'workspace' : 'tags')
  const legacy = (key: string) => localStorage.getItem(scope + ':' + key)
  const stored = readJSON<View | null>(viewKey(path), null)
  if (stored) return normalizeViewPane(stored)
  for (let p = parentOf(path); p; p = parentOf(p)) {
    const inherited = readJSON<View | null>(viewKey(p, true), null)
    if (inherited) return normalizeViewPane(inherited)
  }
  const cover = Number(legacy('cover-size'))
  const sortBy = legacy('sort-by')
  const density = legacy('density')
  return {
    sortBy: sortBy === 'size' || sortBy === 'date' ? sortBy : 'name',
    sortDir: legacy('sort-dir') === 'desc' ? 'desc' : 'asc',
    // Never apply the old global grid preference to an unconfigured location.
    viewMode: 'list',
    layout: 'details',
    density: density === 'cover' || density === 'organize' ? density : 'standard',
    coverSize: Number.isInteger(cover) && cover >= 100 && cover <= 300 ? cover : 150,
    columns: readJSON('gallery-col-visibility', ['thumb', 'date', 'type', 'size', 'tags']),
    widths: {},
  }
}
export function saveView(path: string | null, view: View, children = false) {
  localStorage.setItem(viewKey(path, children), JSON.stringify(view))
}

export function locationFor(path: string | null = null, filter?: GalleryFilter): Location {
  return {
    path, search: filter?.search ?? '', frequent: filter?.frequent ?? false,
    tags: filter?.tags ?? emptyFilter(), selected: [], page: 0, scroll: {},
    recursive: true, view: readView(path),
  }
}
export function makeTab(path: string | null = null, filter?: GalleryFilter): ExplorerTab {
  return {
    id: crypto.randomUUID(), mode: filter ? 'tags' : 'workspace', visited: !!filter,
    workspace: { back: [], forward: [], current: locationFor(path) },
    tags: { back: [], forward: [], current: locationFor(null, filter) },
  }
}
export function navigate(history: History, location: Location) {
  history.back.push(history.current)
  history.forward = []
  history.current = location
}
export function travel(history: History, direction: 'back' | 'forward') {
  const next = history[direction].pop()
  if (!next) return
  history[direction === 'back' ? 'forward' : 'back'].push(history.current)
  history.current = next
}
export function displayName(name: string, folder: boolean, show: boolean) {
  const point = name.lastIndexOf('.')
  return show || folder || point <= 0 ? name : name.slice(0, point)
}
