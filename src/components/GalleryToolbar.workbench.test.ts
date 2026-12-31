import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

describe('Archive Workbench gallery command bar', () => {
  const toolbar = readFileSync(new URL('./GalleryToolbar.vue', import.meta.url), 'utf8');
  const gallery = readFileSync(new URL('./ItemGallery.vue', import.meta.url), 'utf8');

  it('groups search and view controls into accessible regions', () => {
    expect(toolbar).toContain('class="gallery-command-bar"');
    expect(toolbar).toContain('aria-haspopup="menu"');
    expect(toolbar).toContain('aria-label="檢視"');
    expect(toolbar).toContain('<GalleryOptions');
    expect(toolbar).toContain('<AppIcon');
  });

  it('keeps quick tagging in the toolbar and selection counts in the status bar', () => {
    const header = gallery.slice(gallery.indexOf('<GalleryInfoBar'), gallery.indexOf('class="table-wrapper"'));
    const status = gallery.slice(gallery.indexOf('class="status-bar"'), gallery.indexOf('class="inspector-resizer"'));
    expect(header).not.toContain('selectedPaths.length');
    expect(header).not.toContain('totalSizeLabel');
    expect(header).toContain('hiddenCount');
    expect(toolbar).toContain('aria-label="快速貼標"');
    expect(toolbar).toContain("run('quickTags')");
    expect(gallery).toContain("action === 'quickTags'");
    expect(status).not.toContain('快速貼標');
    expect(status).toContain('已選取 {{ selectedPaths.length }}');
    expect(status).toContain('@click="clearSelection"');
    expect(gallery).not.toContain('class="batch-action-bar"');
  });
});
