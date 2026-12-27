import { onBeforeUnmount, onMounted } from 'vue'
import { useUiStore } from '../stores/ui.js'

// Keys pressed while a dialog is open are the dialog's, wherever the focus is.
export const dialogOpen = () => !!document.querySelector('[role="dialog"]')

// Escape closes an open menu of the Memories screen and does nothing else. Capturing on
// window: a click on the menu's own text takes the focus, and so the key, out of the menu.
export function useMenuEscape(open, close) {
  const ui = useUiStore()
  function onKey(e) {
    if (e.key !== 'Escape' || !open.value || ui.activeView !== 'memories' || dialogOpen()) return
    e.stopImmediatePropagation()
    close()
  }
  onMounted(() => window.addEventListener('keydown', onKey, true))
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
}
