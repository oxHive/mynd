import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import './style.css'

const Root = !__HOSTED__ ? App
  : /^\/demo\/embed(\/|$)/.test(location.pathname) ? (await import('./hosted/EmbedApp.vue')).default
    : (await import('./hosted/HostedApp.vue')).default
createApp(Root).use(createPinia()).mount('#app')
