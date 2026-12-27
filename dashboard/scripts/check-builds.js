// Fails if demo code or data is in the build embedded in the binary (dist/).
// Each phrase must also be in dist-hosted/, so rewording one can't make this pass by accident.
import fs from 'node:fs'
import path from 'node:path'

const PHRASES = ['Try the demo', 'Open the full demo', 'Hide details', 're trying a demo', 'Not available in the demo', 'This page only', 'With Mynd installed, this copies', 'Prices are integers in cents']

const root = path.join(import.meta.dirname, '..')
const read = dir => fs.readdirSync(path.join(root, dir), { recursive: true })
  .filter(f => /\.(js|css|html)$/.test(f))
  .map(f => fs.readFileSync(path.join(root, dir, f), 'utf8')).join('\n')
const embedded = read('dist'), hosted = read('dist-hosted')

const problems = PHRASES.flatMap(p => [
  embedded.includes(p) && `dist/ contains demo text: "${p}"`,
  !hosted.includes(p) && `dist-hosted/ is missing "${p}"`,
])
const configJs = dir => fs.readFileSync(path.join(root, dir, 'index.html'), 'utf8').includes('/config.js')
if (!configJs('dist')) problems.push('dist/index.html no longer loads /config.js')
if (configJs('dist-hosted')) problems.push('dist-hosted/index.html loads /config.js, which only the Rust server has')
const headers = dir => fs.existsSync(path.join(root, dir, '_headers'))
if (headers('dist')) problems.push('dist/ contains _headers, which is only for Cloudflare')
if (!headers('dist-hosted')) problems.push('dist-hosted/ is missing _headers, so the site would have no security headers')

const found = problems.filter(Boolean)
found.forEach(p => console.error(p))
process.exit(found.length ? 1 : 0)
