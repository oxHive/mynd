export async function demoRequest() {
  throw new Error('Not available in the demo.')
}

export function openDemoEvents() {
  return { onmessage: null, close() {} }
}
