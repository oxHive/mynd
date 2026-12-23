<script setup>
// Above every view of the demo (MYND-020).
defineEmits(['reset', 'exit'])
</script>

<template>
  <section class="demobar" aria-label="About this demo">
    <span class="material-symbols-outlined" aria-hidden="true">science</span>
    <span class="demobar__text"><strong>You're trying a demo.</strong> The memories are samples. Your changes stay in this page and are gone when you reload.</span>
    <span class="demobar__actions">
      <button type="button" class="hm-btn hm-btn-ghost hm-btn-sm" @click="$emit('exit')">Exit demo</button>
      <button type="button" class="hm-btn hm-btn-default hm-btn-sm" @click="$emit('reset')">Reset demo</button>
      <a class="hm-btn hm-btn-primary hm-btn-sm" href="https://github.com/oxHive/mynd#installation" target="_blank" rel="noopener noreferrer">Install Mynd<span class="material-symbols-outlined text-[15px]!" aria-hidden="true">open_in_new</span></a>
    </span>
  </section>
</template>
