import { describe, it, expect, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import AnalyticsView from './AnalyticsView.vue'
import { useMemoriesStore } from '../stores/memories.js'
import { useGraphStore } from '../stores/graph.js'
import { useUiStore } from '../stores/ui.js'

const now = Math.floor(Date.now() / 1000)
const mem = (id, title, layer) => ({ id, title, layer, content: 'c', tags: ['topic:x'], memory_type: 'project', created_at: now, updated_at: now })

function mountView() {
  setActivePinia(createPinia())
  useMemoriesStore().all = [mem('m1', 'Alpha', 'personal'), mem('m2', 'Beta', 'space'), mem('m3', 'Gamma', 'space')]
  useGraphStore().edges = [
    { id: 'e1', source_id: 'm1', target_id: 'm2', relationship: 'sibling', status: 'active' },
    { id: 'e2', source_id: 'm1', target_id: 'm3', relationship: 'sibling', status: 'active' },
  ]
  return mount(AnalyticsView, { global: { stubs: { GrowthChart: true } } })
}

describe('AnalyticsView accessibility (MYND-006)', () => {
  it('hub rows are buttons named by title, layer and connection count', () => {
    const rows = mountView().findAll('button.hubrow')
    expect(rows.map(r => r.attributes('aria-label'))).toEqual([
      'Open Alpha, personal, 2 connections',
      'Open Beta, space, 1 connection',
      'Open Gamma, space, 1 connection',
    ])
    expect(rows[0].attributes('type')).toBe('button')
    expect(rows[0].find('.hubrow__track').attributes('aria-hidden')).toBe('true')
  })

  // The space layer's token is still --hm-workspace.
  it('hub bars have the color of their layer', () => {
    const fills = mountView().findAll('.hubrow__fill').map(f => f.attributes('style').match(/--hm-\w+/)[0])
    expect(fills).toEqual(['--hm-personal', '--hm-workspace', '--hm-workspace'])
  })

  it('opening a hub row selects the memory and shows Memories', async () => {
    const w = mountView()
    await w.find('button.hubrow').trigger('click')
    expect(useMemoriesStore().selected?.id).toBe('m1')
    expect(useUiStore().activeView).toBe('memories')
  })

  it('opening a hub memory hidden by a filter clears the filters', async () => {
    const w = mountView()
    const memories = useMemoriesStore()
    memories.layerFilter = 'space'
    await w.find('button.hubrow').trigger('click')
    expect(memories.selected?.id).toBe('m1')
    expect(memories.layerFilter).toBe('all')
  })

  it('range buttons are a labelled group with aria-pressed', async () => {
    const group = mountView().find('[role="group"][aria-label="Time range"]')
    const state = () => group.findAll('button').map(b => `${b.text()}:${b.attributes('aria-pressed')}`)
    expect(state()).toEqual(['30d:false', '90d:true', 'All:false'])
    await group.findAll('button')[0].trigger('click')
    expect(state()).toEqual(['30d:true', '90d:false', 'All:false'])
  })
})

describe('AnalyticsView growth chart (MYND-012)', () => {
  it('names the range for the growth summary, except All', async () => {
    const w = mountView()
    const label = () => w.findComponent({ name: 'GrowthChart' }).props('rangeLabel')
    const [d30, , all] = w.findAll('.anrange__btn')
    expect(label()).toBe('the last 90 days')
    await d30.trigger('click')
    expect(label()).toBe('the last 30 days')
    await all.trigger('click')
    expect(label()).toBeUndefined()
  })

  it('counts memories added days after the page was opened', async () => {
    vi.useFakeTimers({ toFake: ['Date'] })
    try {
      const w = mountView()
      vi.setSystemTime(Date.now() + 3 * 86400_000)
      useMemoriesStore().all.unshift({ ...mem('m4', 'Later', 'personal'), created_at: Math.floor(Date.now() / 1000) })
      await w.vm.$nextTick()
      expect(w.findComponent({ name: 'GrowthChart' }).props('buckets').at(-1).cum).toBe(4)

      // A full store (the API returns at most 1000) is replaced by a list of the same length.
      vi.setSystemTime(Date.now() + 3 * 86400_000)
      useMemoriesStore().all = useMemoriesStore().all.map(m => ({ ...m, created_at: Math.floor(Date.now() / 1000) }))
      await w.vm.$nextTick()
      expect(w.findComponent({ name: 'GrowthChart' }).props('buckets').at(-1).cum).toBe(4)
    } finally { vi.useRealTimers() }
  })
})
