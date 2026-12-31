<script setup lang="ts">
import { ref, computed, nextTick, watch, onBeforeUnmount } from 'vue'
import { api } from '../api'
import { crumbs, label, uniquePaths, type History } from '../utils/explorer'
import { useToast } from '../composables/useToast'
import { dropFiles } from '../composables/useFileOperations'
import AppIcon from './AppIcon.vue'
const props = defineProps<{ history: History; drives: string[]; tags: boolean }>()
const emit = defineEmits<{
  (e:'navigate', path: string | null): void
  (e:'menu' | 'refresh'): void
  (e:'go', dir:'back'|'forward'|'up'): void
}>()
const { show } = useToast()
const location = computed(() => props.history.current)
const path = computed(() => location.value.path)
const parts = computed(() => crumbs(path.value))
const input = ref<HTMLInputElement>()
const bar = ref<HTMLDivElement>()
const editing = ref(false)
const text = ref('')
const matches = ref<string[]>([])
const query = ref(location.value.search)
const selected = ref(-1)
const menu = ref(false)
watch(bar, (el, _old, cleanup) => {
  if (!el || typeof ResizeObserver === 'undefined') return
  const observer = new ResizeObserver(() => { el.scrollLeft = el.scrollWidth })
  observer.observe(el)
  cleanup(() => observer.disconnect())
})
let request = 0
let timer = 0
const close = () => {
  request++
  editing.value = menu.value = false
  selected.value = -1
}
async function suggest(parent: string | null, prefix = '') {
  const id = ++request
  selected.value = -1
  try {
    const children = parent ? await api.listSubdirs(parent) : props.drives
    if (request !== id) return
    matches.value = uniquePaths(children).filter(p => label(p).toLowerCase().startsWith(prefix.toLowerCase())).slice(0,100)
    menu.value = matches.value.length > 0
  } catch { if (request === id) menu.value = false }
}
function complete() {
  const value = text.value.replace(/\//g,'\\')
  const i = value.lastIndexOf('\\')
  void suggest(i < 0 ? null : value.slice(0,i+1), value.slice(i+1))
}
async function edit() {
  text.value = path.value || ''
  editing.value = true
  await nextTick()
  input.value?.focus()
  input.value?.select()
}
function go(p: string) {
  close()
  const value = p.trim().replace(/^"|"$/g,'').replace(/\//g,'\\')
  if (!value) return emit('navigate', null)
  if (!/^(?:[a-z]:(?:\\|$)|\\\\[^\\]+\\[^\\]+)/i.test(value)) return show('請輸入完整資料夾路徑', 'error')
  emit('navigate', /^[a-z]:$/i.test(value) ? value + '\\' : value)
}
const copy = async () => {
  try { if (path.value) await navigator.clipboard.writeText(path.value) }
  catch { void edit() }
}
function runSearch(delay = 250) {
  clearTimeout(timer)
  timer = window.setTimeout(() => { location.value.search = query.value }, delay)
}
watch([location, () => location.value.search], () => {
  clearTimeout(timer)
  close()
  query.value = location.value.search
  nextTick(() => { if (bar.value) bar.value.scrollLeft = bar.value.scrollWidth })
}, { immediate: true })
onBeforeUnmount(() => clearTimeout(timer))
defineExpose({ edit })
</script>
<template>
  <div class="address">
    <button class="menu" title="顯示側欄" @click="emit('menu')">☰</button>
    <button title="上一頁 (Alt+←)" :disabled="!history.back.length" @click="emit('go','back')"><AppIcon name="chevron-left"/></button>
    <button title="下一頁 (Alt+→)" :disabled="!history.forward.length" @click="emit('go','forward')"><AppIcon name="chevron-right"/></button>
    <button title="上一層 (Alt+↑)" :disabled="!path" @click="emit('go','up')"><AppIcon name="arrow-up"/></button>
    <button title="重新整理 (F5)" @click="emit('refresh')"><AppIcon name="refresh"/></button>
    <div class="location" @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && close()">
      <input v-if="editing" ref="input" v-model="text" aria-label="輸入路徑" @input="complete"
        @keydown.enter.prevent="go(matches[selected] ?? text)" @keydown.esc="close"
        @keydown.down.prevent="selected = Math.min(selected+1,matches.length-1)"
        @keydown.up.prevent="selected = Math.max(selected-1,-1)"/>
      <button v-if="!editing" class="home-link" :title="tags ? '標籤' : '首頁'" @click="emit('navigate',null)"><AppIcon :name="tags?'tag':'home'" :size="16"/>{{tags?'標籤':path?'本機':'首頁'}}</button>
      <div v-if="!editing" ref="bar" class="workspace-breadcrumb" @click.self="edit">
        <button v-if="!tags" title="選擇磁碟" @click="suggest(null)">›</button>
        <template v-for="p in parts" :key="p">
          <button :title="p" :data-ctp-path="p" :data-ctp-dest="p" @dragover.prevent @drop.prevent="dropFiles($event,p)" @click="go(p)">{{label(p)}}</button>
          <button :title="'展開 ' + label(p)" @click="suggest(p)">›</button>
        </template>
      </div>
      <button v-if="path && !editing" title="複製路徑" @click="copy"><AppIcon name="copy" :size="15"/></button>
      <div v-if="menu" class="matches">
        <button v-for="(p,i) in matches" :key="p" :class="{selected:i===selected}" @mousedown.prevent @click="go(p)">{{p}}</button>
      </div>
    </div>
    <label v-if="tags || path" class="search">
      <input v-model="query" type="search" :placeholder="tags?'搜尋標籤結果':'搜尋目前位置'"
        @keydown.enter="runSearch(0)" @input="runSearch()"/>
      <AppIcon name="search" :size="15" />
    </label>
    <label v-if="!tags && query" class="scope"><input v-model="location.recursive" type="checkbox"/>子目錄</label>
  </div>
</template>
<style scoped>
.address,.workspace-breadcrumb,.location,.search,button,.scope { display:flex; align-items:center; gap:4px; }
.address { padding:8px 12px; font-size: clamp(12px, .8125rem, 19px); }
button { flex:none; justify-content:center; background:transparent; color:inherit; border-radius:5px; height:31px; min-width:30px; font:inherit; }
button:disabled { opacity:.38; }
.location,.search { position:relative; height:34px; min-width:0; border-radius:6px; padding:0 6px; background:var(--surface-panel); border:1px solid var(--line-default); }
.home-link { flex: none; white-space: nowrap; gap: 5px; padding-inline: 4px; }
.location,.workspace-breadcrumb { flex:1; min-width:0; }
.workspace-breadcrumb { overflow:auto; scrollbar-width:none; }
.workspace-breadcrumb button { min-width:16px; max-width:230px; white-space:nowrap; overflow:hidden; justify-content:start; padding:0 4px; }
input:not([type="checkbox"]) { flex:1; background:transparent; font:inherit; border:0; outline:none; color:inherit; min-width:0; padding:0 6px; }
.search { width:clamp(120px,23vw,420px); margin-left:5px; }
.matches { position:absolute; top:100%; left:0; width:100%; z-index:500; padding:5px; background:var(--surface-raised); border:1px solid var(--line-default); border-radius:7px; box-shadow:var(--shadow-popover); max-height:40vh; overflow:auto; }
.matches button { width:100%; justify-content:start; white-space:nowrap; }
@media (min-width:701px) { .menu { display:none; } }
@media (max-width:650px) { .address { gap:0; padding-inline:4px; } .scope { font-size:11px; } }
button:hover:not(:disabled), button.selected { background:var(--surface-hover); }
.location:focus-within,.search:focus-within { border-bottom:2px solid var(--accent); }
</style>
