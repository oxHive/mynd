<script setup>
// The hosted site: the sign-in page, and the demo behind it (MYND-020).
import { onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue'
import App from '../App.vue'
import Toast from '../components/shared/Toast.vue'
import { useTagSettingsStore } from '../stores/tagSettings.js'
import { useThemeStore } from '../stores/theme.js'
import { useUiStore } from '../stores/ui.js'
import { forgetLastVisit } from './lastVisit.js'
import DemoBar from './DemoBar.vue'
import SignInPage from './SignInPage.vue'
import './hosted.css'

// Loaded with the sign-in page, so the demo still opens offline or after a new deploy. If this fails, opening the demo tries again.
import('./demoApi.js').catch(() => {})

forgetLastVisit()

const ui = useUiStore()
const theme = useThemeStore()

// The demo is at /demo/, the sign-in page at /. Both are the same page (vite.config.js), so going between them loads nothing.
const isDemo = () => location.pathname.startsWith('/demo')
const demo = ref(isDemo())
const followAddress = () => { demo.value = isDemo() }
const goTo = address => {
  history.pushState(null, '', address)
  followAddress()
}
onMounted(() => window.addEventListener('popstate', followAddress))
onBeforeUnmount(() => window.removeEventListener('popstate', followAddress))

watchEffect(() => { theme.forced = demo.value ? null : 'light' })
// The sign-in page fits a phone. The dashboard doesn't, so there it is laid out as wide as without a viewport tag.
watchEffect(() => {
  document.querySelector('meta[name="viewport"]')?.setAttribute('content', demo.value ? 'width=980' : 'width=device-width, initial-scale=1')
})

// Or the demo asks about unsaved settings when it is opened again. After App is gone: it writes activeView to the address.
const tagSettings = useTagSettingsStore()
watch(demo, open => {
  if (open) return
  tagSettings.discard()
  ui.activeView = 'memories'
  ui.memoriesView = 'graph'
}, { flush: 'post' })

function exit() {
  if (ui.navigationGuard && !ui.navigationGuard()) return
  goTo('/')
}

function reset() {
  history.replaceState({ demoReset: true }, '')
  location.reload()
}
if (history.state?.demoReset) {
  history.replaceState(null, '')
  ui.showToast('Sample data restored')
}

// The landing page's embed shares this storage, and may have saved its own view since this page loaded.
let entered = isDemo()
const enter = () => {
  if (!entered) forgetLastVisit()
  entered = true
  goTo('/demo/#/graph')
}
</script>

<template>
  <App v-if="demo">
    <template #notice><DemoBar @reset="reset" @exit="exit" /></template>
  </App>
  <template v-else>
    <SignInPage @demo="enter" />
    <Toast />
  </template>
</template>
