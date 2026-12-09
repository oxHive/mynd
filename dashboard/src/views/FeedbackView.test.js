import { describe, it, expect, afterEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import FeedbackView from './FeedbackView.vue'
import { useFeedbackStore } from '../stores/feedback.js'

let w
afterEach(() => w?.unmount())

function mountView() {
  setActivePinia(createPinia())
  return mount(FeedbackView, { attachTo: document.body, global: { stubs: { ConflictCard: true, FeedbackCard: true } } })
}

const tabs = w => w.findAll('[role="tab"]').map(t => [t.attributes('id'), t.attributes('aria-selected'), t.attributes('tabindex'), t.attributes('aria-controls')])

describe('FeedbackView tabs (MYND-006)', () => {
  it('is a labelled tablist with a roving tabindex and a tabpanel', () => {
    w = mountView()
    expect(w.find('[role="tablist"]').attributes('aria-label')).toBe('Feedback sections')
    expect(tabs(w)).toEqual([['fbtab-conflicts', 'true', '0', 'fbpanel'], ['fbtab-feedback', 'false', '-1', 'fbpanel']])
    expect(w.find('#fbpanel').attributes()).toMatchObject({ role: 'tabpanel', 'aria-labelledby': 'fbtab-conflicts' })
  })

  it('Right and Left arrows switch tabs, wrap around, and move focus', async () => {
    w = mountView()
    const fb = useFeedbackStore()
    const press = async (id, key) => { await w.find('#' + id).trigger('keydown', { key }); await flushPromises() }
    await press('fbtab-conflicts', 'ArrowRight')
    expect(fb.activeTab).toBe('feedback')
    expect(document.activeElement.id).toBe('fbtab-feedback')
    expect(w.find('#fbpanel').attributes('aria-labelledby')).toBe('fbtab-feedback')
    await press('fbtab-feedback', 'ArrowRight')
    expect(fb.activeTab).toBe('conflicts')
    await press('fbtab-conflicts', 'ArrowLeft')
    expect(fb.activeTab).toBe('feedback')
    expect(document.activeElement.id).toBe('fbtab-feedback')
  })

  it('leaves modified arrows (Alt+Left is browser Back) alone', async () => {
    w = mountView()
    await w.find('#fbtab-conflicts').trigger('keydown', { key: 'ArrowLeft', altKey: true })
    expect(useFeedbackStore().activeTab).toBe('conflicts')
  })

  it('arrow keys inside the panel do not switch tabs', async () => {
    w = mountView()
    await w.find('#fbpanel').trigger('keydown', { key: 'ArrowRight' })
    expect(useFeedbackStore().activeTab).toBe('conflicts')
  })
})
