import { beforeEach, describe, expect, it, vi } from 'vitest';
import { locationFor } from '../utils/explorer';
import { computed, nextTick, reactive } from 'vue';
import { buildGalleryScrollContextKey, revealRowTop, useGalleryViewState } from './useGalleryViewState';

function stateFor(path: string) {
  const location = reactive(locationFor(path));
  return useGalleryViewState(() => location);
}

describe('revealing an off-screen pick', () => {
  it('centers distant virtual rows without moving a fully visible one', () => {
    expect(revealRowTop(2160, 56, 638, 0)).toBe(120669);
    expect(revealRowTop(2, 300, 640, 560)).toBe(560);
    expect(revealRowTop(2, 300, 640, 610)).toBe(430);
    expect(revealRowTop(0, 56, 600, 12000)).toBe(0);
  });

  it('aligns oversized covers at the top', () => {
    expect(revealRowTop(45, 550, 360, 0)).toBe(24750);
  });
});

describe('useGalleryViewState scroll memory', () => {
  beforeEach(() => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => store.set(key, value),
    });
  });

  it('keeps scroll positions scoped by gallery and context', () => {
    const workspaceState = stateFor('workspace-scroll-test');
    const tagState = stateFor('tags-scroll-test');

    workspaceState.setScrollTop('source:A|grid', 640);
    tagState.setScrollTop('source:A|grid', 128);

    expect(workspaceState.getScrollTop('source:A|grid')).toBe(640);
    expect(tagState.getScrollTop('source:A|grid')).toBe(128);
    expect(workspaceState.getScrollTop('source:B|grid')).toBe(0);
  });

  it('defaults to details even when the legacy global view was grid', () => {
    expect(stateFor('new-gallery').viewMode.value).toBe('list');
    localStorage.setItem('gallery:workspace:view-mode', 'grid');
    expect(stateFor('another-gallery').viewMode.value).toBe('list');
  });

  it('saves cover size and density per gallery and handles corrupt values', async () => {
    localStorage.setItem('gallery:workspace:cover-size', '9999');
    localStorage.setItem('gallery:workspace:density', 'unsupported');
    const view = stateFor('view');
    expect(view.coverSize.value).toBe(150);
    expect(view.density.value).toBe('standard');
    view.coverSize.value = 230;
    view.density.value = 'organize';
    await nextTick();
    expect(stateFor('view').coverSize.value).toBe(230);
    expect(stateFor('view').density.value).toBe('organize');
    expect(stateFor('other').density.value).toBe('standard');
  });

  it('normalizes invalid scroll positions to the top', () => {
    const state = stateFor('workspace-invalid-scroll-test');

    state.setScrollTop('source:A|list', Number.NaN);
    expect(state.getScrollTop('source:A|list')).toBe(0);

    state.setScrollTop('source:A|list', -24);
    expect(state.getScrollTop('source:A|list')).toBe(0);
  });

  it('updates computed readers when the saved scroll position changes', () => {
    const state = stateFor('workspace-reactive-scroll-test');
    const rememberedScrollTop = computed(() => state.getScrollTop('source:A|grid'));

    expect(rememberedScrollTop.value).toBe(0);

    state.setScrollTop('source:A|grid', 133912.9);
    expect(rememberedScrollTop.value).toBe(133912);

    state.setScrollTop('source:A|grid', 0);
    expect(rememberedScrollTop.value).toBe(0);
  });

  it('builds distinct context keys for view-affecting state', () => {
    const base = buildGalleryScrollContextKey({
      viewMode: 'grid',
      sourcePath: 'C:/Library',
      tagFilterKey: null,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: false,
      search: '',
    });

    expect(buildGalleryScrollContextKey({
      viewMode: 'list',
      sourcePath: 'C:/Library',
      tagFilterKey: null,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: false,
      search: '',
    })).not.toBe(base);

    expect(buildGalleryScrollContextKey({
      viewMode: 'grid',
      sourcePath: 'C:/Library',
      tagFilterKey: null,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: true,
      search: '',
    })).not.toBe(base);

    expect(buildGalleryScrollContextKey({
      viewMode: 'grid',
      sourcePath: 'C:/Library',
      tagFilterKey: '[[7],[],[]]',
      tagPage: 0,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: false,
      search: '',
    })).not.toBe(base);

    expect(buildGalleryScrollContextKey({
      viewMode: 'grid',
      sourcePath: 'C:/Library',
      tagFilterKey: '[[7],[],[]]',
      tagPage: 1,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: false,
      search: '',
    })).not.toBe(buildGalleryScrollContextKey({
      viewMode: 'grid',
      sourcePath: 'C:/Library',
      tagFilterKey: '[[7],[],[]]',
      tagPage: 0,
      sortBy: 'name',
      sortDir: 'asc',
      frequentMode: false,
      search: '',
    }));
  });
});
