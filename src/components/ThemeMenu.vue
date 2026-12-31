<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { MAX_FONT_SIZE, MIN_FONT_SIZE, useFontSizeStore } from '../stores/fontSizeStore'
import { useThemeStore, type ThemeId } from '../stores/themeStore'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ active: boolean }>()
const theme = useThemeStore()
const font = useFontSizeStore()
const choices: { id: ThemeId; label: string; bg: string; ink: string }[] = [
  { id: 'light', label: '清爽 · Light', bg: '#f5f6f8', ink: '#315fc7' },
  { id: 'dark', label: '深色 · Dark', bg: '#1d222b', ink: '#a5beff' },
  { id: 'obsidian', label: '琥珀 · Obsidian', bg: '#08090c', ink: '#d8a646' },
  { id: 'forge', label: '工業橘 · Forge', bg: '#0c0d0f', ink: '#ff6b35' },
  { id: 'parchment', label: '暖紙色 · Parchment', bg: '#f0e9dc', ink: '#b0431e' },
  { id: 'phosphor', label: '螢光綠 · Phosphor', bg: '#020604', ink: '#00ff41' },
]
const root = ref<HTMLElement>()
const trigger = ref<HTMLButtonElement>()
const menu = ref<HTMLElement>()
const valueField = ref<HTMLInputElement>()
const opened = ref(false)

function commit() {
  const field = valueField.value
  if (!field) return
  if (Number.isFinite(field.valueAsNumber)) font.setFontSize(field.valueAsNumber)
  field.value = String(font.current)
}
function typeSize(event: Event) {
  const field = event.target as HTMLInputElement
  if (field.validity.valid && field.value !== '') font.setFontSize(field.valueAsNumber)
}
function close(restore = false) {
  if (!opened.value) return
  commit()
  opened.value = false
  if (restore) trigger.value?.focus()
}
function outside(event: Event) {
  if (!root.value?.contains(event.target as Node)) close()
}
async function toggle(event: MouseEvent) {
  if (opened.value) return close()
  opened.value = true
  await nextTick()
  if (menu.value) menu.value.scrollTop = menu.value.scrollHeight
  if (!event.detail) menu.value?.querySelector<HTMLButtonElement>('[aria-pressed="true"]')?.focus()
}
function key(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  event.stopPropagation()
  event.preventDefault()
  if (valueField.value) valueField.value.value = String(font.current)
  close(true)
}
function detach() {
  document.removeEventListener('pointerdown', outside, true)
  document.removeEventListener('focusin', outside, true)
  document.removeEventListener('keydown', key, true)
}
watch(opened, visible => {
  if (!visible) return detach()
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('focusin', outside, true)
  document.addEventListener('keydown', key, true)
})
watch(() => props.active, active => { if (!active) close() })
onBeforeUnmount(detach)
</script>

<template>
  <div ref="root" class="theme-menu">
    <button ref="trigger" type="button" class="open-theme" title="主題與字型大小"
      :aria-expanded="opened" @click="toggle">
      <AppIcon name="theme" :size="18"/>主題
    </button>
    <section v-if="opened" ref="menu" class="palette" aria-label="主題與字型大小">
      <h2>主題</h2>
      <button v-for="choice in choices" :key="choice.id" type="button" class="choice"
        :aria-pressed="theme.current === choice.id" @click="theme.setTheme(choice.id)">
        <span class="swatch" aria-hidden="true" :style="{ background: choice.bg, color: choice.ink }"></span>
        <span>{{ choice.label }}</span>
        <AppIcon v-if="theme.current === choice.id" name="check" :size="17"/>
      </button>
      <div class="font-block">
        <div class="font-head">
          <span>字型大小</span>
          <label>
            <input ref="valueField" type="number" aria-label="字型大小，單位 px" inputmode="numeric"
              :min="MIN_FONT_SIZE" :max="MAX_FONT_SIZE" step="1" :value="font.current"
              @input="typeSize" @blur="commit" @keydown.enter.prevent="valueField?.blur()" /> px
          </label>
        </div>
        <input type="range" aria-label="字型大小" :aria-valuetext="font.current + ' px'"
          :min="MIN_FONT_SIZE" :max="MAX_FONT_SIZE" step="1" :value="font.current"
          :style="{ '--progress': (font.current - MIN_FONT_SIZE) / (MAX_FONT_SIZE - MIN_FONT_SIZE) * 100 + '%' }"
          @input="font.setFontSize(($event.target as HTMLInputElement).valueAsNumber)" />
        <div class="limits" aria-hidden="true"><span>{{ MIN_FONT_SIZE }}</span><span>{{ MAX_FONT_SIZE }}</span></div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.theme-menu { position: relative; flex: 1; display: flex; }
button { display: flex; align-items: center; border: 0; background: transparent; color: inherit; border-radius: 5px; }
button:hover { background: var(--surface-hover); }
.open-theme { justify-content: center; width: 100%; padding: 8px 4px; gap: 9px; font-size: var(--sidebar-action-font-size); }
.open-theme[aria-expanded="true"] { color: var(--accent); background: var(--accent-bg-subtle); }
.palette { position: absolute; bottom: calc(100% + 10px); left: 0; z-index: 550; border: 1px solid var(--line-default); border-radius: 9px; background: var(--bg-panel); color: var(--content-primary); box-shadow: var(--shadow-popover); width: min(276px, 100vw - 18px); max-height: calc(100dvh - 68px); padding: 6px; overflow: auto; scrollbar-width: thin; }
h2, .font-head { font-size: clamp(13px, .82rem, 16px); font-weight: 600; color: var(--content-secondary); }
h2 { margin: 0; padding: 7px 10px; }
.choice { width: 100%; padding: 9px 11px; gap: 12px; font-size: clamp(14px, .9rem, 18px); line-height: 1.45; }
.choice[aria-pressed="true"] { background: var(--accent-bg-subtle); }
.choice :deep(svg) { margin-left: auto; color: var(--accent); stroke-width: 2.2; flex: none; }
.swatch { width: 28px; height: 21px; flex: none; border-radius: 4px; position: relative; box-shadow: 0 0 0 1px var(--border-strong); }
.swatch::before, .swatch::after { content: ''; position: absolute; border-radius: 2px; left: 5px; top: 5px; width: 16px; height: 3px; background: currentColor; }
.swatch::after { top: 12px; width: 10px; opacity: .6; }
.font-block { border-top: 1px solid var(--line-default); margin-top: 6px; padding: 12px 10px 5px; }
.font-head, .limits { display: flex; align-items: center; justify-content: space-between; }
label { display: flex; align-items: center; gap: 6px; font-size: 14px; font-weight: 400; }
input[type=number] { width: 62px; padding: 4px 4px 4px 8px; color: var(--content-primary); font: inherit; font-size: 15px; background: var(--bg-input); border: 1px solid var(--line-default); border-bottom-color: var(--border-strong); border-radius: 5px; }
input[type=number]:focus { outline: none; border-bottom: 2px solid var(--accent); padding-bottom: 3px; }
input[type=range] { display: block; appearance: none; width: 100%; height: 28px; margin: 6px 0 0; cursor: pointer; background: none; accent-color: var(--accent); }
input[type=range]::-webkit-slider-runnable-track { height: 4px; background: linear-gradient(to right, var(--accent) var(--progress), color-mix(in srgb, var(--content-primary) 42%, transparent) var(--progress)); border-radius: 3px; }
input[type=range]::-webkit-slider-thumb { appearance: none; width: 19px; height: 19px; margin-top: -7.5px; background: var(--accent); border: 4px solid var(--bg-elevated); border-radius: 50%; box-shadow: 0 0 0 1px var(--line-default); }
input[type=range]:hover::-webkit-slider-thumb { border-width: 3px; }
.limits { color: var(--content-secondary); font-size: 12px; line-height: 1.2; padding: 0 1px 2px; }
</style>
