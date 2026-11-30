// MYND-002: Material Symbols draws icons from ligature text ("close",
// "delete"), so an icon that isn't aria-hidden is read aloud, and a button or
// link holding only an icon has no accessible name unless it is labelled.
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

// Nothing but icons, looking through plain wrapper elements. Components
// (tagType != 0) are opaque here, so they count as content.
function iconOnly(el) {
  const kids = visibleChildren(el).filter(k => !silent(k))
  return kids.length > 0 && kids.every(k => isIcon(k) || (k.type === ELEMENT && k.tagType === 0 && iconOnly(k)))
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
