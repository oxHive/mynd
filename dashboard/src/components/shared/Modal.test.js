import { describe, it, expect, afterEach } from 'vitest'
import { mount, enableAutoUnmount } from '@vue/test-utils'
import { nextTick } from 'vue'
import Modal from './Modal.vue'

enableAutoUnmount(afterEach)

function open(props = {}, slot = '<button>a</button>') {
  mount(Modal, { props: { label: 'M', ...props }, slots: { default: slot }, attachTo: document.body })
  return document.body.querySelector('[role="dialog"]')
}

describe('Modal', () => {
  it('tall fills the window without viewport units', () => {
    expect([...open({ tall: true }).classList]).toEqual(expect.arrayContaining(['flex', 'flex-col', 'p-7', 'h-[min(960px,calc(100%-64px))]']))
    expect(open({ tall: true }).classList).not.toContain('p-6')
  })

  it('is as tall as its content by default', () => {
    const dialog = open()
    expect(dialog.classList).toContain('p-6')
    expect(dialog.className).not.toMatch(/(^| )h-\[/)
  })

  // Base font size is a zoom on <html>, which multiplies vw.
  it('is never wider than the window at any base font size', () => {
    expect(open().classList).toContain('max-w-[calc(100%-40px)]')
  })

  it('Shift+Tab from a focused title goes to the last control', async () => {
    const dialog = open({}, '<h3 tabindex="-1" autofocus>T</h3><button>a</button><button>b</button>')
    await nextTick()
    await nextTick()
    expect(document.activeElement.tagName).toBe('H3')
    const e = new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, cancelable: true })
    window.dispatchEvent(e)
    expect(document.activeElement).toBe(dialog.querySelectorAll('button')[1])
    expect(e.defaultPrevented).toBe(true)
  })
})
