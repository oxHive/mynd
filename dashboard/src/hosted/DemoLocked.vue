<!-- Around settings that only do something on a machine running Mynd (MYND-020). -->
<template>
  <div class="demonote" role="note">
    <span class="material-symbols-outlined" aria-hidden="true">lock</span>
    <div>
      <strong>Not available in the demo.</strong> These settings need Mynd running on your computer.
      <a href="https://github.com/oxHive/mynd#installation" target="_blank" rel="noopener noreferrer">Install Mynd</a>
    </div>
  </div>
  <fieldset disabled class="demolock"><slot /></fieldset>
</template>
