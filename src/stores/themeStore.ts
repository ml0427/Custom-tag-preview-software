import { defineStore } from 'pinia';
import { normalizeTheme, THEME_IDS, type ThemeId } from '../utils/theme';

export type { ThemeId } from '../utils/theme';

const STORAGE_KEY = 'app-theme';
const TRANSITION_DISABLE_MS = 50;

function applyToRoot(id: ThemeId) {
  const root = document.documentElement;
  root.classList.add('disable-transitions');
  root.setAttribute('data-theme', id);
  void root.offsetHeight;
  setTimeout(() => root.classList.remove('disable-transitions'), TRANSITION_DISABLE_MS);
}

export const useThemeStore = defineStore('theme', {
  state: () => {
    const saved = localStorage.getItem(STORAGE_KEY);
    return {
      current: normalizeTheme(saved),
    };
  },
  actions: {
    setTheme(id: ThemeId) {
      this.current = id;
      applyToRoot(id);
      localStorage.setItem(STORAGE_KEY, id);
    },
    onStorage(event: StorageEvent) {
      if (event.key !== STORAGE_KEY && event.key !== null) return;
      const id = normalizeTheme(localStorage.getItem(STORAGE_KEY));
      if (id === this.current) return;
      this.current = id;
      applyToRoot(id);
    },
    toggleTheme() {
      const nextIndex = (THEME_IDS.indexOf(this.current) + 1) % THEME_IDS.length;
      this.setTheme(THEME_IDS[nextIndex]!);
    },
    init() {
      // 載入期間其他視窗可能已更改主題，避免將 index.html 的舊值寫回。
      const saved = localStorage.getItem(STORAGE_KEY);
      this.current = normalizeTheme(saved);
      document.documentElement.setAttribute('data-theme', this.current);
      if (saved !== this.current) localStorage.setItem(STORAGE_KEY, this.current);
      if (typeof window !== 'undefined') window.addEventListener('storage', this.onStorage);
    },
  },
});

export const ALL_THEMES = THEME_IDS;
