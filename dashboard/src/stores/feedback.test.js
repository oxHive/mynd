import { expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const request = vi.hoisted(() => vi.fn())
vi.mock('../api/client.js', () => ({ request }))

import { useFeedbackStore } from './feedback.js'

it('a failed refresh keeps the lists', async () => {
  setActivePinia(createPinia())
  const fb = useFeedbackStore()
  request.mockImplementation(async (_, path) => (path.includes('conflicts') ? { conflicts: [{ id: 'c' }] } : { items: [{ id: 'f' }] }))
  await Promise.all([fb.fetchConflicts(), fb.fetchFeedback()])
  request.mockRejectedValue(new Error('500'))
  await Promise.all([fb.fetchConflicts(), fb.fetchFeedback()])
  expect(fb.conflicts.map(c => c.id)).toEqual(['c'])
  expect(fb.feedbackItems.map(f => f.id)).toEqual(['f'])
  expect(fb.loading).toBe(false)
})
