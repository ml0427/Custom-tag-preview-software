<script setup lang="ts">
import { ref, watch, nextTick, onUnmounted, onMounted } from 'vue'
import { popup, type Option } from '../menu'
import AppIcon from './AppIcon.vue'
const root = ref<HTMLElement>()
const trail = ref<{ items: Option[]; title: string }[]>([])
const pos = ref({ left: '0px', top: '0px' })
function close() {
  popup.value?.finish()
}
async function fit() {
  await nextTick()
  const el = root.value,
    p = popup.value
  if (!el || !p) return
  pos.value = {
    left: Math.max(5, Math.min(innerWidth - el.offsetWidth - 6, p.x)) + 'px',
    top: Math.max(5, Math.min(innerHeight - el.offsetHeight - 6, p.y)) + 'px',
  }
  el.focus()
}
watch(popup, (p) => {
  trail.value = p ? [{ items: p.items, title: '' }] : []
  if (p) void fit()
})
function pick(item: Option) {
  if (item.children) {
    trail.value.push({ title: item.label, items: item.children })
    void fit()
  } else popup.value?.finish(item)
}
function back() {
  if (trail.value.length > 1) {
    trail.value.pop()
    void fit()
  } else close()
}
function key(e: KeyboardEvent) {
  if (e.key === 'Escape' || e.key === 'ArrowLeft') return back()
  if (!root.value) return
  if (e.key === 'ArrowRight') {
    root.value.querySelector<HTMLButtonElement>('button:focus[aria-haspopup]')?.click()
    return
  }
  if (!['ArrowUp', 'ArrowDown', 'Tab'].includes(e.key)) return
  e.preventDefault()
  const buttons = Array.from(root.value.querySelectorAll('button'))
  const i = buttons.findIndex((b) => b === document.activeElement)
  buttons[
    (i + (e.key === 'ArrowUp' || e.shiftKey ? (i < 0 ? 0 : -1) : 1) + buttons.length) % buttons.length
  ]?.focus()
}
onMounted(() => window.addEventListener('blur', close))
onUnmounted(() => {
  window.removeEventListener('blur', close)
  close()
})
</script>
<template>
  <Teleport to="body"
    ><div
      v-if="popup && trail.length"
      class="menu-layer"
      @pointerdown.self.prevent="close"
      @contextmenu.prevent.stop="close"
      @keydown.stop="key"
    >
      <div class="file-menu" role="menu" aria-label="檔案命令" ref="root" tabindex="-1" :style="pos">
        <button v-if="trail.length > 1" @click="back">
          <AppIcon name="chevron-left" />{{ trail.at(-1)?.title }}
        </button>
        <template v-for="(item, i) in trail.at(-1)?.items" :key="i">
          <hr v-if="item.id === '-'" />
          <button
            v-else
            :class="{ danger: item.id === 'trash' }"
            :role="item.checked == null ? 'menuitem' : 'menuitemcheckbox'"
            :aria-checked="item.checked"
            :aria-haspopup="item.children || item.native?.submenu ? 'menu' : undefined"
            @click="pick(item)"
          >
            <AppIcon v-if="item.icon || item.checked" :name="item.icon || 'check'" :size="16" /><i v-else />
            <span>{{ item.label }}</span
            ><small v-if="item.keys">{{ item.keys }}</small>
            <AppIcon v-if="item.children || item.native?.submenu" name="chevron-right" :size="14" />
          </button>
        </template>
      </div></div
  ></Teleport>
</template>
<style scoped>
.menu-layer {
  position: fixed;
  inset: 0;
  z-index: 9000;
}
.file-menu {
  position: fixed;
  min-width: min(260px, 95vw);
  max-width: min(420px, 95vw);
  max-height: calc(100vh - 12px);
  overflow: auto;
  background: var(--surface-panel);
  color: var(--content-primary);
  padding: 5px;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  outline: none;
  font-size: 0.875rem;
  line-height: 1.4;
}
button {
  background: transparent;
  border: 0;
  cursor: pointer;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 5px 10px;
  color: inherit;
  font: inherit;
  border-radius: var(--radius-sm);
  width: 100%;
  text-align: left;
}
button:hover,
button:focus-visible {
  background: var(--accent-bg-subtle);
  color: var(--accent);
}
button.danger:hover,
button.danger:focus-visible {
  color: var(--color-danger);
}
i {
  width: 16px;
}
span {
  flex: 1;
  overflow-wrap: anywhere;
}
small {
  color: var(--content-secondary);
}
hr {
  height: 1px;
  border: none;
  background: var(--line-default);
  margin: 3px 6px;
}
</style>
