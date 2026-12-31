import { computed, watch } from 'vue';
import { saveView, type Location } from '../utils/explorer';

const VALID_SORT_BY = ['name', 'size', 'date'] as const;
const VALID_SORT_DIR = ['asc', 'desc'] as const;
export const DENSITIES = { cover: '沉浸瀏覽', standard: '標準瀏覽', organize: '資料整理' } as const;
export type Density = keyof typeof DENSITIES;

export function readCoverSize(value: string | null) {
  const n = Number(value);
  return Number.isInteger(n) && n >= 100 && n <= 300 ? n : 150;
}

const VALID_VIEW_MODE = ['list', 'grid'] as const;

type SortBy = typeof VALID_SORT_BY[number];
type SortDir = typeof VALID_SORT_DIR[number];
type ViewMode = typeof VALID_VIEW_MODE[number];

export interface GalleryScrollContextInput {
  viewMode: ViewMode;
  layout?: string;
  sourcePath: string | null;
  tagFilterKey: string | null;
  tagPage?: number;
  sortBy: SortBy;
  sortDir: SortDir;
  frequentMode: boolean;
  search: string;
}



/** Position a virtual row before it has a DOM element. Keep an already visible row still. */
export function revealRowTop(row: number, pitch: number, height: number, current: number): number {
  const top = row * pitch;
  if (top >= current && top + pitch <= current + height) return current;
  return Math.max(0, Math.round(top - Math.max(0, height - pitch) / 2));
}

export const buildGalleryScrollContextKey = ({
  viewMode,
  layout,
  sourcePath,
  tagFilterKey,
  tagPage,
  sortBy,
  sortDir,
  frequentMode,
  search,
}: GalleryScrollContextInput): string => JSON.stringify({
  viewMode,
  layout,
  scope: tagFilterKey != null
    ? { type: 'tag', filter: tagFilterKey, page: tagPage ?? 0 }
    : { type: 'source', path: sourcePath ?? '' },
  sortBy,
  sortDir,
  frequentMode,
  search: search.trim(),
});

export function useGalleryViewState(location: () => Location) {
  const view = computed(() => location().view)
  const field = <K extends keyof Location['view']>(key: K) =>
    computed({ get: () => view.value[key], set: value => { view.value[key] = value } })
  watch(view, (next, old) => {
    if (next === old) saveView(location().path, next)
  }, { deep: true })
  return {
    sortBy: field('sortBy'), sortDir: field('sortDir'), viewMode: field('viewMode'),
    density: field('density'), coverSize: field('coverSize'),
    frequentMode: computed({ get: () => location().frequent, set: value => { location().frequent = value } }),
    gallerySearch: computed({ get: () => location().search, set: value => { location().search = value } }),
    getScrollTop: (key: string) => location().scroll[key] ?? 0,
    setScrollTop: (key: string, value: number) => { location().scroll[key] = Number.isFinite(value) ? Math.max(0, Math.floor(value)) : 0 },
  }
}
