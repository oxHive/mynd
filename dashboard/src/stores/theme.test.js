import { expect, it } from 'vitest'
import { nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { useThemeStore } from './theme.js'

window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

it('a forced theme shows without being saved (MYND-021, MYND-028)', async () => {
  setActivePinia(createPinia())
  const theme = useThemeStore()
  const shown = () => document.documentElement.getAttribute('data-theme')
  theme.setMode('dark')
  theme.forced = 'light'
  await nextTick()
  expect(shown()).toBe('light')
  expect(theme.mode).toBe('dark')
  expect(localStorage.getItem('mynd.theme')).toBe('dark')
  theme.forced = null
  await nextTick()
  expect(shown()).toBe('dark')
})
