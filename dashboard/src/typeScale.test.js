// @vitest-environment node
// MYND-009: every text size is one of nine named steps; icons stay in px.
// Reads the source files directly, like theme.contrast.test.js.
import { describe, it, expect } from 'vitest'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const SRC = fileURLToPath(new URL('./', import.meta.url))
// In px, not rem: the layout, the canvas labels and the Base font size zoom
// (MYND-017) are all px, so text must not follow the browser's font setting.
const STEPS = {
  micro: '11px',
  caption: '12px',
  ui: '13px',
  body: '14px',
  lead: '16px',
  title: '18px',
  heading: '20px',
  display: '24px',
  stat: '36px',
}
// The whole source tree is on the scale.
const AREAS = ['.']

function files(area) {
  const p = SRC + area
  if (!statSync(p).isDirectory()) return [p]
  return readdirSync(p, { recursive: true })
    .map(f => `${p}/${f}`)
    .filter(f => /\.(vue|js|css)$/.test(f) && !f.endsWith('.test.js'))
}

const read = path => readFileSync(SRC + path, 'utf8')
// Files (relative to src) whose text matches `test`.
const filesWhere = test => files('.').filter(f => test(readFileSync(f, 'utf8'))).map(f => f.slice(SRC.length))

// Off-scale: a text-[Npx] class (icons end in `!` or sit in a
// `material-symbols-outlined]:` variant), a px font-size whose CSS rule isn't
// a material-symbols one, or a retired --hm-text-* size.
function offScale(area) {
  const hits = []
  for (const file of files(area)) {
    const src = readFileSync(file, 'utf8')
    const report = (i, what) => {
      const line = src.slice(0, i).split('\n').length
      hits.push(`${file.slice(SRC.length)}:${line}: ${what}`)
    }
    for (const m of src.matchAll(/text-\[[0-9.]+px\](?!!)/g)) {
      if (!src.slice(Math.max(0, m.index - 30), m.index).endsWith('material-symbols-outlined]:')) report(m.index, m[0])
    }
    // Up to the declaration's end, so `font-size:${a ? '12px' : '10px'}` counts too.
    for (const m of src.matchAll(/font-size:[^;"\n]*?[0-9.]+px/g)) {
      const brace = src.lastIndexOf('{', m.index)
      const ruleLine = src.slice(src.lastIndexOf('\n', brace) + 1, brace)
      // A `{{` mustache is template, not a CSS rule, so it never exempts a size.
      const iconRule = src[brace - 1] !== '{' && ruleLine.includes('material-symbols-outlined')
      if (!iconRule) report(m.index, m[0])
    }
    for (const m of src.matchAll(/--hm-text-(xs|sm|base|md|lg|xl)\b/g)) report(m.index, m[0])
  }
  return hits
}

describe('type scale (MYND-009)', () => {
  it('defines the nine steps and maps them for Tailwind', () => {
    const css = read('style.css')
    for (const [step, value] of Object.entries(STEPS)) {
      expect(css).toContain(`--fs-${step}: ${value};`)
      expect(css).toContain(`--text-${step}: var(--fs-${step});`)
    }
  })

  it('body text uses the body step', () => {
    expect(read('style.css')).toMatch(/body\s*\{[^}]*font-size:\s*var\(--fs-body\)/)
  })

  it('nothing uses the retired --hm-text sizes', () => {
    expect(filesWhere(s => /--hm-text-(xs|sm|base|md|lg|xl)\b/.test(s))).toEqual([])
  })

  it('no mono stack lists JetBrains Mono', () => {
    expect(filesWhere(s => s.includes('JetBrains'))).toEqual([])
  })

  it('canvas labels use 11px Hanken Grotesk', () => {
    const canvas = read('components/graph/GraphCanvas.vue')
    expect(canvas).toContain(`'11px "Hanken Grotesk", sans-serif'`)
    expect(canvas).toContain('const screenPx = 11')
    expect(canvas).toContain('`bold ${worldPx}px "Hanken Grotesk", sans-serif`')
    expect(canvas).not.toContain('10px "Hanken')
  })

  it.each(AREAS)('%s has no text size off the scale', area => {
    expect(offScale(area)).toEqual([])
  })
})
