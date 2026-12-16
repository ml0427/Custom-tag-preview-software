import { reactive, ref, watch } from 'vue';

const VALID_SORT_BY = ['name', 'size', 'date'] as const;
const VALID_SORT_DIR = ['asc', 'desc'] as const;
export const DENSITIES = { cover: '沉浸瀏覽', standard: '標準瀏覽', organize: '資料整理' } as const;
export type Density = keyof typeof DENSITIES;
const VALID_DENSITIES = Object.keys(DENSITIES) as Density[];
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
  sourcePath: string | null;
  tagFilterKey: string | null;
  tagPage?: number;
  sortBy: SortBy;
  sortDir: SortDir;
  frequentMode: boolean;
  search: string;
}

const galleryScrollPositions = reactive(new Map<string, number>());

/** Position a virtual row before it has a DOM element. Keep an already visible row still. */
export function revealRowTop(row: number, pitch: number, height: number, current: number): number {
  const top = row * pitch;
  if (top >= current && top + pitch <= current + height) return current;
  return Math.max(0, Math.round(top - Math.max(0, height - pitch) / 2));
}

export const buildGalleryScrollContextKey = ({
  viewMode,
  sourcePath,
  tagFilterKey,
  tagPage,
  sortBy,
  sortDir,
  frequentMode,
  search,
}: GalleryScrollContextInput): string => JSON.stringify({
  viewMode,
  scope: tagFilterKey != null
    ? { type: 'tag', filter: tagFilterKey, page: tagPage ?? 0 }
    : { type: 'source', path: sourcePath ?? '' },
  sortBy,
  sortDir,
  frequentMode,
  search: search.trim(),
});

const readStoredValue = <T extends readonly string[]>(
  key: string,
  validValues: T,
  fallback: T[number]
): T[number] => {
  const storedValue = localStorage.getItem(key);
  return validValues.includes(storedValue ?? '') ? storedValue as T[number] : fallback;
};

const readStoredBoolean = (key: string, fallback: boolean): boolean => {
  const storedValue = localStorage.getItem(key);
  if (storedValue === 'true') return true;
  if (storedValue === 'false') return false;
  return fallback;
};

export function useGalleryViewState(viewStateKey: string) {
  const storagePrefix = `gallery:${viewStateKey}`;
  const scrollStorageKey = (contextKey: string) => `${storagePrefix}:scroll:${contextKey}`;
  const normalizeScrollTop = (value: number): number => (
    Number.isFinite(value) && value > 0 ? Math.floor(value) : 0
  );

  const sortBy = ref<SortBy>(
    readStoredValue(`${storagePrefix}:sort-by`, VALID_SORT_BY, 'name')
  );
  const sortDir = ref<SortDir>(
    readStoredValue(`${storagePrefix}:sort-dir`, VALID_SORT_DIR, 'asc')
  );
  const viewMode = ref<ViewMode>(
    readStoredValue(`${storagePrefix}:view-mode`, VALID_VIEW_MODE, 'grid')
  );
  const density = ref<Density>(readStoredValue(storagePrefix + ':density', VALID_DENSITIES, 'standard'));
  const coverSize = ref(readCoverSize(localStorage.getItem(storagePrefix + ':cover-size')));
  watch(density, mode => localStorage.setItem(storagePrefix + ':density', mode));
  watch(coverSize, size => localStorage.setItem(storagePrefix + ':cover-size', String(size)));
  const frequentMode = ref(
    readStoredBoolean(`${storagePrefix}:frequent-mode`, false)
  );
  const gallerySearch = ref(localStorage.getItem(`${storagePrefix}:search`) ?? '');

  watch([sortBy, sortDir, viewMode, frequentMode, gallerySearch], ([by, dir, mode, frequent, search]) => {
    localStorage.setItem(`${storagePrefix}:sort-by`, by);
    localStorage.setItem(`${storagePrefix}:sort-dir`, dir);
    localStorage.setItem(`${storagePrefix}:view-mode`, mode);
    localStorage.setItem(`${storagePrefix}:frequent-mode`, String(frequent));
    localStorage.setItem(`${storagePrefix}:search`, search);
  });

  const getScrollTop = (contextKey: string): number => (
    galleryScrollPositions.get(scrollStorageKey(contextKey)) ?? 0
  );

  const setScrollTop = (contextKey: string, nextScrollTop: number) => {
    const top = normalizeScrollTop(nextScrollTop);
    const key = scrollStorageKey(contextKey);
    if (top === 0) {
      galleryScrollPositions.delete(key);
      return;
    }
    galleryScrollPositions.set(key, top);
  };

  return {
    sortBy,
    sortDir,
    viewMode,
    density,
    coverSize,
    frequentMode,
    gallerySearch,
    getScrollTop,
    setScrollTop,
  };
}
