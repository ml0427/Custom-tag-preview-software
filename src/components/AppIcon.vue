<script lang="ts">
import { defineComponent, type PropType } from 'vue';

export type AppIconName =
  | 'home' | 'copy' | 'cut' | 'paste' | 'rename' | 'new' | 'sort'
  | 'book' | 'archive'
  | 'folder'
  | 'tag'
  | 'shield'
  | 'settings'
  | 'search'
  | 'arrow-up'
  | 'refresh'
  | 'list'
  | 'grid'
  | 'star'
  | 'panel-right'
  | 'chevron-left'
  | 'chevron-right'
  | 'x'
  | 'play'
  | 'more'
  | 'shuffle'
  | 'adjust'
  | 'bookmark'
  | 'pin'
  | 'trash'
  | 'check'
  | 'alert'
  | 'theme';

export default defineComponent({
  name: 'AppIcon',
  props: {
    name: {
      type: String as PropType<AppIconName>,
      required: true,
    },
    size: {
      type: Number,
      default: 18,
    },
    strokeWidth: {
      type: Number,
      default: 1.8,
    },
  },
});
</script>

<template>
  <svg
    class="app-icon"
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    :stroke-width="strokeWidth"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path v-if="name === 'home'" d="M3 10l9-8 9 8v11h-6v-7H9v7H3z" />
    <path v-else-if="name === 'book'" d="M12 6C9 4 6 4 2 5v14c4-1 7-1 10 1 3-2 6-2 10-1V5c-4-1-7-1-10 1v14"/>
    <path v-else-if="name === 'copy'" d="M8 4h12v12H8zM5 8H3v13h12v-2"/>
    <path v-else-if="name === 'cut'" d="M9 16 18 3M15 16 6 3M9 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0M21 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0"/>
    <path v-else-if="name === 'paste'" d="M8 5H5v16h14V5h-3M8 3h8v4H8z"/>
    <path v-else-if="name === 'rename'" d="M7 6H2v12h5m6 0h9V6h-9M8 2h4m-2 0v20m-2 0h4"/>
    <path v-else-if="name === 'new'" d="M12 3a9 9 0 1 0 .1 0M12 8v8m-4-4h8"/>
    <path v-else-if="name === 'sort'" d="M7 3v18m-4-4 4 4 4-4m6 4V3m-4 4 4-4 4 4"/>
    <template v-else-if="name === 'shuffle'">
      <path d="M3 6h3c5 0 7 12 12 12h3m-4-4 4 4-4 4M3 18h3c2 0 3-2 4-3.5M14 9c1-2 2-3 4-3h3m-4-4 4 4-4 4" />
    </template>
    <template v-else-if="name === 'adjust'">
      <path d="M3 7h4m5 0h9M3 17h9m5 0h4" />
      <circle cx="9.5" cy="7" r="2.5" /><circle cx="14.5" cy="17" r="2.5" />
    </template>
    <template v-else-if="name === 'bookmark'">
      <path d="M6 3h12v18l-6-4-6 4z" />
    </template>
    <template v-else-if="name === 'pin'">
      <path d="m14 3 7 7-3 1-4 4v4l-9-9h4l4-4zM9 15l-6 6" />
    </template>
    <template v-else-if="name === 'theme'">
      <circle cx="12" cy="12" r="8" />
      <path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor" stroke="none" />
    </template>
    <template v-else-if="name === 'archive'">
      <rect x="4" y="4" width="16" height="16" rx="2" />
      <path d="M4 9h16M9 13h6" />
    </template>
    <template v-else-if="name === 'folder'">
      <path d="M3.5 7.5h6.8l2-2h8.2v13H3.5z" />
    </template>
    <template v-else-if="name === 'tag'">
      <path d="M4 4h7l9 9-7 7-9-9z" />
      <circle cx="8" cy="8" r="1" />
    </template>
    <template v-else-if="name === 'shield'">
      <path d="M12 3 20 6v5c0 5-3.4 8.2-8 10-4.6-1.8-8-5-8-10V6z" />
      <path d="m9 12 2 2 4-4" />
    </template>
    <template v-else-if="name === 'settings'">
      <path d="m9.5 3-.4 2.3-1.6.9-2.3-.8-2.5 4.3 1.8 1.5v1.6l-1.8 1.5 2.5 4.3 2.3-.8 1.6.9.4 2.3h5l.4-2.3 1.6-.9 2.3.8 2.5-4.3-1.8-1.5v-1.6l1.8-1.5-2.5-4.3-2.3.8-1.6-.9-.4-2.3z" />
      <circle cx="12" cy="12" r="3.2" />
    </template>
    <template v-else-if="name === 'search'">
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-4-4" />
    </template>
    <template v-else-if="name === 'arrow-up'">
      <path d="m7 10 5-5 5 5M12 5v14" />
    </template>
    <template v-else-if="name === 'refresh'">
      <path d="M20 7v5h-5M4 17v-5h5" />
      <path d="M6.1 8.5A7 7 0 0 1 18.8 10M17.9 15.5A7 7 0 0 1 5.2 14" />
    </template>
    <template v-else-if="name === 'list'">
      <path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01" />
    </template>
    <template v-else-if="name === 'grid'">
      <rect x="4" y="4" width="6" height="6" rx="1" />
      <rect x="14" y="4" width="6" height="6" rx="1" />
      <rect x="4" y="14" width="6" height="6" rx="1" />
      <rect x="14" y="14" width="6" height="6" rx="1" />
    </template>
    <template v-else-if="name === 'star'">
      <path d="m12 3 2.7 5.5 6.1.9-4.4 4.3 1 6-5.4-2.9-5.4 2.9 1-6-4.4-4.3 6.1-.9z" />
    </template>
    <template v-else-if="name === 'panel-right'">
      <rect x="3.5" y="4" width="17" height="16" rx="2" />
      <path d="M14 4v16" />
    </template>
    <path v-else-if="name === 'chevron-left'" d="m15 18-6-6 6-6" />
    <path v-else-if="name === 'chevron-right'" d="m9 18 6-6-6-6" />
    <path v-else-if="name === 'x'" d="M6 6l12 12M18 6 6 18" />
    <path v-else-if="name === 'play'" d="m8 5 11 7-11 7z" />
    <template v-else-if="name === 'more'">
      <circle cx="5" cy="12" r="1" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1" fill="currentColor" stroke="none" />
      <circle cx="19" cy="12" r="1" fill="currentColor" stroke="none" />
    </template>
    <template v-else-if="name === 'trash'">
      <path d="M4 7h16M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5" />
    </template>
    <path v-else-if="name === 'check'" d="m5 12 4 4L19 6" />
    <template v-else-if="name === 'alert'">
      <path d="M12 3 2.8 20h18.4z" />
      <path d="M12 9v4M12 17h.01" />
    </template>
  </svg>
</template>

<style scoped>
.app-icon {
  display: block;
  flex: 0 0 auto;
  overflow: visible;
}
</style>
