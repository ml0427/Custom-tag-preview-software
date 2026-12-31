<script setup lang="ts">
import { ref, nextTick } from 'vue'
import { changeLayout, currentLayout, type Layout, type View } from '../utils/explorer'
import { preferences, visibility } from '../composables/useExplorer'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ view: View }>()
const emit = defineEmits<{ (event: 'close'): void }>()
const layouts: { id: Layout; name: string; path: string }[] = [
  { id:'extraLarge', name:'超大圖示', path:'M4 3h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z M6 22h12' },
  { id:'large', name:'大圖示', path:'M6 5h12a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z M7 21h10' },
  { id:'medium', name:'中圖示', path:'M8 7h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2Z M8 20h8' },
  { id:'small', name:'小圖示', path:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z' },
  { id:'list', name:'清單', path:'M3 5h1m3 0h4m3 0h1m3 0h4M3 12h1m3 0h4m3 0h1m3 0h4M3 19h1m3 0h4m3 0h1m3 0h4' },
  { id:'details', name:'詳細資料', path:'M2 5h20M2 12h20M2 19h20 M8 3v18 M16 3v18' },
  { id:'tiles', name:'並排', path:'M2 4h6v6H2z M2 14h6v6H2z M12 5h10 M12 9h6 M12 15h10 M12 19h6' },
  { id:'content', name:'內容', path:'M2 4h7v6H2z M13 5h9 M13 9h7 M2 15h20 M2 20h20' },
]
const options = [['extensions','副檔名'],['hidden','隱藏的項目'],['system','受保護的系統檔案']] as const
const anchor = ref<HTMLButtonElement>()
const submenu = ref<HTMLElement>()
const position = ref<{ left:string; top:string }>()
const menu = ref<HTMLElement>()
function openOptions(focus = false) {
  if (!anchor.value) return
  const rect = anchor.value.getBoundingClientRect()
  const left = rect.right + 222 < innerWidth ? rect.right : rect.left - 210
  position.value = { left: Math.max(6,left) + 'px', top: Math.max(5, Math.min(innerHeight-163,rect.top)) + 'px' }
  if (focus) nextTick(() => submenu.value?.querySelector('button')?.focus())
}
function selectLayout(key: Layout) {
  changeLayout(props.view,key)
  emit('close')
}
function togglePreview() {
  props.view.pane = props.view.pane === 'preview' ? null : 'preview'
  emit('close')
}
function navigate(e: KeyboardEvent) {
  const nested = position.value && submenu.value?.contains(e.target as Node)
  if (position.value && ['Escape','ArrowLeft'].includes(e.key)) {
    e.stopPropagation()
    position.value = undefined
    anchor.value?.focus()
    return
  }
  if (!['ArrowDown','ArrowUp','Home','End'].includes(e.key)) return
  e.preventDefault()
  const buttons = Array.from((nested ? submenu : menu).value?.querySelectorAll('button') ?? [])
  const index = buttons.indexOf(e.target as HTMLButtonElement)
  const next = e.key === 'Home' ? 0 : e.key === 'End' ? buttons.length-1
    : (index + (e.key === 'ArrowUp' ? -1 : 1) + buttons.length) % buttons.length
  buttons[next]?.focus()
}
</script>

<template>
  <div class="view-popup" @keydown="navigate">
    <div class="view-list surface-popover" role="menu" aria-label="檢視" ref="menu" @scroll="position=undefined">
      <button v-for="entry in layouts" :key="entry.id" role="menuitemradio"
        :aria-checked="currentLayout(view) === entry.id" @pointerenter="position=undefined" @click="selectLayout(entry.id)">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.45"
          stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path :d="entry.path"/></svg>
        {{entry.name}}
      </button>
      <hr>
      <button role="menuitemcheckbox" :aria-checked="view.pane === 'preview'"
        @pointerenter="position=undefined" @click="togglePreview">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
          <rect x="2" y="4" width="20" height="16" rx="2.5"/>
          <path d="M14 5v14" stroke="var(--accent)" stroke-width="2"/>
        </svg>預覽窗格
      </button>
      <hr>
      <button ref="anchor" aria-haspopup="menu" :aria-expanded="!!position" @pointerenter="openOptions()"
        @click="openOptions(true)" @keydown.right.prevent="openOptions(true)">
        <AppIcon name="adjust" :size="18"/>顯示<AppIcon name="chevron-right" :size="14" class="arrow"/>
      </button>
    </div>
    <div v-if="position" ref="submenu" class="view-list sub surface-popover" :style="position" role="menu" aria-label="顯示">
      <button v-for="[key,name] in options" :key="key" role="menuitemcheckbox" :aria-checked="visibility[key]"
        @click="preferences[key]=!visibility[key];emit('close')">{{ name }}</button>
      <hr>
      <button role="menuitem" @click="preferences.hidden=preferences.system=preferences.extensions=null;emit('close')">跟隨 Windows 設定</button>
    </div>
  </div>
</template>

<style scoped>
.view-popup { position: absolute; z-index: 460; top: calc(100% + 5px); right: 0; }
.view-list { width: 174px; padding: 4px; background: var(--surface-raised); color: var(--content-primary); border: 1px solid var(--line-default); border-radius: 8px; box-shadow: var(--shadow-popover); max-height: calc(100dvh - 148px); overflow-y: auto; scrollbar-width: thin; }
.sub { position: fixed; width: 210px; }
button { position: relative; display: flex; width: 100%; align-items: center; gap: 12px; padding: 0 8px 0 27px; border-radius: 4px; height: clamp(25px, calc((100dvh - 190px) / 10), 32px); color: inherit; font: inherit; background: transparent; white-space: nowrap; }
button[aria-checked="true"]::before { content: ''; position: absolute; left: 10px; width: 5px; height: 5px; border-radius: 50%; background: currentColor; }
button:hover,button:focus-visible,button[aria-expanded="true"] { background: var(--surface-hover); }
.arrow { margin-left: auto; }
hr { border: 0; border-top: 1px solid var(--line-default); margin: 4px 0; }
</style>
