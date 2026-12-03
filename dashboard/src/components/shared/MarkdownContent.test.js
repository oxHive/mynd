import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MarkdownContent from './MarkdownContent.vue'
import { useMemoriesStore } from '../../stores/memories.js'

const ID = 'mem_' + 'a'.repeat(32)

describe('MarkdownContent', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('renders a memory link with a relationship class and no inline style', () => {
    useMemoriesStore().all = [{ id: ID }]
    const w = mount(MarkdownContent, { props: { text: `[up](parent:${ID})` } })
    const a = w.find('a.hm-mem-link')
    expect(a.classes()).toContain('hm-mem-link--parent')
    expect(a.attributes('data-mem-id')).toBe(ID)
    expect(a.attributes('style')).toBeUndefined()
  })

  it('defaults a bare memory link to sibling', () => {
    useMemoriesStore().all = [{ id: ID }]
    const w = mount(MarkdownContent, { props: { text: `[x](${ID})` } })
    expect(w.find('a.hm-mem-link').classes()).toContain('hm-mem-link--sibling')
  })

  // The dashboard's CSP (style-src 'self') would block them anyway. Chrome still logs
  // one violation while DOMPurify parses them, but the style never reaches the page.
  it('strips style attributes from memory content', () => {
    const w = mount(MarkdownContent, { props: { text: '<span style="color:red">x</span>' } })
    expect(w.html()).not.toContain('style=')
    expect(w.text()).toContain('x')
  })

  it('strips style elements from memory content', () => {
    const w = mount(MarkdownContent, { props: { text: 'a <style>body{display:none}</style> b' } })
    expect(w.html()).not.toContain('<style')
    expect(w.text()).toContain('a')
  })
})
