import { defineStore } from 'pinia'
import { ref, watch } from 'vue'
import { readStored } from '../lib/localStore'

const STORAGE_KEY = 'mynd.baseFontPx'
const LEGACY_PERCENT_KEY = 'mynd.fontScale' // the old 80-130% slider, migrated once
export const MIN_PX = 12
export const MAX_PX = 20
export const DEFAULT_PX = 14

const clampPx = v => Math.min(MAX_PX, Math.max(MIN_PX, Math.round(v)))
const positive = raw => {
  const n = Number(raw)
  return Number.isFinite(n) && n > 0 ? n : null
}

// Almost every component here sets font-size in hardcoded px, not rem, so a
// CSS variable scale wouldn't reach most of the app. `zoom` scales the whole
// rendered tree (text, spacing, layout) together and actually reflows content
// (unlike `transform: scale`, which just visually stretches without
// adjusting layout), so it's the only lever that touches "anything else"
// as the user asked, without rewriting every inline font-size in the app.
// The setting is a base font size in px; the body size (14 px) is zoom 1.
export const useFontScaleStore = defineStore('fontScale', () => {
  const storedPx = positive(readStored(STORAGE_KEY))
  const legacyPercent = positive(readStored(LEGACY_PERCENT_KEY))
  const px = ref(
    storedPx !== null ? clampPx(storedPx)
      : legacyPercent !== null ? clampPx((DEFAULT_PX * legacyPercent) / 100)
        : DEFAULT_PX
  )

  // Storage can be blocked (private windows, blocked site data) or full; the
  // size still applies for this session. The old percent goes only after the
  // px value is saved, so a failed write doesn't lose the migrated setting.
  watch(px, (v) => {
    document.documentElement.style.zoom = String(v / DEFAULT_PX)
    document.documentElement.style.setProperty('--zoom', String(v / DEFAULT_PX)) // for sizes in vh
    try {
      localStorage.setItem(STORAGE_KEY, String(v))
      localStorage.removeItem(LEGACY_PERCENT_KEY)
    } catch { /* blocked */ }
  }, { immediate: true })

  function setPx(next) {
    if (Number.isFinite(next)) px.value = clampPx(next)
  }

  return { px, setPx }
})
