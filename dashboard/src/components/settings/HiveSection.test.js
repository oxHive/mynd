import { describe, it, expect, vi, beforeEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { setActivePinia, createPinia } from 'pinia'

const SVG = vi.hoisted(() => '<?xml version="1.0" standalone="yes"?><svg xmlns="http://www.w3.org/2000/svg"></svg>')
vi.mock('../../api/hive.js', () => ({
  getHiveStatus: vi.fn(async () => ({ enabled: true, identity: { name: 'laptop', public_key: 'ab'.repeat(32) } })),
  getTrustedNetworks: vi.fn(async () => ({ trusted: [] })),
  issuePairingCode: vi.fn(async () => ({ code: 'ABCD2345', expires_at: 4102444800, public_key: 'ab'.repeat(32), qr_svg: SVG })),
  setHiveEnabled: vi.fn(), addTrustedNetwork: vi.fn(), revokeDevice: vi.fn(), removeTrustedNetwork: vi.fn(),
}))

import HiveSection from './HiveSection.vue'

describe('HiveSection invite', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('shows the server-rendered pairing QR as an image', async () => {
    const w = mount(HiveSection)
    await flushPromises()
    await w.findAll('button').find(b => b.text().includes('Show pairing code')).trigger('click')
    await flushPromises()
    const img = w.find('img[alt="Pairing QR code"]')
    expect(img.attributes('src')).toBe('data:image/svg+xml,' + encodeURIComponent(SVG))
    expect(w.find('canvas').exists()).toBe(false)
    expect(w.text()).toContain('ABCD2345')
  })
})
