// The tag expression grammar of src/tag_query.rs: `tag:a & !(tag:b | tag:c)`, & before |.
export function matchesTagExpr(expr, tags) {
  const tokens = expr.match(/[&|!()]|[^\s&|!()]+/g) ?? []
  let pos = 0

  function atom() {
    const t = tokens[pos++]
    if (t === '!') return !atom()
    if (t === '(') {
      const value = or()
      if (tokens[pos++] !== ')') throw new Error('missing ) in tag expression')
      return value
    }
    if (!t?.startsWith('tag:') || t === 'tag:') throw new Error(`expected a tag in tag expression, found "${t ?? ''}"`)
    return tags.includes(t.slice(4).toLowerCase())
  }
  // The right side is always parsed, so a mistake there is reported whatever the left side is.
  function and() {
    let value = atom()
    while (tokens[pos] === '&') { pos++; value = atom() && value }
    return value
  }
  function or() {
    let value = and()
    while (tokens[pos] === '|') { pos++; value = and() || value }
    return value
  }

  const value = or()
  if (pos !== tokens.length) throw new Error('unexpected text after the tag expression')
  return value
}
