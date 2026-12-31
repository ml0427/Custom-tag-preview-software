import { inject, provide, ref, watch, type Ref } from 'vue'
import { folderMode, hasTags } from '../folderPolicy'
import { onChange } from '../platform'
const visibleKey = Symbol('showTags')
export const useTagVisibility = () => inject<Ref<boolean>>(visibleKey, ref(true))
export function provideTagVisibility(path: () => string | null) {
  const visible = ref(false)
  provide(visibleKey, visible)
  watch(
    path,
    (dir, _, cleanup) => {
      visible.value = !dir
      if (!dir) return
      let current = true,
        request = 0
      const update = async () => {
        const id = ++request
        const result = await folderMode(dir).catch(() => null)
        if (current && id === request) visible.value = !!result && hasTags(result.mode)
      }
      void update()
      const stop = onChange((paths) => {
        if (!paths.length) void update()
      }).catch(() => null)
      cleanup(() => {
        current = false
        void stop.then((fn) => fn?.())
      })
    },
    { immediate: true },
  )
  return visible
}
