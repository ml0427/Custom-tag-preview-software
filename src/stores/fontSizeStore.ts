import { defineStore } from 'pinia';

const STORAGE_KEY = 'app-font-size';
export const MIN_FONT_SIZE = 12;
export const MAX_FONT_SIZE = 24;
export const DEFAULT_FONT_SIZE = 16;

export function normalizeFontSize(value: number): number {
  return Number.isFinite(value)
    ? Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, Math.round(value)))
    : DEFAULT_FONT_SIZE;
}

export function parseFontSize(raw: string | null): number {
  // Keep the previous three preferences readable without rewriting them on startup.
  if (raw === 'small') return 14;
  if (raw === 'large') return 18;
  const px = Number(raw);
  return Number.isInteger(px) && px >= MIN_FONT_SIZE && px <= MAX_FONT_SIZE ? px : DEFAULT_FONT_SIZE;
}

function readFontSize() {
  return parseFontSize(localStorage.getItem(STORAGE_KEY));
}

function applyToRoot(size: number) {
  document.documentElement.style.setProperty('--font-base-size', size + 'px');
  document.documentElement.setAttribute('data-font-size', String(size));
}

export const useFontSizeStore = defineStore('fontSize', {
  state: () => ({ current: readFontSize() }),
  actions: {
    setFontSize(value: number) {
      const size = normalizeFontSize(value);
      if (this.current === size) return;
      this.current = size;
      localStorage.setItem(STORAGE_KEY, String(size));
      applyToRoot(size);
    },
    onStorage(event: StorageEvent) {
      if (event.key !== STORAGE_KEY && event.key !== null) return;
      const size = readFontSize();
      if (size === this.current) return;
      this.current = size;
      applyToRoot(size);
    },
    init() {
      this.current = readFontSize();
      applyToRoot(this.current);
      if (typeof window !== 'undefined') window.addEventListener('storage', this.onStorage);
    },
  },
});
