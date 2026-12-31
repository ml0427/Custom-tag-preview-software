import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

describe('Tabbed explorer shell', () => {
  const app = readFileSync(new URL('../App.vue', import.meta.url), 'utf8')
  const pane = readFileSync(new URL('./ExplorerPane.vue', import.meta.url), 'utf8')

  it('keeps both browsing contexts inside a keyed tab and removes the activity rail', () => {
    expect(app).toContain('class="app-shell"')
    expect(app).toContain('role="tablist"')
    expect(app).toContain(':key="tab.id"')
    expect(app).not.toContain('ActivityBar')
    expect(pane).toContain('class="context-sidebar"')
    expect(pane).toContain('class="content-stage"')
    expect(pane).toContain(`:state="mode === 'workspace' ? directory : filter"`)
    expect(pane).toContain('tab.workspace.current')
    expect(pane).toContain('tab.tags.current')
  })
  it('previews the same drag destination in the sidebar, address bar and gallery', () => {
    expect(pane).toContain('temporarily.value ?? tab.mode')
    expect(pane).toContain(`:tags="panel === 'tags'"`)
    expect(pane).toContain('v-show="panel === mode && !home"')
    expect(pane).toContain('preview.value ?? tab.workspace.current')
    expect(pane).toContain('preview.value = undefined')
  })
  it('retains disk browsing and reconciliation without source registration', () => {
    expect(app).toContain('api.listDrives()')
    expect(app).toContain('ExternalChangesDialog')
    expect(pane).toContain('<HomeView')
    expect(pane).toContain('aria-label="主要導覽"')
    expect(pane).toContain('<SourcePanel')
    expect(pane).toContain('<TagSidebar')
  })
})
