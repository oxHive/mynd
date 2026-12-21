import { describe, it, expect } from 'vitest'
import { orgInitials, orgActive, orgIdentity } from './org.js'

describe('orgInitials', () => {
  it('takes the first letters of the first two words', () => {
    expect(orgInitials('Northwind Labs')).toBe('NL')
    expect(orgInitials('Kestrel Studio Group')).toBe('KS')
  })
  it('orgInitials handles odd names', () => {
    expect(orgInitials('acme')).toBe('AC')
    expect(orgInitials('  Northwind   Labs ')).toBe('NL')
    expect(orgInitials('株式会社')).toBe('株式')
  })
  it('skips punctuation and keeps accented letters whole', () => {
    expect(orgInitials('Procter & Gamble')).toBe('PG')
    expect(orgInitials('(Acme) Labs')).toBe('AL')
    expect(orgInitials('E\u0301mile')).toBe('E\u0301M')
  })
})

describe('orgActive', () => {
  it('needs configured and enabled, and Wardn not reported down', () => {
    expect(orgActive(null)).toBe(false)
    expect(orgActive({ configured: true, enabled: true })).toBe(true)
    expect(orgActive({ configured: true, enabled: false })).toBe(false)
    expect(orgActive({ configured: true, enabled: true, wardn: { connected: true } })).toBe(true)
    expect(orgActive({ configured: true, enabled: true, wardn: { connected: false } })).toBe(false)
  })
})

describe('orgIdentity', () => {
  const base = { configured: true, enabled: true, name: 'Northwind Labs', account: 'alex@northwind.dev', wardn: { connected: true } }
  it('builds the identity when Wardn is connected', () => {
    expect(orgIdentity(base)).toEqual({ name: 'Northwind Labs', initials: 'NL', account: 'alex@northwind.dev' })
    expect(orgIdentity({ ...base, name: ' Northwind Labs ' }).name).toBe('Northwind Labs')
  })
  it('is null without the #227 fields or when Wardn is down', () => {
    expect(orgIdentity({ configured: true, enabled: true })).toBeNull()
    expect(orgIdentity({ ...base, wardn: { connected: false } })).toBeNull()
    expect(orgIdentity({ ...base, account: '' })).toBeNull()
  })
})
