<script setup lang="ts">
import { inject, ref } from 'vue'
import { tagSyncKey } from '../composables/useTagSyncStatus'
import AppIcon from './AppIcon.vue'

const { pending, label, retryLabel, error, retry, retrying } = inject(tagSyncKey)!
const details = ref<HTMLDetailsElement>()
function closeDetails() {
  if (details.value) details.value.open = false
}
</script>

<template>
  <span v-if="pending" class="sync" role="status">正在同步標籤…</span>
  <div v-else-if="error" class="sync failed" role="status">
    <details ref="details" @keydown.esc.stop="closeDetails">
      <summary :title="error" :aria-label="label + '，查看詳細訊息'">
        <AppIcon name="alert" :size="15" /><span>{{ label }}</span>
      </summary>
      <div class="sync-message" tabindex="0">{{ error }}</div>
    </details>
    <button type="button" :disabled="retrying" :aria-label="retryLabel"
      @click="retry">重試</button>
  </div>
</template>

<style scoped>
.sync, summary {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 4px;
  color: var(--accent);
  font-size: clamp(12px, 0.78rem, 15px);
  line-height: 1.25;
}
.failed, summary { color: var(--color-warning); }
summary, button { padding: 2px 4px; border-radius: 4px; cursor: pointer; }
summary { list-style: none; vertical-align: middle; text-decoration: underline dotted; text-underline-offset: 3px; }
button { font: inherit; color: var(--accent); background: transparent; }
button:disabled { opacity: .55; cursor: default; }
summary:hover, button:hover:not(:disabled) { background: var(--accent-bg-subtle); }
.sync-message {
  position: absolute;
  bottom: 100%;
  left: 0;
  z-index: 200;
  width: min(100%, 32rem);
  max-height: 28vh;
  overflow: auto;
  padding: 10px;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-sm);
  background: var(--surface-raised);
  box-shadow: var(--shadow-popover);
  color: var(--content-primary);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}
@container gallery (max-width: 460px) {
  .sync, summary { gap: 2px; font-size: 12px; }
  summary, button { padding-inline: 1px; }
  summary :deep(svg) { display: none; }
}
</style>
