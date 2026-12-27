export const BASE = window.MYND_API || (import.meta.env.DEV ? '' : 'http://localhost:3456')

/**
 * @param {'GET'|'POST'|'PATCH'|'DELETE'} method
 * @param {string} path
 * @param {any} [body]
 * @param {number} [timeout] ms; without it a request may take as long as it needs
 */
export async function request(method, path, body, timeout) {
  if (__HOSTED__) return (await import('../hosted/demoApi.js')).demoRequest(method, path, body)
  const res = await fetch(BASE + path, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : {},
    body: body !== undefined ? JSON.stringify(body) : undefined,
    signal: timeout ? AbortSignal.timeout(timeout) : undefined,
  })
  if (!res.ok) {
    const err = new Error(res.status + ' ' + res.statusText)
    err.status = res.status
    // The API's `{ "error": "..." }` body, when there is one.
    err.detail = (await res.json().catch(() => null))?.error
    throw err
  }
  return res.status === 204 ? null : res.json()
}

// The live-update stream. The demo has its own, so nothing here contacts a server.
export async function openEvents() {
  if (__HOSTED__) return (await import('../hosted/demoApi.js')).openDemoEvents()
  return new EventSource(BASE + '/api/v1/events')
}
