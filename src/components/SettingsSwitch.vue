<script setup lang="ts">
defineProps<{ labelledBy: string; checked: boolean; disabled?: boolean }>()
const emit = defineEmits<{ (e: 'change', checked: boolean): void }>()
</script>

<template>
  <button type="button" role="switch" :aria-labelledby="labelledBy" :aria-checked="checked"
    :disabled="disabled" @click="emit('change', !checked)">
    {{ checked ? '開啟' : '關閉' }}<span aria-hidden="true"></span>
  </button>
</template>

<style scoped>
button {
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  flex: none;
  gap: 12px;
  padding: 7px 0;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 0.88rem;
}
button:disabled { opacity: 0.52; cursor: default; }
button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
span {
  width: 40px;
  height: 20px;
  padding: 3px;
  display: flex;
  align-items: center;
  border: 1px solid var(--content-secondary);
  border-radius: 12px;
  background: var(--bg-overlay-soft);
}
span::after {
  content: '';
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: var(--content-secondary);
  transition: transform 130ms;
}
[aria-checked="true"] span { background: var(--accent); border-color: var(--accent); }
[aria-checked="true"] span::after { transform: translateX(20px); background: var(--text-on-accent); }
button:hover:not(:disabled) span { outline: 2px solid var(--line-default); }
</style>
