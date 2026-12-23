import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import './style.css'

const Root = __HOSTED__ ? (await import('./hosted/HostedApp.vue')).default : App
createApp(Root).use(createPinia()).mount('#app')
