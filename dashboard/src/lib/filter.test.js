import { describe, expect, it } from 'vitest'
import { inProject, matchesTags, projectOf } from './filter.js'

describe('filter rules', () => {
  it('reads the project from the first project: tag', () => {
    expect(projectOf(['topic:x', 'project:wardn'])).toBe('wardn')
    expect(projectOf(['topic:x'])).toBeNull()
    expect(projectOf(['project:'])).toBeNull()
    expect(projectOf(undefined)).toBeNull()
  })

  it('matches any or all of the picked tags, with ns:* wildcards', () => {
    const tags = ['area:cli', 'rust']
    expect(matchesTags(tags, [], 'all')).toBe(true)
    expect(matchesTags(tags, ['rust', 'go'], 'any')).toBe(true)
    expect(matchesTags(tags, ['rust', 'go'], 'all')).toBe(false)
    expect(matchesTags(tags, ['area:*', 'rust'], 'all')).toBe(true)
    expect(matchesTags(['Area:CLI'], ['area:cli'], 'any')).toBe(true)
  })

  it('tells all projects, one project and no project apart', () => {
    expect(inProject([], null)).toBe(true)
    expect(inProject([], '')).toBe(true)
    expect(inProject(['project:a'], '')).toBe(false)
    expect(inProject(['project:a'], 'a')).toBe(true)
    expect(inProject(['project:a'], 'b')).toBe(false)
  })
})
