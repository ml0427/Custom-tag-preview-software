import { readFileSync } from 'node:fs';
import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { describe, expect, it, vi } from 'vitest';

describe('ThumbnailCard metadata badges', () => {
  const source = readFileSync(new URL('./ThumbnailCard.vue', import.meta.url), 'utf8');

  it('renders an archive page count badge when a page count is available', () => {
    expect(source).toContain('pageCount?: number | null');
    expect(source).toContain('pageCount && pageCount > 0');
    expect(source).toContain('{{ pageCount }} 頁');
  });

  it('only displays a nonzero frequent count when requested in standard view', async () => {
    vi.stubGlobal('localStorage', { getItem: () => null });
    try {
      const { default: ThumbnailCard } = await import('./ThumbnailCard.vue');
      const render = (showOpenCount: boolean, openCount?: number) =>
        renderToString(createSSRApp(ThumbnailCard, {
          item: { name:'note.txt', path:'D:/note.txt', isDir:false, fileSize:2, extension:'txt', modifiedTime:null },
          showOpenCount, openCount, isSelected:false, density:'standard', layout:'medium',
          showCover:false, coverUrl:null, icon:'', typeLabel:'TXT', typeColor:null,
        }));
      expect(await render(true, 5)).toContain('5 次');
      expect(await render(false, 5)).not.toContain('5 次');
      expect(await render(true, 0)).not.toContain('frequent-count');
      expect(await render(true)).not.toContain('frequent-count');
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
