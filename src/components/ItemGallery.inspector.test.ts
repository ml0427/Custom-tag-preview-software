import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import type { FileItem, Item } from '../api';
import PreviewPane from './PreviewPane.vue';

vi.mock('../platform', () => ({ nativeImage: vi.fn(async () => '') }));

function renderPane(quick: boolean, count = 1, settling = false) {
  const files: FileItem[] = Array.from({ length: count }, (_, i) => ({
    path: 'D:/books/' + i, name: 'Folder ' + i, isDir: true, settling,
    fileSize: null, modifiedTime: null, extension: null,
  }));
  const allTags = [{ id: 1, name: '旅行' }];
  const items: Item[] = files.map((file, id) => ({
    id, name: file.name, path: file.path, itemType: 'folder', tags: allTags,
    fileSize: null, fileModifiedAt: null, coverCachePath: null, fingerprint: null,
    category: null, existsOnDisk: true, missingSince: null, lastSeenAt: null,
    openCount: 0, importAt: '',
  }));
  return renderToString(createSSRApp(PreviewPane, {
    quick, files, items, allTags, itemByPath: new Map(items.map(item => [item.path, item])),
    hidden: false, busy: false, editing: false, searchOnly: false,
  }));
}

describe('Archive Workbench Inspector', () => {
  const gallery = readFileSync(new URL('./ItemGallery.vue', import.meta.url), 'utf8');
  const preview = readFileSync(new URL('./PreviewPane.vue', import.meta.url), 'utf8');
  const detailForm = readFileSync(new URL('./DetailFormLayout.vue', import.meta.url), 'utf8');
  const modalSources = [
    'ItemDetailModal.vue',
    'ItemCategoryModal.vue',
    'FolderDetailModal.vue',
    'CategoryManageModal.vue',
    'ScanWizardModal.vue',
  ].map(file => readFileSync(new URL(`./${file}`, import.meta.url), 'utf8'));

  it('keeps file information and editing in the regular preview', async () => {
    const html = await renderPane(false);
    expect(html).toContain('aria-label="預覽窗格"');
    expect(html).toContain('class="info-pane"');
    expect(html).toContain('編輯');
    expect(html).not.toContain('搜尋或建立標籤');
  });

  it.each([1, 2])('shows only tagging controls for %i selected items in quick mode', async count => {
    const html = await renderPane(true, count);
    const title = count === 1 ? '快速貼標' : '批次貼標';
    expect(html).toContain('關閉' + title);
    expect(html.match(/<h2\b/g)).toHaveLength(1);
    expect(html).toContain('搜尋或建立標籤');
    expect(html.match(/清除全部標籤/g)).toHaveLength(1);
    expect(html).toContain('移除 旅行');
    expect(html).not.toMatch(/預覽|編輯|info-pane|D:\/books/);
  });

  it('keeps the quick pane closable without previewing a pending selection', async () => {
    const html = await renderPane(true, 1, true);
    expect(html).toContain('關閉快速貼標');
    expect(html).toContain('尚未就緒');
    expect(html).not.toMatch(/info-pane|搜尋或建立標籤|清除全部標籤/);
  });

  it('preserves the summary when selecting multiple items in ordinary preview', async () => {
    const html = await renderPane(false, 2);
    expect(html).toContain('class="info-pane"');
    expect(html).toContain('批次貼標');
    expect(html.match(/清除全部標籤/g)).toHaveLength(1);
  });

  it('uses one persisted pane for preview, editing and bulk tagging', () => {
    expect(gallery.match(/<PreviewPane\b/g)).toHaveLength(1);
    expect(gallery).not.toMatch(/<(QuickTagPane|ExplorerInfoPane)\b/);
    expect(gallery).toContain("props.state.view.pane === 'preview'");
    expect(preview).toContain('<PreviewEditPanel');
    expect(preview).toContain('<QuickTagPane');
    expect(preview).toContain('multiple || quick');
    expect(preview).toContain('!props.hidden');
  });

  it('opens item details from both gallery views', () => {
    expect(gallery.match(/@showDetails="openDetails"/g)).toHaveLength(2);
  });

  it('removes the global details toggle now that items own the action', () => {
    expect(gallery).not.toContain('class="details-button"');
    expect(gallery).not.toContain('class="inspector-toggle"');
  });

  it('keeps the gallery header compact and contextual', () => {
    const address = readFileSync(new URL('./AddressBar.vue', import.meta.url), 'utf8');
    expect(address).toContain('class="workspace-breadcrumb"');
    expect(gallery).not.toContain('class="workspace-heading"');
    expect(gallery).not.toContain('class="workspace-count"');
    expect(gallery).not.toContain('class="workspace-index"');
    expect(gallery).not.toContain('class="workspace-kicker"');
  });

  it('wires the resizer active state from the preview resize composable', () => {
    const match = gallery.match(/const\s*\{(?<body>[\s\S]*?)\}\s*=\s*useGalleryPreviewResize\(\)/);
    expect(match?.groups?.body).toContain('isResizing');
  });

  it('uses one modal surface across editing workflows', () => {
    for (const source of modalSources) {
      expect(source).toContain('workbench-modal');
    }
  });

  it('forwards detail modal attributes to the dialog surface instead of the backdrop', () => {
    expect(detailForm).toContain('defineOptions({ inheritAttrs: false })');
    expect(detailForm).toContain('class="modal-content workbench-modal" v-bind="$attrs"');
  });
});
