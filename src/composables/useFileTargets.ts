import {useTagVisibility} from './useTagVisibility'
import { computed, ref } from 'vue'
import type { FileItem } from '../api'
import { hasTagDrag, dropTags, tagDropLabel } from '../tagGroups'
import { contextMenu, beginFileDrag, dropFiles, isFileDrag } from './useFileOperations'
import { useToast } from './useToast'

export function useFileTargets(
  props: { selectedPaths: string[]; dir: string | null; items: FileItem[] },
  choose: (item: FileItem) => void,
  refresh: () => void,
  command: (action:string,item: FileItem) => void,
  apply: (item: FileItem) => Promise<void>,
  fallback: (event:MouseEvent,item:FileItem) => void,
) {
  const showTags=useTagVisibility()
  const over = ref('')
  const hint = ref('')
  const paths = (item: FileItem) => props.selectedPaths.includes(item.path) ? props.selectedPaths : [item.path]
  const visible = computed(() => new Set(props.items.map(item => item.path)))
  const hidden = computed(() => props.selectedPaths.some(path => !visible.value.has(path)))
  const drag = (e: DragEvent,item: FileItem) => {
    if (!props.selectedPaths.includes(item.path)) choose(item)
    beginFileDrag(e, paths(item))
  }
  const hover = (e: DragEvent,item: FileItem) => {
    const tags = hasTagDrag(e)
    if (!tags && (!item.isDir || !isFileDrag(e))) return
    e.stopPropagation()
    e.preventDefault()
    over.value = item.path
    hint.value = tags ? (hidden.value ? '請先取消未顯示的選取項目' : tagDropLabel(paths(item),e)) : ''
  }
  const leave = () => { over.value = hint.value = '' }
  const drop = async (e: DragEvent,item: FileItem) => {
    leave()
    if (hasTagDrag(e)) {
      if (hidden.value) {
        e.preventDefault()
        e.stopPropagation()
        useToast().show('請先取消未顯示的選取項目')
        return
      }
      if (await dropTags(e,paths(item))) refresh()
    } else if (item.isDir && isFileDrag(e)) {
      e.stopPropagation()
      await dropFiles(e,item.path)
    }
  }
  const menu = async (e: MouseEvent,item: FileItem) => {
    e.stopPropagation()
    if (hidden.value && props.selectedPaths.includes(item.path)) {
      useToast().show('請先取消未顯示的選取項目')
      return
    }
    const selected = paths(item)
    if (!props.selectedPaths.includes(item.path)) choose(item)
    try {
      const action = await contextMenu(selected,props.dir,item.isDir,e,showTags.value)
      if (action === 'applyRules') return await apply(item)
      if (action === 'fallback') return fallback(e,item)
      if (action) command(action,item)
    } catch (error) { useToast().show('無法開啟選單：' + String(error),'error') }
  }
  return { drag, hover, leave, drop, menu, over, hint }
}
