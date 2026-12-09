// MYND-002: Material Symbols draws icons from ligature text ("close",
// "delete"), so an icon that isn't aria-hidden is read aloud, and a button or
// link holding only an icon has no accessible name unless it is labelled.
// MYND-006: every control is reachable by Tab (no clickable <div>s), every
// field has a name, and no control sits inside another.
import { describe, it, expect } from 'vitest'
import { parse } from 'vue/compiler-sfc'

// vue/compiler-sfc doesn't export NodeTypes.
const ELEMENT = 1, TEXT = 2, COMMENT = 3, ATTRIBUTE = 6, DIRECTIVE = 7
// The class as a whole token, so a Tailwind variant such as
// [&_.material-symbols-outlined]:text-accent doesn't make an element an icon.
const ICON = /(?:^|[\s'"`])material-symbols-outlined(?=$|[\s'"`])/
const CONTROL_ROLES = ['button', 'link', 'tab', 'menuitem', 'menuitemcheckbox', 'menuitemradio', 'option', 'switch', 'checkbox', 'radio', 'treeitem']

// Static attribute value, or a v-bind's expression text (a quoted literal's
// contents, so :aria-label="''" is empty); undefined if absent.
function attr(el, name) {
  for (const p of el.props) {
    if (p.type === ATTRIBUTE && p.name === name) return p.value?.content ?? ''
    if (p.type === DIRECTIVE && p.name === 'bind' && p.arg?.content === name) {
      const e = p.exp?.content.trim() ?? ''
      return /^(['"`])[^'"`]*\1$/.test(e) ? e.slice(1, -1) : e
    }
  }
}

function isIcon(node) {
  if (node.type !== ELEMENT) return false
  return node.props.some(p =>
    (p.type === ATTRIBUTE && p.name === 'class' && ICON.test(p.value?.content ?? '')) ||
    (p.type === DIRECTIVE && p.name === 'bind' && p.arg?.content === 'class' && ICON.test(p.exp?.content ?? '')))
}

const isControl = el => el.tag === 'button' || el.tag === 'a' || CONTROL_ROLES.includes(attr(el, 'role'))

// Children as rendered: <template> wrappers unwrapped, comments and
// whitespace-only text dropped.
function visibleChildren(el) {
  return el.children.flatMap(c => {
    if (c.type === COMMENT || (c.type === TEXT && !c.content.trim())) return []
    if (c.type === ELEMENT && c.tag === 'template') return visibleChildren(c)
    return [c]
  })
}

// A plain element that adds nothing to a name: aria-hidden, or empty like a
// badge dot (unless v-text/v-html fills it).
function silent(k) {
  return k.type === ELEMENT && k.tagType === 0 && !isIcon(k) && (attr(k, 'aria-hidden') === 'true' ||
    (!visibleChildren(k).length && !['img', 'input'].includes(k.tag) && !attr(k, 'aria-label') &&
      !k.props.some(p => p.type === DIRECTIVE && (p.name === 'text' || p.name === 'html'))))
}

// Phosphor icons (<PhX />) are SVG components: they read nothing, so they need
// no aria-hidden, but a control holding only them still needs a name.
const isPhosphor = node => node.type === ELEMENT && /^Ph[A-Z]/.test(node.tag)

// Nothing but icons, looking through plain wrapper elements. Other components
// (tagType != 0) are opaque here, so they count as content.
function iconOnly(el) {
  const kids = visibleChildren(el).filter(k => !silent(k))
  return kids.length > 0 && kids.every(k => isIcon(k) || isPhosphor(k) || (k.type === ELEMENT && k.tagType === 0 && iconOnly(k)))
}

function findIconA11yViolations(source, file) {
  const { descriptor, errors } = parse(source)
  const t = descriptor.template
  if (!t) return []
  // Fail rather than pass a template this can't read (src=, pug, bad syntax).
  if (errors.length || !t.ast || (t.lang && t.lang !== 'html')) return [`${file} template not checked`]
  const out = []
  const walk = (node, hidden) => {
    for (const c of node.children ?? []) {
      if (c.type !== ELEMENT) continue
      const at = `${file}:${c.loc.start.line}`
      const h = hidden || attr(c, 'aria-hidden') === 'true'
      const control = isControl(c)
      // An icon class on the control itself makes its text a ligature: it
      // needs a label, and aria-hidden would hide the control.
      if (isIcon(c) && !control && !h) out.push(`${at} icon without aria-hidden`)
      if (control && (isIcon(c) || iconOnly(c)) && !attr(c, 'aria-label')?.trim() && !attr(c, 'aria-labelledby')?.trim()) {
        out.push(`${at} icon-only ${c.tag} without aria-label`)
      }
      walk(c, h)
    }
  }
  walk(t.ast, false)
  return out
}

const NATIVE = ['button', 'a', 'input', 'select', 'textarea', 'summary', 'label', 'option']
const FIELDS = ['input', 'select', 'textarea']

// An empty element or @click.self is a click-away backdrop (Escape closes it),
// and aria-hidden marks a mouse-only duplicate of a reachable control.
function clickableNonControl(el) {
  const click = el.props.some(p => p.type === DIRECTIVE && p.name === 'on' && ['click', 'dblclick'].includes(p.arg?.content) &&
    !p.modifiers.some(m => (m.content ?? m) === 'self'))
  return click && el.tagType === 0 && !NATIVE.includes(el.tag) &&
    !(attr(el, 'role') && attr(el, 'tabindex') !== undefined && attr(el, 'tabindex') !== '-1') &&
    attr(el, 'aria-hidden') !== 'true' && visibleChildren(el).length > 0
}

function findControlA11yViolations(source, file) {
  const { descriptor, errors } = parse(source)
  const t = descriptor.template
  if (!t) return []
  if (errors.length || !t.ast || (t.lang && t.lang !== 'html')) return [`${file} template not checked`]
  const out = []
  // `inside` is the nearest enclosing <button> or <a>, whose content can't be interactive.
  const walk = (node, inside) => {
    for (const c of node.children ?? []) {
      if (c.type !== ELEMENT) continue
      const at = `${file}:${c.loc.start.line}`
      const field = FIELDS.includes(c.tag)
      if (inside && (isControl(c) || field)) out.push(`${at} ${c.tag} inside ${inside}`)
      if (clickableNonControl(c)) out.push(`${at} click on ${c.tag} without role and tabindex`)
      // An id means a <label for> names the field.
      if (field && !['hidden', 'file'].includes(attr(c, 'type')) && !attr(c, 'aria-label')?.trim() &&
        !attr(c, 'aria-labelledby')?.trim() && attr(c, 'id') === undefined) out.push(`${at} ${c.tag} without a name`)
      walk(c, c.tag === 'button' || c.tag === 'a' ? c.tag : inside)
    }
  }
  walk(t.ast, null)
  return out
}

const sfc = t => `<template>${t}</template>`

describe('findIconA11yViolations', () => {
  it('passes a hidden icon', () => {
    expect(findIconA11yViolations(sfc('<span class="material-symbols-outlined" aria-hidden="true">add</span>'), 'A.vue')).toEqual([])
  })
  it('flags an icon without aria-hidden', () => {
    expect(findIconA11yViolations(sfc('<p>\n<span class="material-symbols-outlined">add</span></p>'), 'A.vue')).toEqual(['A.vue:2 icon without aria-hidden'])
  })
  it('checks icons whose class is bound', () => {
    expect(findIconA11yViolations(sfc(`<span :class="['material-symbols-outlined', size]">add</span>`), 'A.vue')).toEqual(['A.vue:1 icon without aria-hidden'])
  })
  it('accepts a bound aria-hidden="true"', () => {
    expect(findIconA11yViolations(sfc('<span class="material-symbols-outlined" :aria-hidden="true">add</span>'), 'A.vue')).toEqual([])
  })
  it('flags an icon-only button without a name', () => {
    expect(findIconA11yViolations(sfc('<button type="button"><span class="material-symbols-outlined" aria-hidden="true">close</span></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('flags an icon-only link without a name', () => {
    expect(findIconA11yViolations(sfc('<a href="/x"><span class="material-symbols-outlined" aria-hidden="true">open_in_new</span></a>'), 'A.vue')).toEqual(['A.vue:1 icon-only a without aria-label'])
  })
  it('looks through <template v-if> inside a button', () => {
    expect(findIconA11yViolations(sfc('<button><template v-if="x"><span class="material-symbols-outlined" aria-hidden="true">close</span></template></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('accepts a labelled icon-only button and an icon next to text', () => {
    expect(findIconA11yViolations(sfc(`<button :aria-label="'Remove ' + v"><span class="material-symbols-outlined" aria-hidden="true">close</span></button><button><span class="material-symbols-outlined" aria-hidden="true">add</span>Add</button>`), 'A.vue')).toEqual([])
  })
  it('flags an icon-only button whose icon is wrapped in a span', () => {
    expect(findIconA11yViolations(sfc('<button><span class="flex"><span class="material-symbols-outlined" aria-hidden="true">close</span></span></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('flags an icon-only role="button" element without a name', () => {
    expect(findIconA11yViolations(sfc('<div role="button" tabindex="0"><span class="material-symbols-outlined" aria-hidden="true">close</span></div>'), 'A.vue')).toEqual(['A.vue:1 icon-only div without aria-label'])
  })
  it('treats an empty aria-label as no name', () => {
    expect(findIconA11yViolations(sfc('<button aria-label=""><span class="material-symbols-outlined" aria-hidden="true">close</span></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('ignores the icon class name inside script strings', () => {
    expect(findIconA11yViolations(`<script setup>const c = '[&_.material-symbols-outlined]:text-accent'</script>`, 'A.vue')).toEqual([])
  })
  it('ignores the icon class name inside a bound Tailwind variant', () => {
    expect(findIconA11yViolations(sfc(`<button :class="on ? '[&_.material-symbols-outlined]:text-accent' : ''">Go</button>`), 'A.vue')).toEqual([])
  })
  it('needs a label, not aria-hidden, on a control that is itself the icon', () => {
    expect(findIconA11yViolations(sfc('<button class="material-symbols-outlined" aria-hidden="true">close</button><a class="material-symbols-outlined" href="/x" aria-label="Open">open_in_new</a>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('skips children that add no name', () => {
    expect(findIconA11yViolations(sfc('<button><span class="material-symbols-outlined" aria-hidden="true">mail</span><span class="dot"></span><kbd aria-hidden="true">M</kbd></button><button><span class="material-symbols-outlined" aria-hidden="true">mail</span><span v-text="t"></span></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('checks other widget roles', () => {
    expect(findIconA11yViolations(sfc('<div role="tab" tabindex="0"><span class="material-symbols-outlined" aria-hidden="true">close</span></div>'), 'A.vue')).toEqual(['A.vue:1 icon-only div without aria-label'])
  })
  it('reads quoted literals and treats blank labels as no name', () => {
    expect(findIconA11yViolations(sfc(`<span class="material-symbols-outlined" :aria-hidden="'true'">add</span><button :aria-label="''"><span class="material-symbols-outlined" aria-hidden="true">close</span></button><button aria-label=" "><span class="material-symbols-outlined" aria-hidden="true">close</span></button>`), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label', 'A.vue:1 icon-only button without aria-label'])
  })
  it('accepts an icon inside an aria-hidden wrapper', () => {
    expect(findIconA11yViolations(sfc('<span aria-hidden="true"><span class="material-symbols-outlined">add</span></span>'), 'A.vue')).toEqual([])
  })
  it('reports a template it cannot read', () => {
    expect(findIconA11yViolations('<template lang="pug">\nspan.material-symbols-outlined add\n</template>', 'A.vue')).toEqual(['A.vue template not checked'])
    expect(findIconA11yViolations(sfc('<button><span></button>'), 'A.vue')).toEqual(['A.vue template not checked'])
  })
})

const sources = import.meta.glob('/src/**/*.vue', { query: '?raw', import: 'default', eager: true })

it('no dashboard template reads icons aloud or leaves icon-only controls unnamed', () => {
  expect(Object.keys(sources).length).toBeGreaterThan(50)
  expect(Object.entries(sources).flatMap(([f, s]) => findIconA11yViolations(s, f))).toEqual([])
})

describe('findIconA11yViolations with Phosphor icons', () => {
  it('flags a button holding only a Phosphor icon', () => {
    expect(findIconA11yViolations(sfc('<button title="Flag"><PhFlag :size="14" /></button>'), 'A.vue')).toEqual(['A.vue:1 icon-only button without aria-label'])
  })
  it('accepts a Phosphor icon next to text, and a labelled one', () => {
    expect(findIconA11yViolations(sfc('<button><PhPlus /> New</button><button aria-label="Close"><PhX /></button>'), 'A.vue')).toEqual([])
  })
  it('does not ask Phosphor icons for aria-hidden', () => {
    expect(findIconA11yViolations(sfc('<p><PhX /></p>'), 'A.vue')).toEqual([])
  })
})

describe('findControlA11yViolations', () => {
  const v = t => findControlA11yViolations(sfc(t), 'A.vue')
  it('flags a clickable div or span', () => {
    expect(v('<div @click="go"><span>Open</span></div>\n<span @click.stop="go">x</span>')).toEqual(['A.vue:1 click on div without role and tabindex', 'A.vue:2 click on span without role and tabindex'])
  })
  it('flags a double-click-only span', () => {
    expect(v('<span @dblclick="edit">x</span>')).toEqual(['A.vue:1 click on span without role and tabindex'])
  })
  it('accepts role plus tabindex, native controls and components', () => {
    expect(v('<div role="button" tabindex="0" @click="go">x</div><button @click="go">Go</button><MemoryCard @click="go">x</MemoryCard>')).toEqual([])
  })
  it('flags role without tabindex, or with tabindex -1 (not a Tab stop)', () => {
    expect(v('<div role="button" @click="go">x</div><div role="button" tabindex="-1" @click="go">x</div>')).toEqual(['A.vue:1 click on div without role and tabindex', 'A.vue:1 click on div without role and tabindex'])
  })
  it('accepts click-away backdrops: empty, or @click.self', () => {
    expect(v('<div class="fixed inset-0" @click="close"></div><div @click.self="close"><p>x</p></div>')).toEqual([])
  })
  it('accepts a mouse-only duplicate marked aria-hidden', () => {
    expect(v('<span aria-hidden="true" @click="clear"><PhX /></span>')).toEqual([])
  })
  it('flags fields without a name', () => {
    expect(v('<input placeholder="Search…" />\n<select><option>a</option></select>\n<textarea aria-label=" "></textarea>')).toEqual(['A.vue:1 input without a name', 'A.vue:2 select without a name', 'A.vue:3 textarea without a name'])
  })
  it('accepts aria-label (static or bound), aria-labelledby, id, file and hidden inputs', () => {
    expect(v(`<input aria-label="Search" /><input :aria-label="'Edit ' + tag" /><input aria-labelledby="l" /><input id="t" /><input type="file" class="hidden" /><input type="hidden" />`)).toEqual([])
  })
  it('flags a control nested in a button or link', () => {
    expect(v('<button>A <span role="button" tabindex="0" @click="x">B</span></button>\n<a href="/x"><button>C</button></a>')).toEqual(['A.vue:1 span inside button', 'A.vue:2 button inside a'])
  })
  it('reports a template it cannot read', () => {
    expect(findControlA11yViolations(sfc('<button><span></button>'), 'A.vue')).toEqual(['A.vue template not checked'])
  })
})

it('every dashboard control is reachable by Tab and named', () => {
  expect(Object.entries(sources).flatMap(([f, s]) => findControlA11yViolations(s, f))).toEqual([])
})

// Component styles are unlayered, so `outline: none` in a :focus or
// :focus-visible rule beats the global ring in style.css's base layer.
it('no component style hides the keyboard focus ring', () => {
  const hiding = Object.entries(sources).flatMap(([f, s]) =>
    parse(s).descriptor.styles.flatMap(st =>
      [...st.content.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)]
        .filter(([, sel, body]) => /:focus(-visible)?(?![-\w])/.test(sel) && /outline(-style|-width)?\s*:\s*(none|0(px)?)(?![\w.])/.test(body))
        .map(([, sel]) => `${f}: ${sel.trim().replace(/\s+/g, ' ')}`)))
  expect(hiding).toEqual([])
})
