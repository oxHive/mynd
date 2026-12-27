<script setup>
// First screen of the hosted site (MYND-020). Signing in will happen on the OxHive account site, so
// there are no credential fields. Until it and local connect work, only the demo can be chosen (MYND-022).
import { onMounted, ref } from 'vue'
import logoUrl from '../assets/oxhive-logo-navy.png'

defineEmits(['demo'])
const heading = ref(null)
onMounted(() => heading.value.focus()) // also when coming back from the demo
</script>

<template>
  <main class="signin">
    <div class="signin__card">
      <div class="signin__brand">
        <img :src="logoUrl" alt="" />
        <div>
          <div class="signin__eyebrow">OxHive</div>
          <div class="signin__wordmark">Mynd</div>
        </div>
      </div>
      <h1 ref="heading" tabindex="-1">Sign in to Mynd</h1>
      <p>For memories stored with OxHive.</p>
      <button type="button" class="hm-btn hm-btn-default signin__main" disabled>
        Sign in with OxHive <span class="signin__soon">Coming soon</span>
      </button>
      <div class="signin__or">or continue without an account</div>
      <div class="signin__tiles">
        <button type="button" class="signin__tile signin__tile--demo" @click="$emit('demo')">
          <svg class="signin__art" viewBox="0 0 220 104" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
            <path class="art-links" d="M104 52 62 30M104 52 70 80M104 52 146 26M104 52 158 70M146 26 184 44M158 70 184 44" />
            <circle class="art-node art-node--p" cx="104" cy="52" r="11" />
            <circle class="art-node art-node--w" cx="62" cy="30" r="7" />
            <circle class="art-node art-node--p" cx="70" cy="80" r="6" />
            <circle class="art-node art-node--w" cx="146" cy="26" r="8" />
            <circle class="art-node art-node--o" cx="158" cy="70" r="9" />
            <circle class="art-node art-node--w" cx="184" cy="44" r="5" />
          </svg>
          <span class="signin__tiletext">
            <strong>Try the demo<span class="material-symbols-outlined" aria-hidden="true">arrow_forward</span></strong>
            <span class="signin__desc">Explore sample memories. Nothing to install.</span>
          </span>
        </button>
        <button type="button" class="signin__tile" disabled>
          <svg class="signin__art" viewBox="0 0 220 104" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
            <rect class="art-screen" x="62" y="18" width="96" height="62" rx="6" />
            <path class="art-base" d="M48 86h124" />
            <polygon class="art-halo" points="110,27 129.1,38 129.1,60 110,71 90.9,60 90.9,38" />
            <polygon class="art-hex" points="110,34 123,41.5 123,56.5 110,64 97,56.5 97,41.5" />
            <circle class="art-core" cx="110" cy="49" r="4.5" />
          </svg>
          <span class="signin__tiletext">
            <strong>Use local Mynd <span class="signin__soon">Coming soon</span></strong>
            <span class="signin__desc">Connect to Mynd running on this computer.</span>
          </span>
        </button>
      </div>
      <div class="signin__foot">Don't have Mynd yet? <a href="https://github.com/oxHive/mynd#installation" target="_blank" rel="noopener noreferrer">Install it</a></div>
    </div>
  </main>
</template>
