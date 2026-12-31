import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

describe('Gallery preview pane entry points', () => {
  const table = readFileSync(new URL('./FileExplorerTable.vue', import.meta.url), 'utf8');
  const grid = readFileSync(new URL('./ThumbnailGridView.vue', import.meta.url), 'utf8');
  const card = readFileSync(new URL('./ThumbnailCard.vue', import.meta.url), 'utf8');

  it('keeps the column picker aligned with an empty cell in each row', () => {
    expect(table).toContain('title="欄位顯示設定"');
    expect(table).toContain('<td class="col-settings"></td>');
    expect(table).not.toContain('row-details-btn');
  });

  it('does not add a preview button on thumbnail cards', () => {
    expect(card).not.toContain('thumb-details-action');
    expect(card).not.toContain('showDetails');
    expect(grid).not.toContain('@showDetails');
  });

  it.each([['list', table], ['grid', grid]])('opens the preview pane from the %s fallback menu', (_, source) => {
    expect(source.match(/emit\('showDetails'/g)).toHaveLength(1);
    expect(source).toMatch(/emit\('showDetails', contextMenu.item!\)[^>]*>預覽窗格<\/button>/);
  });
});
