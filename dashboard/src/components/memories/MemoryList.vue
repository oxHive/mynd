<script setup>
import { useMemoriesStore } from '../../stores/memories.js'
import MemoryCard from './MemoryCard.vue'
import SkeletonCard from '../shared/SkeletonCard.vue'

const memories = useMemoriesStore()
</script>

<template>
  <div class="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-2.5 p-4">
    <template v-if="memories.loading">
      <SkeletonCard v-for="i in 5" :key="i" />
    </template>
    <template v-else>
      <MemoryCard
        v-for="mem in memories.filtered"
        :key="mem.id"
        :mem="mem"
        :selected="memories.selected?.id === mem.id"
        @select="memories.select($event)"
      />
      <div v-if="!memories.filtered.length" class="col-span-full p-6 text-center"
        style="font-size:var(--fs-caption); color:var(--hm-text-secondary)">
        No memories match your filter.
      </div>
    </template>
  </div>
</template>
