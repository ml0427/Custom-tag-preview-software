import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import ThumbnailCard from './ThumbnailCard.vue';
import type { View } from '../utils/explorer';
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

describe('ThumbnailGridView metadata loading', () => {
  const source = readFileSync(new URL('./ThumbnailGridView.vue', import.meta.url), 'utf8');
  const cardSource = readFileSync(new URL('./ThumbnailCard.vue', import.meta.url), 'utf8');
  const tableSource = readFileSync(new URL('./FileExplorerTable.vue', import.meta.url), 'utf8');

  it('loads archive page counts lazily for visible thumbnail cards', () => {
    expect(source).toContain('archivePageCounts');
    expect(source).toContain('loadArchivePageCount');
    expect(source).toContain('enqueueArchivePageCount(item)');
  });

  it('marks empty or failed archive page-count checks as resolved', () => {
    expect(source).toContain('reactive(new Map<string, number | null>())');
    expect(source).toContain('archivePageCounts.set(path, count)');
    expect(source).toContain('canLoadArchivePageCount(item)');
  });

  it('passes page count and open count metadata to each thumbnail card', () => {
    expect(source).toContain(':pageCount="archivePageCounts.get(item.path) ?? null"');
    expect(source).toContain(':showOpenCount="showOpenCount"');
    expect(source).toContain(':openCount="getDbItem(item, itemByPath)?.openCount ?? 0"');
  });

  const render = (layout: View['layout']) => renderToString(createSSRApp(ThumbnailCard, {
    layout, item: { name: 'Sample.zip', path: 'D:\\Books\\Sample.zip', isDir: false,
      fileSize: 2048, extension: 'zip', modifiedTime: '2026-12-30 11:07' },
    density: 'standard', isSelected: true, icon: 'file', typeColor: null,
    coverUrl: 'https://comic-cache.localhost/cover', showCover: true, typeLabel: 'ZIP',
  }));

  it.each(['extraLarge','large','medium','small','list','tiles','content'] as const)(
    'renders an accessible %s item with its existing cover and name', async layout => {
      const html = await render(layout);
      expect(html).toContain('aria-selected="true"');
      expect(html).toContain('comic-cache.localhost/cover');
      expect(html).toContain('class="thumb-name"');
      expect(html).toContain('data-layout="' + layout + '"');
      if (layout === 'content') {
        expect(html).toContain('class="file-path"');
        expect(html).toContain('2026-12-30 11:07');
      }
      if (layout === 'tiles' || layout === 'content') expect(html).toContain('class="thumb-meta"');
      else expect(html).not.toContain('class="thumb-meta"');
    });

  it('keeps the gallery cover independent from card chrome and uses token based selection', () => {
    expect(cardSource).toContain('aspect-ratio: 1');
    expect(cardSource).toContain('background: transparent');
    expect(cardSource).toContain('outline: 2px solid var(--accent)');
    expect(cardSource).toContain('object-fit: contain');
    expect(cardSource).toContain('font-size: 0.875rem');
  });

  it('keeps the file list aligned with comfortable row spacing', () => {
    expect(tableSource).toContain('height: 34px');
    expect(tableSource).toContain('const ROW_HEIGHT = 34;');
    expect(tableSource).toContain('font-size: 0.875rem');
    expect(tableSource).toContain('background: transparent');
  });
});
