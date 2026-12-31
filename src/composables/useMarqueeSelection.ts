import { onBeforeUnmount, ref } from 'vue'
import type { FileItem } from '../api'

type Point = { x: number; y: number }
type Layout = { left: number; top: number; columns: number; width: number; height: number; inset: number }

// Use content coordinates so items outside the virtual window are included.
export function marqueeRange(start: Point, end: Point, layout: Layout, count: number) {
  const { left, top, columns, width, height, inset } = layout
  const firstRow = Math.max(0, Math.floor((Math.min(start.y, end.y) - top + inset) / height))
  const lastRow = Math.min(Math.ceil(count / columns) - 1, Math.ceil((Math.max(start.y, end.y) - top - inset) / height) - 1)
  const firstCol = Math.max(0, Math.floor((Math.min(start.x, end.x) - left + inset) / width))
  const lastCol = Math.min(columns - 1, Math.ceil((Math.max(start.x, end.x) - left - inset) / width) - 1)
  return { firstRow, lastRow, firstCol, lastCol }
}

export function marqueePaths(
  items: FileItem[], columns: number, range: ReturnType<typeof marqueeRange>,
  initial: string[], toggle: boolean,
) {
  const paths = new Set(initial)
  for (let row = range.firstRow; row <= range.lastRow; row++) {
    for (let col = range.firstCol; col <= range.lastCol; col++) {
      const item = items[row * columns + col]
      if (!item) break
      if (toggle && paths.has(item.path)) paths.delete(item.path)
      else paths.add(item.path)
    }
  }
  return [...paths]
}

export function useMarqueeSelection(
  props: { items: FileItem[]; selectedPaths: string[] },
  select: (paths: string[]) => void,
  measure: (outer: HTMLElement) => Layout,
) {
  const box = ref<{ left: string; top: string; width: string; height: string }>()
  let cancel: (() => void) | undefined
  let suppressClick = false
  onBeforeUnmount(() => cancel?.())

  function startMarquee(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || event.pointerType === 'touch' || cancel) return
    suppressClick = false
    const target = event.target as HTMLElement
    const outer = event.currentTarget as HTMLElement
    if (event.altKey || target.closest('thead, input, button, textarea, a, [contenteditable]')) return
    const row = target.closest('[data-ctp-path]')
    if (row && !target.matches('.col-name, .name-cell, .col-settings, .tag-chips, .col-tags, .thumb-card, .thumb-info, .thumb-tags')) return
    const rect = outer.getBoundingClientRect()
    if (event.clientX >= rect.left + outer.clientWidth || event.clientY >= rect.top + outer.clientHeight) return
    const layout = measure(outer)
    if (layout.width <= 0 || layout.height <= 0) return
    const initial = [...props.selectedPaths]
    const base = event.ctrlKey || event.shiftKey ? initial : []
    const start = { x: event.clientX - rect.left + outer.scrollLeft, y: event.clientY - rect.top + outer.scrollTop }
    let pointer = event
    let frame = 0
    let previous = ''
    const controller = new AbortController()
    const options = { signal: controller.signal, capture: true }
    event.preventDefault()
    window.getSelection()?.removeAllRanges()
    outer.focus({ preventScroll: true })
    target.setPointerCapture(event.pointerId)

    const paint = () => {
      const bounds = outer.getBoundingClientRect()
      const x = Math.max(0, Math.min(outer.clientWidth, pointer.clientX - bounds.left))
      const y = Math.max(layout.top, Math.min(outer.clientHeight, pointer.clientY - bounds.top))
      const end = { x: x + outer.scrollLeft, y: y + outer.scrollTop }
      box.value = {
        left: Math.min(start.x, end.x) + 'px', top: Math.min(start.y, end.y) + 'px',
        width: Math.max(1, Math.abs(end.x - start.x)) + 'px',
        height: Math.max(1, Math.abs(end.y - start.y)) + 'px',
      }
      const range = marqueeRange(start, end, layout, props.items.length)
      const key = Object.values(range).join(',')
      if (key !== previous) {
        previous = key
        select(marqueePaths(props.items, layout.columns, range, base, event.ctrlKey))
      }
    }
    const tick = () => {
      frame = 0
      const bounds = outer.getBoundingClientRect()
      const step = (pos: number, low: number, high: number) =>
        Math.max(-20, Math.min(20, pos < low + 24 ? pos - low - 24 : Math.max(0, pos - high + 24)))
      const { scrollTop, scrollLeft } = outer
      outer.scrollTop += step(pointer.clientY, bounds.top + layout.top, bounds.top + outer.clientHeight)
      outer.scrollLeft += step(pointer.clientX, bounds.left, bounds.left + outer.clientWidth)
      paint()
      if (outer.scrollTop !== scrollTop || outer.scrollLeft !== scrollLeft) frame = requestAnimationFrame(tick)
    }
    const finish = (abort: boolean) => {
      controller.abort()
      cancelAnimationFrame(frame)
      if (outer.hasPointerCapture(event.pointerId)) outer.releasePointerCapture(event.pointerId)
      if (target.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId)
      if (abort && box.value) select(initial)
      if (!abort && !box.value && !row && !event.ctrlKey && !event.shiftKey) select([])
      box.value = undefined
      cancel = undefined
    }
    cancel = () => finish(true)
    window.addEventListener('pointermove', move => {
      if (move.pointerId !== event.pointerId) return
      pointer = move
      if (!suppressClick) {
        if (Math.hypot(move.clientX - event.clientX, move.clientY - event.clientY) < 4) return
        suppressClick = true
        outer.setPointerCapture(event.pointerId)
      }
      if (!frame) frame = requestAnimationFrame(tick)
    }, options)
    window.addEventListener('pointerup', up => {
      if (up.pointerId !== event.pointerId) return
      pointer = up
      if (suppressClick) paint()
      finish(false)
    }, options)
    window.addEventListener('pointercancel', e => { if (e.pointerId === event.pointerId) finish(true) }, options)
    window.addEventListener('blur', cancel, { signal: controller.signal })
    window.addEventListener('keydown', e => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      e.stopPropagation()
      finish(true)
    }, options)
  }

  function suppressMarqueeClick(event: MouseEvent) {
    if (suppressClick && event.detail) {
      event.preventDefault()
      event.stopPropagation()
    }
  }
  return { box, startMarquee, suppressMarqueeClick }
}
