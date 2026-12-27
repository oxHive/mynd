<!-- Brings back the hidden details of the open memory, only in the landing page's embed (MYND-028). -->
<script setup>
defineProps({ title: { type: String, required: true } })
</script>

<template>
  <button type="button" data-testid="show-details" class="peek" aria-expanded="false" title="Show details">
    <span class="material-symbols-outlined" aria-hidden="true">right_panel_open</span>
    <span class="peek__text"><span class="peek__label">Details</span><span class="peek__title">{{ title }}</span></span>
  </button>
</template>
