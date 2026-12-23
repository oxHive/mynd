import { expect, it } from 'vitest'
import { nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { useThemeStore } from './theme.js'

window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

it('forceLight shows light without saving it (MYND-021)', async () => {
  setActivePinia(createPinia())
  const theme = useThemeStore()
  const shown = () => document.documentElement.getAttribute('data-theme')
  theme.setMode('dark')
  theme.forceLight = true
  await nextTick()
  expect(shown()).toBe('light')
  expect(theme.mode).toBe('dark')
  expect(localStorage.getItem('mynd.theme')).toBe('dark')
  theme.forceLight = false
  await nextTick()
  expect(shown()).toBe('dark')
})
