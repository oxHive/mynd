import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import TagChip from './TagChip.vue'

describe('TagChip remove (MYND-006)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('names the remove button after its tag and emits remove', async () => {
    const w = mount(TagChip, { props: { tag: 'project:mynd', removable: true } })
    const btn = w.find('button')
    expect(btn.attributes('aria-label')).toBe('Remove tag project:mynd')
    expect(btn.attributes('type')).toBe('button')
    await btn.trigger('click')
    expect(w.emitted('remove')).toHaveLength(1)
  })
})
