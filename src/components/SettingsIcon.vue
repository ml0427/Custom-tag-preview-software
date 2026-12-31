<script setup lang="ts">
const paths = {
  home: 'M3 10 12 2l9 8v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1Z',
  folder: 'M2 6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2Z',
  windows: 'M5 6V4a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-2 M4 7h11q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V9q0-2 2-2ZM2 11h15',
  update: 'M3 4v6h6 M21 20v-6h-6 M3 10a9.2 9.2 0 0 1 17-3M21 14a9.2 9.2 0 0 1-17 3',
  bell: 'M10 20a2.2 2.2 0 0 0 4 0 M12 2v2 M5 11a7 7 0 0 1 14 0c0 2 0 3 1.5 5q1 1.5-1 1.5h-15q-2 0-1-1.5C5 14 5 13 5 11Z',
  log: 'M13 2H6a2 2 0 0 0-2 2v16q0 2 2 2h12q2 0 2-2V9L13 2Z M13 2v6q0 1 1 1h6 M7.5 13H16 M7.5 17H14',
  down: 'M5 9l7 7 7-7',
}
defineProps<{ name: keyof typeof paths }>()
</script>

<template>
  <svg viewBox="0 0 24 24" aria-hidden="true" stroke="currentColor" fill="none"
    stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
    <path :d="paths[name]" />
  </svg>
</template>

<style scoped>
svg { flex: none; width: 22px; height: 22px; }
</style>
