// MYND-002: Material Symbols draws icons from ligature text ("close",
// "delete"), so an icon that isn't aria-hidden is read aloud, and a button or
// link holding only an icon has no accessible name unless it is labelled.
import { describe, it, expect } from 'vitest'
import { parse } from 'vue/compiler-sfc'

// vue/compiler-sfc doesn't export NodeTypes.
const ELEMENT = 1, TEXT = 2, COMMENT = 3, ATTRIBUTE = 6, DIRECTIVE = 7
const ICON = 'material-symbols-outlined'

// Static attribute value, or a v-bind's expression text; undefined if absent.
function attr(el, name) {
  for (const p of el.props) {
    if (p.type === ATTRIBUTE && p.name === name) return p.value?.content ?? ''
    if (p.type === DIRECTIVE && p.name === 'bind' && p.arg?.content === name) return p.exp?.content ?? ''
  }
}

function isIcon(node) {
  if (node.type !== ELEMENT) return false
  return node.props.some(p =>
    (p.type === ATTRIBUTE && p.name === 'class' && (p.value?.content ?? '').split(/\s+/).includes(ICON)) ||
    (p.type === DIRECTIVE && p.name === 'bind' && p.arg?.content === 'class' && (p.exp?.content ?? '').includes(ICON)))
}

// Children as rendered: <template> wrappers unwrapped, comments and
// whitespace-only text dropped.
function visibleChildren(el) {
  return el.children.flatMap(c => {
    if (c.type === COMMENT || (c.type === TEXT && !c.content.trim())) return []
    if (c.type === ELEMENT && c.tag === 'template') return visibleChildren(c)
    return [c]
  })
}

// Nothing but icons, looking through plain wrapper elements. Components
// (tagType != 0) are opaque here, so they count as content.
function iconOnly(el) {
  const kids = visibleChildren(el)
  return kids.length > 0 && kids.every(k => isIcon(k) || (k.type === ELEMENT && k.tagType === 0 && iconOnly(k)))
}

function findIconA11yViolations(source, file) {
  const root = parse(source).descriptor.template?.ast
  if (!root) return []
  const out = []
  const walk = node => {
    for (const c of node.children ?? []) {
      if (c.type !== ELEMENT) continue
      const at = `${file}:${c.loc.start.line}`
      if (isIcon(c) && attr(c, 'aria-hidden') !== 'true') out.push(`${at} icon without aria-hidden`)
      if (c.tag === 'button' || c.tag === 'a' || ['button', 'link'].includes(attr(c, 'role'))) {
        if (iconOnly(c) && !attr(c, 'aria-label') && !attr(c, 'aria-labelledby')) {
          out.push(`${at} icon-only ${c.tag} without aria-label`)
        }
      }
      walk(c)
    }
  }
  walk(root)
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
})

const sources = import.meta.glob('/src/**/*.vue', { query: '?raw', import: 'default', eager: true })

it('no dashboard template reads icons aloud or leaves icon-only controls unnamed', () => {
  expect(Object.keys(sources).length).toBeGreaterThan(50)
  expect(Object.entries(sources).flatMap(([f, s]) => findIconA11yViolations(s, f))).toEqual([])
})
