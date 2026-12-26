import { request } from './client.js'

// The stores run these one after another: one that never ends would hold up every later one.
const TIMEOUT = 30_000

export const listMemories = (limit) => request('GET', '/api/v1/memories' + (limit ? `?limit=${limit}` : ''), undefined, TIMEOUT)
export const getMemory = (id) => request('GET', `/api/v1/memories/${id}`, undefined, TIMEOUT)
export const createMemory = (body) => request('POST', '/api/v1/memories', body, TIMEOUT)
export const patchMemory = (id, body) => request('PATCH', `/api/v1/memories/${id}`, body, TIMEOUT)
export const addMemoryTags = (id, tags) => request('POST', `/api/v1/memories/${id}/tags/add`, { tags })
export const removeMemoryTags = (id, tags) => request('POST', `/api/v1/memories/${id}/tags/remove`, { tags })
export const deleteMemory = (id) => request('DELETE', `/api/v1/memories/${id}`, undefined, TIMEOUT)
export const deleteAllMemories = () => request('DELETE', '/api/v1/memories/all', undefined, TIMEOUT)
export const exportMemories = () => request('GET', '/api/v1/export')
export const importMemories = (body) => request('POST', '/api/v1/import', body)
export const getStatus = () => request('GET', '/api/v1/status')
export const countTokens = (body) => request('POST', '/api/v1/memories/count-tokens', body)
export const getProjectTree = (name, layer = 'workspace') =>
  request('GET', `/api/v1/projects/${encodeURIComponent(name)}/tree?layer=${layer}`, undefined, TIMEOUT)
