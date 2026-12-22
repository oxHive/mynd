// @vitest-environment node
// MYND-003: theme tokens must meet WCAG contrast in both themes. Reads
// style.css directly (a ?raw import may be stubbed by Vitest's CSS handling).
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { parse } from 'vue/compiler-sfc'

// Hex tokens per theme, names without "--". Dark starts from light, as in the
// browser, since :root[data-theme="dark"] only overrides. `odd` lists tokens
// declared with any other value, so a check never silently reads a fallback.
// An alias of a design system token (`ds`, name to hex) counts as its hex.
function themeTokens(source, ds = {}) {
  const own = { ':root': {}, ':root[data-theme="dark"]': {} }
  const odd = new Set()
  const text = source.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, selectors, body] of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    for (const sel of selectors.split(',').map(s => s.trim())) {
      if (!own[sel]) continue
      for (const [, name, raw] of body.matchAll(/--([\w-]+)\s*:\s*([^;]+)(?:;|$)/g)) {
        const value = raw.trim().toLowerCase()
        const v = ds[value.match(/^var\(--([\w-]+)\)$/)?.[1]] ?? value
        if (/^#[0-9a-f]{6}$/.test(v)) own[sel][name] = v
        else odd.add(name)
      }
    }
  }
  const light = own[':root']
  return { light, dark: { ...light, ...own[':root[data-theme="dark"]'] }, odd: [...odd] }
}

// WCAG 2.x contrast ratio of two #rrggbb colors.
function contrast(a, b) {
  const lum = hex => {
    const [r, g, bl] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl
  }
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

// color-mix(in srgb, a share, b) of two #rrggbb colors.
const mix = (a, b, share) => '#' + [1, 3, 5]
  .map(i => Math.round(parseInt(a.slice(i, i + 2), 16) * share + parseInt(b.slice(i, i + 2), 16) * (1 - share)))
  .map(c => c.toString(16).padStart(2, '0')).join('')

const css = readFileSync(new URL('./style.css', import.meta.url), 'utf8')
const dsCss = readFileSync(new URL('./oxhive-tokens.css', import.meta.url), 'utf8')
const DS = Object.fromEntries([...dsCss.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/g)].map(m => [m[1], m[2]]))
const { light, dark, odd } = themeTokens(css, DS)
const themes = { light, dark }
const TEXT_SURFACES = ['bg', 'panel', 'card', 'card-hover', 'chip', 'field']
// --chip fills hovers, segmented controls, code snippets and some cards; fields on it are guarded below.
const INPUT_SURFACES = TEXT_SURFACES.filter(s => s !== 'chip')

describe('theme tokens (MYND-003)', () => {
  it('reads both themes from style.css', () => {
    expect(light.card).toBe('#ffffff')
    expect(dark.card).toBe('#151d20')
  })
  it('declares every checked token as #rrggbb', () => {
    expect([...TEXT_SURFACES, 'fg-faint', 'workspace', 'workspace-soft', 'ok', 'field-line'].filter(n => odd.includes(n))).toEqual([])
  })
  it('falls back to light for tokens the dark block omits, and ignores comments and non-hex values', () => {
    const t = themeTokens(':root { --a: #111111; --b: #222222; --c: rgba(0,0,0,.4); /* --d: #444444; */ } :root[data-theme="dark"] { --a: #333333; }')
    expect(t.light).toEqual({ a: '#111111', b: '#222222' })
    expect(t.dark).toEqual({ a: '#333333', b: '#222222' })
    expect(t.odd).toEqual(['c'])
    expect(themeTokens(':root[data-theme="dark"] { --a: #333 } :root { --b: #444444 }').odd).toEqual(['a'])
  })
  it('uses the MYND-003 values', () => {
    expect(light).toMatchObject({ 'fg-faint': '#5f6a70', workspace: '#44704f', ok: '#44704f', 'field-line': '#717c82' })
    expect(dark).toMatchObject({ 'fg-faint': '#838e93', 'field-line': '#5f6e74' })
  })
  it('computes WCAG ratios', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5)
    expect(contrast('#ffffff', '#ffffff')).toBeCloseTo(1, 5)
    expect(contrast('#5f6a70', '#f0f4f7')).toBeCloseTo(5.02, 2)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --fg-faint is at least 4.5:1 on every text surface`, () => {
      expect(TEXT_SURFACES.filter(s => contrast(t['fg-faint'], t[s]) < 4.5)).toEqual([])
    })
    it(`${name}: --workspace text is at least 4.5:1 on --workspace-soft and --card`, () => {
      expect(['workspace-soft', 'card'].filter(s => contrast(t.workspace, t[s]) < 4.5)).toEqual([])
    })
    it(`${name}: --ok equals --workspace`, () => {
      expect(t.ok).toBe(t.workspace)
    })
    it(`${name}: --field-line is at least 3:1 on every surface an input sits on`, () => {
      expect(INPUT_SURFACES.filter(s => contrast(t['field-line'], t[s]) < 3)).toEqual([])
    })
  }
})

// The resting --field-line is close to --accent (1.51:1 light, 1.98:1 dark), so
// a focus cue that only recolors the border is too faint. A solid 1px accent
// ring outside the border marks focus on the surface around the input.
const FOCUS_RING = '0 0 0 1px var(--accent), 0 0 0 4px var(--accent-ring)'

function ruleBody(source, selector) {
  const text = source.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, selectors, body] of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (selectors.split(',').map(s => s.trim()).includes(selector)) return body
  }
}

const templates = import.meta.glob('/src/**/*.vue', { query: '?raw', import: 'default', eager: true })

// Fields (input, textarea, select, or a field-bordered element) that draw a border on a --chip
// fill: a static bg-chip class (plain, dark: or breakpoint variant), or a background style using
// --chip or its aliases, on the element or an ancestor, unless a nearer ancestor repaints with an
// input surface. "tag:line" each.
// shortcut: reads static class and style only; misses :class/:style bindings, class strings in
// JS, scoped <style> rules and fields inside child components. Parse those if a field lands there.
const ELEMENT = 1, ATTRIBUTE = 6 // vue/compiler-sfc doesn't export NodeTypes
// Each token plus every token style.css sets to var(--token), e.g. --chip's --hm-bg-elevated, --hm-mono-bg.
const withAliases = names => names.flatMap(n => [n, ...[...css.matchAll(new RegExp(`--([\\w-]+)\\s*:\\s*var\\(--${n}\\)`, 'g'))].map(m => m[1])])
// Hover/focus/state variants are not a resting fill, so only dark: and breakpoints count.
const fillTest = (names, alpha) => {
  const n = `(?:${withAliases(names).join('|')})`
  const cls = new RegExp(`^(?:(?:dark|rail|sm|md|lg|xl|2xl):)*!?bg-(?:${n}|\\(--${n}\\)|\\[var\\(--${n}\\)\\])${alpha ? '(?:/\\d+)?' : ''}!?$`)
  const style = new RegExp(`(?:^|;)\\s*background(?:-color)?\\s*:[^;]*var\\(--${n}\\s*[,)]`)
  return (classes, styleAttr) => classes.some(c => cls.test(c)) || style.test(styleAttr)
}
const onChipFill = fillTest(['chip'], true)
const onInputSurface = fillTest(INPUT_SURFACES, false)
const NO_BORDER = /(?:^|;)\s*border\s*:\s*(?:none|0[a-z]*)\s*(?:;|$)/
const NOT_TEXT = ['checkbox', 'radio', 'hidden', 'range', 'color', 'file', 'button', 'submit', 'reset', 'image']
const staticAttr = (el, name) => el.props.find(p => p.type === ATTRIBUTE && p.name === name)?.value?.content ?? ''
function fieldsOnChip(source) {
  const out = []
  const walk = (node, onChip) => {
    for (const el of node.children ?? []) {
      if (el.type !== ELEMENT) continue
      const cls = staticAttr(el, 'class').split(/\s+/)
      const style = staticAttr(el, 'style')
      const chip = onChipFill(cls, style) || (onChip && !onInputSurface(cls, style))
      const field = ((['input', 'textarea', 'select'].includes(el.tag) && !NOT_TEXT.includes(staticAttr(el, 'type'))) ||
        cls.includes('hm-input') || cls.includes('border-field-line')) &&
        !NO_BORDER.test(style) && !cls.includes('border-0') && !cls.includes('border-none')
      if (chip && field) out.push(`${el.tag}:${el.loc.start.line}`)
      walk(el, chip)
    }
  }
  const ast = parse(source).descriptor.template?.ast
  if (ast) walk(ast, false)
  return out
}

describe('no input on a --chip fill', () => {
  it('finds fields on a chip fill, not on a hover-only one', () => {
    expect(fieldsOnChip('<template><div class="rounded bg-chip"><span><input class="hm-input"></span></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><div style="background: var(--chip)"><textarea /></div></template>')).toEqual(['textarea:1'])
    expect(fieldsOnChip('<template><div class="hover:bg-chip"><input></div><div class="bg-chip"><button>x</button></div></template>')).toEqual([])
  })
  it('sees the --chip aliases and skips fields that draw no border', () => {
    expect(fieldsOnChip('<template><div style="background:var(--hm-bg-elevated)"><input class="hm-input"></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><textarea class="hm-input" style="background:var(--hm-mono-bg)"></textarea></template>')).toEqual(['textarea:1'])
    expect(fieldsOnChip('<template><div class="bg-chip"><input class="hm-input" style="height:16px; border:none"></div></template>')).toEqual([])
  })
  it('reads border and fill declarations, not substrings', () => {
    expect(fieldsOnChip('<template><div class="bg-chip"><input class="hm-input" style="border:0.5px solid var(--line)"></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><div class="bg-chip"><input class="hm-input" style="--ring-border: 0"></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><div class="bg-chip"><input class="hm-input" style="border:0px"></div></template>')).toEqual([])
    expect(fieldsOnChip('<template><div style="border:1px solid var(--chip)"><input class="hm-input"></div></template>')).toEqual([])
    expect(fieldsOnChip('<template><div style="background:var(--chip, #fff)"><input class="hm-input"></div></template>')).toEqual(['input:1'])
  })
  it('counts dark:, breakpoint and alpha chip classes, and stops at a repainted surface', () => {
    for (const c of ['dark:bg-chip', 'bg-chip/80', 'bg-chip!', 'bg-(--hm-bg-elevated)', 'bg-[var(--chip)]']) {
      expect(fieldsOnChip(`<template><div class="${c}"><input class="hm-input"></div></template>`)).toEqual(['input:1'])
    }
    expect(fieldsOnChip('<template><div class="bg-chip"><div class="bg-card"><input class="hm-input"></div></div></template>')).toEqual([])
    expect(fieldsOnChip('<template><div class="bg-chip"><div class="bg-card/50"><input class="hm-input"></div></div></template>')).toEqual(['input:1'])
  })
  it('skips inputs that are not text fields or draw no border', () => {
    expect(fieldsOnChip('<template><div class="bg-chip"><input type="radio" class="sr-only"><input class="border-0"></div></template>')).toEqual([])
  })
  // The raw-content editor's own fill is the mono background (--chip): in dark its border is 2.92:1
  // against that fill but 3.59:1 against the page around it (3.68:1 and 3.87:1 in light), so the field stays visible.
  it('no template puts a field on a chip fill (its border is under 3:1 there), except the raw editor', () => {
    expect(Object.entries(templates).flatMap(([f, s]) => fieldsOnChip(s).map(x => `${f} ${x.replace(/:\d+$/, '')}`)))
      .toEqual(['/src/components/memories/MemoryDetail.vue textarea'])
  })
})

// A text field's edge (#211): its own full border or, when it draws none, the nearest wrapper's.
// Side borders (border-x, border-b) are dividers. Tokens come from .hm-input (--field-line), border
// color classes (static or string literals in :class) and var() in border declarations of the style
// attribute or of scoped single-class rules. '?' marks a full border that names no token.
// shortcut: misses classes held in script variables (ConfigRows.vue's `cell`), fields inside child
// components and compound scoped selectors; e2e/field-edge-contrast.spec.js checks the fixed fields' render.
const DIRECTIVE = 7
const THEME_COLOR = Object.fromEntries([...css.matchAll(/--color-([\w-]+)\s*:\s*var\(--([\w-]+)\)/g)].map(m => [m[1], m[2]]))
const FULL_BORDER = /^border(?:-\d+|-\[[\d.]+px\])?$/
const BORDER_COLOR = /^(?:(?:dark|rail|sm|md|lg|xl|2xl):)*!?border-([\w-]+?)!?$/
const BORDER_DECL = /(?:^|;)\s*border(?:-(?:top|right|bottom|left))?(?:-color)?\s*:([^;]*)/g
const SHORTHAND = /(?:^|;)\s*border\s*:/
// An arbitrary border color class (border-(--x), border-[#ddd]); border-[0.5px] is a width.
const ARBITRARY_BORDER = /^(?:(?:dark|rail|sm|md|lg|xl|2xl):)*!?border-(?:\(|\[(?![\d.]+px\]))/
// A border value minus its var() tokens, widths and styles: anything left is a color the guard can't read.
const unreadColor = v => /\S/.test(v.replace(/var\([^)]*\)\)?|!important|[\d.]+[a-z%]*|\b(?:none|hidden|solid|dashed|dotted|double|transparent)\b/g, ''))
// Every rule for a selector, where ruleBody returns only the first.
const ruleBodies = (source, selector) => [...source.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .filter(([, s]) => s.split(',').map(x => x.trim()).includes(selector)).map(m => m[2])
function fieldEdges(source) {
  const { descriptor } = parse(source)
  const scoped = descriptor.styles.map(s => s.content).join('\n')
  const classesOf = el => el.props.flatMap(p =>
    p.type === ATTRIBUTE && p.name === 'class' ? (p.value?.content ?? '').split(/\s+/)
      : p.type === DIRECTIVE && p.name === 'bind' && p.arg?.content === 'class'
        ? [...p.exp.content.matchAll(/'([^']*)'|"([^"]*)"|`([^`]*)`/g)].flatMap(m => (m[1] ?? m[2] ?? m[3]).split(/\s+/))
        : []).filter(Boolean)
  // The element's edge tokens, or null when it draws no full border.
  const edgeOf = el => {
    const cls = classesOf(el)
    // Static classes only for "no border": a :class 'border-0' is one state, and the others may draw an edge.
    const own = staticAttr(el, 'class').split(/\s+/).filter(Boolean)
    const style = staticAttr(el, 'style')
    const rules = own.flatMap(c => ruleBodies(scoped, `.${c}`))
    if ([style, ...rules].some(d => NO_BORDER.test(d)) || own.includes('border-0') || own.includes('border-none')) return null
    if (!cls.includes('hm-input') && !cls.some(c => FULL_BORDER.test(c)) && ![style, ...rules].some(d => SHORTHAND.test(d))) return null
    const declared = [style, ...rules].flatMap(d => [...d.matchAll(BORDER_DECL)].map(m => m[1]))
    const tokens = [
      ...(cls.includes('hm-input') ? ['field-line'] : []),
      ...cls.flatMap(c => THEME_COLOR[c.match(BORDER_COLOR)?.[1]] ?? []),
      ...declared.flatMap(v => [...v.matchAll(/var\(--([\w-]+)/g)].map(m => m[1])),
    ]
    // An unreadable color fails even beside a token: it may override .hm-input's --field-line.
    if (declared.some(unreadColor) || cls.some(c => ARBITRARY_BORDER.test(c))) tokens.push('?')
    return tokens.length || declared.some(v => /\btransparent\b/.test(v)) ? tokens : ['?']
  }
  const out = []
  const walk = (node, ancestors) => {
    for (const el of node.children ?? []) {
      if (el.type !== ELEMENT) continue
      if (['input', 'textarea', 'select'].includes(el.tag) && !NOT_TEXT.includes(staticAttr(el, 'type'))) {
        for (const a of [el, ...ancestors]) {
          const tokens = edgeOf(a)
          if (tokens) { out.push({ at: `${a.tag}:${a.loc.start.line}`, tokens }); break }
        }
      }
      walk(el, [el, ...ancestors])
    }
  }
  if (descriptor.template?.ast) walk(descriptor.template.ast, [])
  return out
}
// A token's hex in a theme, following var() aliases in style.css (--hm-border-subtle → --line).
const ALIAS = Object.fromEntries([...css.matchAll(/--([\w-]+)\s*:\s*var\(--([\w-]+)\)\s*;/g)].map(m => [m[1], m[2]]))
const tokenHex = (t, name) => t[name] ?? (ALIAS[name] && tokenHex(t, ALIAS[name]))

describe('field edges (#211)', () => {
  it('takes the edge from the field or, when it draws none, the nearest wrapper with a full border', () => {
    expect(fieldEdges('<template><input class="hm-input"></template>')).toEqual([{ at: 'input:1', tokens: ['field-line'] }])
    expect(fieldEdges('<template><div class="border border-dashed border-line-strong"><input class="border-0"></div></template>')).toEqual([{ at: 'div:1', tokens: ['line-strong'] }])
    expect(fieldEdges('<template><span style="border:0.5px solid var(--hm-border-default)"><input class="hm-input" style="border:none"></span></template>')).toEqual([{ at: 'span:1', tokens: ['hm-border-default'] }])
  })
  it('skips side borders, which are dividers, and inputs that are not text fields', () => {
    expect(fieldEdges('<template><div class="border border-field-line"><label class="border-x border-line"><input></label></div></template>')).toEqual([{ at: 'div:1', tokens: ['field-line'] }])
    expect(fieldEdges('<template><div class="border border-line"><input type="checkbox"></div></template>')).toEqual([])
  })
  it('reads string literals in :class and scoped single-class rules', () => {
    expect(fieldEdges(`<template><div class="border" :class="bad ? 'border-danger' : 'border-field-line'"><input class="border-0"></div></template>`)).toEqual([{ at: 'div:1', tokens: ['danger', 'field-line'] }])
    expect(fieldEdges('<template><label class="s"><input></label></template><style scoped>.s { border: 0.5px solid var(--hm-border-subtle); }</style>')).toEqual([{ at: 'label:1', tokens: ['hm-border-subtle'] }])
  })
  it('keeps a :class border-0 state from hiding the others, and reads every scoped rule, border: none included', () => {
    expect(fieldEdges(`<template><input class="border" :class="flat ? 'border-0' : 'border-line'"></template>`)).toEqual([{ at: 'input:1', tokens: ['line'] }])
    expect(fieldEdges('<template><div class="border border-field-line"><input class="b"></div></template><style scoped>.b { border: none; }</style>')).toEqual([{ at: 'div:1', tokens: ['field-line'] }])
    expect(fieldEdges('<template><input class="hm-input f"></template><style scoped>.f { color: red; } .f { border-color: var(--line); }</style>')).toEqual([{ at: 'input:1', tokens: ['field-line', 'line'] }])
  })
  it('reads a transparent border as no edge, and a border with no token as unresolved', () => {
    expect(fieldEdges('<template><input class="t"></template><style scoped>.t { border: 0.5px solid transparent; }</style>')).toEqual([{ at: 'input:1', tokens: [] }])
    expect(fieldEdges('<template><div class="border"><input></div></template>')).toEqual([{ at: 'div:1', tokens: ['?'] }])
  })
  it('reads a literal or arbitrary border color as unresolved, even on an .hm-input', () => {
    for (const el of ['<input class="hm-input" style="border-color:#e5e5e5">', '<input class="hm-input" style="border:1px solid rgba(0,0,0,.1)">',
      '<input class="hm-input border-(--line)">', '<input class="hm-input border-[#ddd]">']) {
      expect(fieldEdges(`<template>${el}</template>`), el).toEqual([{ at: 'input:1', tokens: ['field-line', '?'] }])
    }
    expect(fieldEdges('<template><input class="hm-input border-[0.5px]" style="border-bottom:1px solid var(--line) !important"></template>')).toEqual([{ at: 'input:1', tokens: ['field-line', 'line'] }])
  })
  it('resolves aliases to the theme hex', () => {
    expect(tokenHex(light, 'hm-border-subtle')).toBe(light.line)
    expect(tokenHex(light, 'nope')).toBeUndefined()
  })
  it('every text field edge is at least 3:1 on every surface an input sits on, in both themes', () => {
    const low = Object.entries(templates).flatMap(([f, s]) => fieldEdges(s).flatMap(({ at, tokens }) =>
      tokens.filter(tk => Object.values(themes).some(t => { const h = tokenHex(t, tk); return !h || INPUT_SURFACES.some(x => contrast(h, t[x]) < 3) }))
        .map(tk => `${f} ${at.replace(/:\d+$/, '')} --${tk}`)))
    expect(low.sort()).toEqual([])
  })
})

describe('input focus ring', () => {
  it('.hm-input:focus draws a solid 1px accent ring inside the glow', () => {
    expect(ruleBody(css, '.hm-input:focus')).toMatch(/box-shadow:\s*0 0 0 1px var\(--accent\), 0 0 0 4px var\(--accent-ring\);/)
  })
  // Input fields only: an element's own focus/focus-within glow. A peer-focus
  // glow (Switch) sits on a track that turns accent when on, so it needs a
  // different cue.
  it('every input focus glow in a template includes the solid ring', () => {
    const glows = Object.entries(templates).flatMap(([f, s]) =>
      [...s.matchAll(/(?<![\w-])focus(?:-within)?:shadow-\[([^\]]*--accent-ring[^\]]*)\]/g)].map(m => `${f}: ${m[1]}`))
    expect(glows.length).toBeGreaterThan(0)
    expect(glows.filter(g => !g.endsWith(': ' + FOCUS_RING.replaceAll(', ', ',').replaceAll(' ', '_')))).toEqual([])
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: the accent ring is at least 3:1 on every surface an input sits on`, () => {
      expect(TEXT_SURFACES.filter(s => contrast(t.accent, t[s]) < 3)).toEqual([])
    })
  }
})

describe('text on colored fills (MYND-004)', () => {
  it('declares every checked token as #rrggbb', () => {
    expect(['on-fill', 'danger', 'personal', 'personal-soft', 'workspace', 'org', 'fg-strong', 'accent', 'accent-fg'].filter(n => odd.includes(n))).toEqual([])
  })
  it('uses the MYND-004 values', () => {
    expect(light['on-fill']).toBe('#ffffff')
    expect(dark['on-fill']).toBe('#0b0f10')
  })
  it('maps --on-fill in the Tailwind @theme block', () => {
    // Up to the first nested block (@keyframes), which comes after the color mappings.
    const theme = css.replace(/\/\*[\s\S]*?\*\//g, '').match(/@theme\s*\{([^}]*)/)[1]
    expect(theme).toMatch(/--color-on-fill:\s*var\(--on-fill\);/)
  })
  it('maps --org in the Tailwind @theme block', () => {
    const theme = css.replace(/\/\*[\s\S]*?\*\//g, '').match(/@theme\s*\{([^}]*)/)[1]
    expect(theme).toMatch(/--color-org:\s*var\(--org\);/)
  })
  it('.hm-btn-danger text is --on-fill', () => {
    expect(ruleBody(css, '.hm-btn-danger')).toMatch(/color:\s*var\(--on-fill\);/)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --on-fill is at least 4.5:1 on --danger`, () => {
      expect(contrast(t['on-fill'], t.danger)).toBeGreaterThanOrEqual(4.5)
    })
    // Active filter chips are solid fills (#190); the no-layer chip is white on
    // --fg-strong in light and --accent-fg on --accent in dark. Last pair: inactive.
    it(`${name}: filter chip text is at least 4.5:1 on its fill`, () => {
      const plain = name === 'light' ? ['#ffffff', t['fg-strong']] : [t['accent-fg'], t.accent]
      const pairs = [...['personal', 'workspace', 'org'].map(l => [t['on-fill'], t[l]]), plain, [t['fg-muted'], t.panel]]
      expect(pairs.filter(([f, b]) => contrast(f, b) < 4.5)).toEqual([])
    })
    // Layer badges (LayerBadge.vue) are a soft fill with colored text.
    it(`${name}: layer badge text is at least 4.5:1 on its soft fill`, () => {
      expect(['personal', 'workspace', 'org'].filter(l => contrast(t[l], t[`${l}-soft`]) < 4.5)).toEqual([])
    })
    // The selected memory card's layer edge (non-text) on the surfaces it sits on.
    it(`${name}: layer edges are at least 3:1 on --card and --chip`, () => {
      expect(['personal', 'workspace', 'org'].flatMap(l => ['card', 'chip'].map(s => [l, s]))
        .filter(([l, s]) => contrast(t[l], t[s]) < 3)).toEqual([])
    })
  }
})

// #154: --fg-faint is below 4.5:1 on tinted fills (4.31:1 on --personal-soft in
// both themes), so faint text stays on TEXT_SURFACES. --fg-muted is the floor on tints.
const SOFT_SURFACES = ['personal-soft', 'workspace-soft', 'org-soft', 'gold-soft', 'danger-soft']
// Follows var() aliases (hm-bg-elevated -> chip); a token with a value is itself.
const surfaceOf = name => {
  if (light[name]) return name
  const alias = css.match(new RegExp(`--${name}:\\s*var\\(--([\\w-]+)\\)`))?.[1]
  return alias ? surfaceOf(alias) : name
}
const memoryCard = templates['/src/components/memories/MemoryCard.vue']
// The <style> block alone: on the whole file the first rule's selector swallows the template.
const cardStyle = memoryCard.split(/<style[^>]*>/)[1]

describe('text on tinted backgrounds (#154)', () => {
  it('declares every checked token as #rrggbb', () => {
    expect([...SOFT_SURFACES, 'fg-muted'].filter(n => odd.includes(n))).toEqual([])
  })
  // The card carries the faint date, so each of its states sits on a text surface.
  it('every MemoryCard background is a surface faint text passes on', () => {
    const bgs = [...memoryCard.matchAll(/background(?:-color)?:\s*var\(--([\w-]+)/g)].map(m => surfaceOf(m[1]))
    expect(bgs.length).toBeGreaterThan(0)
    expect(bgs.filter(s => !TEXT_SURFACES.includes(s))).toEqual([])
  })
  // A border, not an inset shadow: forced-colors mode drops box-shadows.
  it('a selected MemoryCard shows its layer as a 3px left border with the small shadow, as in the design', () => {
    expect(ruleBody(cardStyle, '.memory-card')).toMatch(/border-left:\s*3px solid transparent;/)
    expect(['personal', 'workspace', 'org'].filter(l => {
      const body = ruleBody(cardStyle, `.memory-card--selected-${l}`) ?? ''
      return !body.includes(`border-left-color: var(--hm-${l});`) || !/box-shadow:\s*var\(--shadow-sm\);/.test(body)
    })).toEqual([])
  })
  // The handoff keeps the edge on hover (hover:border-l-personal): hover recolors the other sides only.
  it('hovering or focusing a MemoryCard keeps its left edge', () => {
    expect(ruleBody(cardStyle, '.memory-card:hover')).not.toMatch(/border(-left)?(-color)?:/)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --fg-muted is at least 4.5:1 on every soft surface`, () => {
      expect(SOFT_SURFACES.filter(s => contrast(t['fg-muted'], t[s]) < 4.5)).toEqual([])
    })
  }
})

describe('org layer tokens (MYND-014)', () => {
  it('declares --org and --org-soft as #rrggbb', () => {
    expect(['org', 'org-soft'].filter(n => odd.includes(n))).toEqual([])
  })
  it('uses the MYND-014 values', () => {
    expect(light).toMatchObject({ org: '#6b5a8e', 'org-soft': '#ebe6f3' })
    expect(dark).toMatchObject({ org: '#a796c9', 'org-soft': '#2a2438' })
  })
})

// MYND-008: a value the design system has is an alias here, never a second copy.
// --on-fill is plain white text on dark fills, not a surface, so it stays a literal.
describe('design system tokens (MYND-008)', () => {
  const strip = source => source.replace(/\/\*[\s\S]*?\*\//g, '')
  const own = strip(css)
  it('oxhive-tokens.css holds tokens only: no @import, font or element styles', () => {
    expect(strip(dsCss)).toMatch(/^\s*:root\s*\{[^{}]*\}\s*@theme\s*\{[^{}]*\}\s*$/)
  })
  // In @theme they would become classes like text-error, which keep their light value in dark mode.
  it('design system colors stay out of @theme', () => {
    expect(ruleBody(dsCss, '@theme')).not.toMatch(/--color-/)
  })
  it('style.css repeats no design system color', () => {
    const copies = [...own.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/gi)]
      .filter(([, , v]) => Object.values(DS).includes(v.toLowerCase())).map(m => `${m[1]}: ${m[2]}`)
    expect(copies).toEqual(['on-fill: #ffffff'])
  })
  it('style.css redeclares no design system token', () => {
    const names = [...strip(dsCss).matchAll(/--([\w-]+)\s*:/g)].map(m => m[1])
    expect(names).toContain('shadow-2xl')
    expect(names.filter(n => new RegExp(`^\\s*--${n}:`, 'm').test(own))).toEqual([])
  })
  // A misspelled or missing token drops the color without an error, so every reference is checked.
  it('style.css imports the tokens and every design system color it uses exists', () => {
    expect(own).toMatch(/^@import "\.\/oxhive-tokens\.css";/m)
    expect([...own.matchAll(/var\(--(color-[\w-]+)/g)].map(m => m[1]).filter(n => !DS[n])).toEqual([])
  })
  // Names, not values: a color the design changes needs no edit here.
  it('each alias points at its design system color', () => {
    const aliases = body => Object.fromEntries([...body.matchAll(/--([\w-]+):\s*var\(--color-([\w-]+)\);/g)].map(m => [m[1], m[2]]))
    expect(aliases(ruleBody(css, ':root'))).toMatchObject({
      bg: 'surface-container-low', panel: 'surface', card: 'surface-container-lowest', 'card-hover': 'surface',
      line: 'surface-container-highest', 'line-strong': 'outline-variant',
      'fg-strong': 'on-primary-fixed', fg: 'on-surface', 'fg-muted': 'on-surface-variant', 'fg-faint': 'on-surface-faint',
      accent: 'primary', 'accent-fg': 'on-primary', field: 'surface-container-lowest', 'field-line': 'outline', chip: 'surface-container',
      personal: 'primary', 'personal-soft': 'primary-fixed', workspace: 'success', 'workspace-soft': 'success-container',
      gold: 'warning', 'gold-soft': 'warning-container', danger: 'error', 'danger-soft': 'error-container-subtle', ok: 'success' })
    expect(aliases(ruleBody(css, ':root[data-theme="dark"]'))).toMatchObject({
      panel: 'inverse-surface-raised', accent: 'inverse-accent', 'accent-fg': 'inverse-surface', 'on-fill': 'inverse-surface',
      personal: 'inverse-accent', gold: 'inverse-warning' })
    expect(aliases(own.match(/@theme\s*\{([^}]*)/)[1])).toMatchObject({
      'color-primary-dark': 'inverse-accent', 'color-gold-dark': 'inverse-warning', 'color-ok-dot': 'inverse-success', 'color-err-dot': 'inverse-error',
      'color-side': 'inverse-surface', 'color-side-hover': 'inverse-surface-hover', 'color-side-active': 'inverse-surface-active',
      'color-side-raised': 'inverse-surface-raised', 'color-side-border': 'inverse-outline', 'color-side-border-raised': 'inverse-outline-raised',
      'color-side-border-strong': 'inverse-outline-strong', 'color-side-fg': 'inverse-on-surface-strong', 'color-side-muted': 'inverse-on-surface' })
  })
  // The design system's own --radius-lg is 8px and -full 12px; here and in the handoff they are 4px and a circle.
  it('rounded-lg stays 4px and rounded-full a circle', () => {
    expect(strip(dsCss)).not.toMatch(/--radius-(?:lg|full)\s*:/)
    expect(dsCss).toMatch(/--radius-md:\s*0\.25rem;/)
    expect(own).toMatch(/--radius-lg:\s*var\(--radius-md\);/)
  })
})

describe('update notice (MYND-019)', () => {
  const side = DS['color-inverse-surface'], gold = DS['color-inverse-warning']
  it('stands out from the sidebar and its text is readable', () => {
    expect(mix('#ffffff', '#000000', 0.5)).toBe('#808080')
    expect(contrast(mix(gold, side, 0.6), side)).toBeGreaterThanOrEqual(3) // border
    expect(contrast(DS['color-inverse-on-surface-strong'], mix(gold, side, 0.18))).toBeGreaterThanOrEqual(4.5) // label
    expect(contrast('#ffffff', mix(gold, side, 0.26))).toBeGreaterThanOrEqual(4.5) // label on hover
    expect(contrast(side, gold)).toBeGreaterThanOrEqual(4.5) // pill
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: the Version cell's gold text is at least 4.5:1 on the card`, () => {
      expect(contrast(mix(t.gold, t['fg-strong'], 0.7), t.card)).toBeGreaterThanOrEqual(4.5)
    })
  }
})
