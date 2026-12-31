import { useToast } from '../composables/useToast'

// Copy a label even when dragging it normally moves a file, tab or tag.
// Read rendered text, never an entire panel or a tooltip containing a different path.
function labelAt(target: EventTarget | null): string {
  if (!(target instanceof Element)) return ''
  if (target.closest('input, textarea, [contenteditable="true"]')) return ''
  if (target instanceof HTMLSelectElement) return target.selectedOptions[0]?.label ?? ''
  const element = target.closest('mark')?.parentElement ?? target
  if (!(element instanceof HTMLElement)) return ''
  const hasText = Array.from(element.childNodes).some(node =>
    node.nodeType === Node.TEXT_NODE && node.textContent?.trim())
  if (!hasText && !element.matches('button, [role="menuitem"]')) return ''
  return element.innerText.trim()
}

export function installTextCopy() {
  const { show } = useToast()
  let start: { x: number; y: number; target: EventTarget | null } | undefined
  let consumeClick = false

  window.addEventListener('pointerdown', event => {
    consumeClick = false
    if (event.target instanceof Element && event.button === 0 &&
        !event.target.closest('input, textarea, [contenteditable="true"]') &&
        event.target.closest('button, [draggable="true"], [role="button"]')) {
      // Chromium can keep a previous text range when a draggable item takes focus.
      window.getSelection()?.removeAllRanges()
    }
    start = event.button === 0 ? { x: event.clientX, y: event.clientY, target: event.target } : undefined
  }, true)
  window.addEventListener('pointercancel', () => { start = undefined }, true)
  window.addEventListener('pointerup', event => {
    const from = start
    start = undefined
    if (!from || event.button !== 0) return
    if (Math.hypot(event.clientX - from.x, event.clientY - from.y) > 4) {
      // Selecting a caption must not also activate its button or link.
      consumeClick = !!window.getSelection()?.toString() ||
        (from.target instanceof Element && !!from.target.closest('button, [role="button"]'))
      return
    }
    if (!event.altKey || event.ctrlKey || event.shiftKey || event.target !== from.target) return
    const text = labelAt(event.target)
    if (!text) return
    consumeClick = true
    void Promise.resolve().then(() => navigator.clipboard.writeText(text)).then(
      () => show('已複製文字', 'success', 1200),
      () => show('無法寫入剪貼簿', 'error'),
    )
  }, true)
  const stopActivation = (event: MouseEvent) => {
    if (!consumeClick || !event.detail) return
    event.preventDefault()
    event.stopImmediatePropagation()
  }
  window.addEventListener('click', stopActivation, true)
  window.addEventListener('dblclick', stopActivation, true)
}
