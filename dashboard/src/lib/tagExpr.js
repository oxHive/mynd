// The tag expression grammar of src/tag_query.rs: `tag:a & !(tag:b | tag:c)`, & before |.
const MAX_BYTES = 1024
const MAX_DEPTH = 32

export function looksLikeTagExpr(q) {
  const t = q.trim()
  return t.startsWith('tag:') || t.startsWith('!tag:') || t.startsWith('(')
}

// An expression that only needs more typing.
const unfinished = message => Object.assign(new Error(message), { unfinished: true })

// Parses everything up front, so a bad expression throws even with nothing to match.
export function parseTagExpr(expr) {
  const bytes = new TextEncoder().encode(expr).length
  if (bytes > MAX_BYTES) throw new Error(`tag expression is ${bytes} bytes, exceeds the ${MAX_BYTES}-byte limit`)
  const tokens = expr.match(/[&|!()]|[^\s&|!()]+/g) ?? []
  let pos = 0
  let depth = 0

  // `!` and `(` count together, which keeps the recursion off the stack limit.
  function nested(parse) {
    if (depth >= MAX_DEPTH) throw new Error(`tag expression nests deeper than ${MAX_DEPTH} levels`)
    depth++
    const match = parse()
    depth--
    return match
  }
  function atom() {
    const t = tokens[pos++]
    if (t === '!') {
      const inner = nested(atom)
      return tags => !inner(tags)
    }
    if (t === '(') {
      const inner = nested(or)
      if (pos === tokens.length) throw unfinished('missing ) in tag expression')
      if (tokens[pos++] !== ')') throw new Error('missing ) in tag expression')
      return inner
    }
    if (pos >= tokens.length && 'tag:'.startsWith(t ?? '')) throw unfinished('expected a tag at the end of the tag expression')
    if (!t?.startsWith('tag:') || t === 'tag:') throw new Error(`expected a tag in tag expression, found "${t ?? ''}"`)
    const tag = t.slice(4).toLowerCase()
    return tags => tags.includes(tag)
  }
  function and() {
    let match = atom()
    while (tokens[pos] === '&') {
      pos++
      const left = match, right = atom()
      match = tags => left(tags) && right(tags)
    }
    return match
  }
  function or() {
    let match = and()
    while (tokens[pos] === '|') {
      pos++
      const left = match, right = and()
      match = tags => left(tags) || right(tags)
    }
    return match
  }

  const match = or()
  if (pos !== tokens.length) throw new Error('unexpected text after the tag expression')
  return match
}

export function matchesTagExpr(expr, tags) {
  return parseTagExpr(expr)(tags)
}
