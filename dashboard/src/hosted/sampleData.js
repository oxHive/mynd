// Made-up memories for the demo. Three projects, each with an index tree, and personal preferences.
// `@key` in a text stands for the id of the memory with that key.

const DAY = 86400

// 32 hex digits from a key, so ids look like Mynd's and stay the same between visits.
function idFor(key) {
  let hex = ''
  for (let i = 0; i < 4; i++) {
    let h = 0x811c9dc5 ^ (i * 0x9e3779b1)
    for (const c of key) h = Math.imul(h ^ c.charCodeAt(0), 0x01000193)
    hex += ((h ^ (h >>> 15)) >>> 0).toString(16).padStart(8, '0')
  }
  return 'mem_' + hex
}

// The memory the landing page's embed opens on (MYND-028).
export const EMBED_START = idFor('tea-cents')

const fill = text => text.replace(/@([\w-]+)/g, (_, key) => idFor(key))

// key, title, tags, type, created (days ago), updated (days ago), content
const WORKSPACE = [
  // teapot: a small tea shop
  ['tea', 'teapot root', 'project:teapot role:root', 'project', 118, 4, `# teapot

Online shop for loose-leaf tea. Two people, one server, about 60 orders a day.

- [Payments and invoices: providers, tax, refunds; open before touching checkout](child:@tea-pay)
- [Catalogue: search, images, stock; open before changing product pages](child:@tea-cat)
- [Running it: deploys, backups, past outages](child:@tea-ops)`],
  ['tea-pay', 'Payments and invoices', 'project:teapot role:index topic:billing', 'project', 112, 9, `# Payments and invoices

- [Prices are whole cents, never floats](child:@tea-cents)
- [Tax is worked out per line, not on the total](child:@tea-tax)
- [Payment callbacks can arrive twice, so each has a key](child:@tea-callback)
- [Refunds go to the original card, up to 30 days](child:@tea-refund)`],
  ['tea-cents', 'Prices are integers in cents', 'project:teapot topic:billing kind:decision', 'project', 111, 111, 'Never use floats for money. Every amount is a whole number of cents plus a currency code.\n\nSee also: [tax rounding](sibling:@tea-tax)'],
  ['tea-tax', 'Tax is computed per line item', 'project:teapot topic:billing kind:decision', 'project', 96, 41, 'Rounding only the total gave one-cent differences between the invoice and the receipt. Each line is rounded on its own, then added up.'],
  ['tea-callback', 'Payment callbacks are idempotent', 'project:teapot topic:billing kind:pattern', 'project', 74, 74, 'The provider retries callbacks for 24 hours. `payment_events` has a unique key on the event id, and a repeat returns 200 without doing anything.'],
  ['tea-refund', 'Refund rules', 'project:teapot topic:billing', 'project', 52, 9, 'Refunds go back to the original card, up to 30 days after delivery. Opened tea is only refunded when it is our mistake.'],
  ['tea-cat', 'Catalogue', 'project:teapot role:index topic:catalogue', 'project', 108, 16, `# Catalogue

- [Search runs on SQLite full-text search, no extra server](child:@tea-search)
- [Product photos: three widths, WebP](child:@tea-images)
- [Stock is held for 15 minutes at checkout](child:@tea-stock)`],
  ['tea-search', 'Search uses SQLite FTS5', 'project:teapot topic:catalogue topic:search kind:decision', 'project', 105, 105, 'A separate search server was rejected: the shop has fewer than 500 products, and FTS5 answers in 2 ms.'],
  ['tea-images', 'Product images are resized on upload', 'project:teapot topic:catalogue topic:media', 'project', 81, 81, 'Three widths: 320, 640 and 1280 pixels, all WebP. The original is kept, so sizes can change later.'],
  ['tea-stock', 'Stock is reserved at checkout', 'project:teapot topic:catalogue', 'project', 38, 16, 'Starting checkout holds the items for 15 minutes. A job releases expired holds every minute.\n\nSee also: [double callbacks](sibling:@tea-callback)'],
  ['tea-ops', 'Running the shop', 'project:teapot role:index topic:ops', 'project', 101, 4, `# Running the shop

- [Deploys: push a tag, the server pulls it](child:@tea-deploy)
- [Backups: nightly, restore tested monthly](child:@tea-backup)
- [Checkout outage in autumn: an expired certificate](child:@tea-outage)
- [Order status moved from polling to webhooks](child:@tea-webhooks)
- [Newsletter: idea, not started](child:@tea-news)`],
  ['tea-deploy', 'Deploys run from a tag', 'project:teapot topic:ops', 'project', 99, 27, 'Push a tag starting with `v`. The server pulls the image, runs migrations, then switches over. Rolling back is deploying the previous tag.'],
  ['tea-backup', 'Backups', 'project:teapot topic:ops', 'project', 66, 4, 'The database is copied every night at 03:00 and kept for 30 days. On the first Monday of the month, restore one and open the shop from it.'],
  ['tea-outage', 'Checkout outage caused by an expired certificate', 'project:teapot topic:ops topic:billing', 'history', 59, 59, 'Payments failed for two hours. The certificate for the callback address had expired. Renewal is automatic now and warns 14 days ahead.'],
  ['tea-webhooks', 'Moved from polling to webhooks', 'project:teapot topic:ops', 'history', 31, 31, 'Order status used to be polled every minute. Webhooks cut the calls to the provider by 95 percent.'],
  ['tea-news', 'A monthly newsletter', 'project:teapot topic:marketing status:idea', 'project', 14, 14, 'New teas and one brewing tip a month. Needs its own consent box at checkout, not the one for order mail.'],

  // simmer: a recipe app
  ['sim', 'simmer root', 'project:simmer role:root', 'project', 92, 6, `# simmer

Recipe app for phones that keeps working in a kitchen without signal.

- [Recipes: how they are stored, scaled and imported](child:@sim-recipes)
- [Offline use and syncing between devices](child:@sim-sync)
- [The cooking screen: timers, large text, screen stays on](child:@sim-screen)`],
  ['sim-recipes', 'Recipes', 'project:simmer role:index topic:recipes', 'project', 90, 21, `# Recipes

- [Amounts are stored as fractions, so scaling stays exact](child:@sim-amounts)
- [Import reads the recipe data most sites already publish](child:@sim-import)
- [Steps point at their ingredients](child:@sim-steps)
- [Shopping list groups items by shop aisle](child:@sim-list)`],
  ['sim-amounts', 'Ingredient amounts are fractions', 'project:simmer topic:recipes kind:decision', 'project', 88, 88, 'One third of a cup must still be one third after doubling and halving. Amounts are a numerator, a denominator and a unit.'],
  ['sim-import', 'Importing recipes from the web', 'project:simmer topic:recipes', 'project', 63, 21, 'Most recipe sites publish structured data in the page. Read that first. Only guess from the text when it is missing, and show the result for checking.'],
  ['sim-steps', 'Steps link to their ingredients', 'project:simmer topic:recipes', 'project', 45, 45, 'Each step lists the ingredients it uses, so the cooking screen can show the amounts beside it.'],
  ['sim-list', 'Shopping list groups by aisle', 'project:simmer topic:recipes', 'project', 17, 10, 'The same ingredient from two recipes is added up when the units match. Items are sorted by aisle, and the order can be dragged once per shop.'],
  ['sim-sync', 'Sync is last write wins, per field', 'project:simmer topic:sync kind:decision', 'project', 77, 12, 'Two people rarely edit the same recipe at once. Keeping the newest value per field was enough, and far simpler than merging text.'],
  ['sim-screen', 'Cooking screen', 'project:simmer role:index topic:ui', 'project', 70, 6, `# Cooking screen

- [Timers keep running when the app is closed](child:@sim-timers)
- [Text is at least 20 px, buttons at least 56 px](child:@sim-touch)`],
  ['sim-timers', 'Timers use system notifications', 'project:simmer topic:ui', 'project', 36, 36, 'A timer inside the app stops when the phone sleeps. Each timer schedules a system notification, and the app only shows the time left.'],
  ['sim-touch', 'Large targets for messy hands', 'project:simmer topic:ui', 'project', 24, 6, 'Buttons on the cooking screen are at least 56 px, text at least 20 px. Next step is also a tap anywhere on the lower half.'],

  // homelab: a small home server
  ['home', 'homelab root', 'project:homelab role:root', 'project', 84, 2, `# homelab

One small server at home for lights, heating and backups.

- [Heating rules and why they changed](child:@home-heat)
- [Lights follow the sun, not the clock](child:@home-light)
- [Network: names, addresses, guest access](child:@home-net)
- [Backups of family photos](child:@home-photos)
- [Door sensor batteries: replaced twice a year](child:@home-sensors)
- [Power cut in winter: what did not come back](child:@home-power)`],
  ['home-heat', 'Heating schedule', 'project:homelab topic:heating', 'project', 82, 2, 'The heating starts early enough to reach 20 degrees by 06:30, using last week\'s warm-up times. An open window pauses that room for 15 minutes.'],
  ['home-light', 'Lights follow sunset', 'project:homelab topic:lights', 'project', 71, 71, 'Fixed times were wrong half the year. Lights turn on 20 minutes before sunset, only when someone is home.'],
  ['home-net', 'Network layout', 'project:homelab topic:network', 'project', 57, 18, 'Smart plugs and lights are on their own network and cannot reach the computers. Guests get internet access only.'],
  ['home-photos', 'Photo backups', 'project:homelab topic:backup status:planned', 'project', 29, 13, 'Photos are copied to a second disk every night. A copy outside the house is planned.'],
  ['home-sensors', 'Door sensor batteries', 'project:homelab topic:sensors', 'project', 43, 5, 'The sensors stop without a warning at about 20 percent. Replace all of them in March and September.'],
  ['home-power', 'Power cut: the server did not restart', 'project:homelab topic:ops', 'history', 19, 19, 'The server stayed off after a power cut, so the heating did too. It is now set to start when power returns, and the heating falls back to a fixed schedule.'],
]
const PERSONAL = [
  ['me-commits', 'Commit messages', 'topic:git', 'preference', 116, 116, 'Short, in the present tense, and about why. No emoji.'],
  ['me-tests', 'Write the failing test first', 'topic:testing', 'preference', 103, 34, 'For a bug, start with a test that shows it. Then fix the bug.'],
  ['me-deps', 'Ask before adding a dependency', 'topic:dependencies', 'preference', 86, 86, 'Check the standard library and what the project already uses first. Then ask.'],
  ['me-language', 'Plain English in documentation', 'topic:writing', 'preference', 49, 49, 'Short sentences, common words, no marketing. Say what something does before how it works.'],
  ['me-review', 'How I like reviews', 'topic:review', 'preference', 26, 11, 'Bugs first, then risks. Leave out style remarks that a formatter could fix.'],
  ['me-sql', 'Show the query plan for slow SQL', 'lang:sql topic:databases', 'preference', 8, 8, 'Before suggesting an index, run EXPLAIN and show the part that is slow.'],
]

export const tokensOf = (title, content) => Math.ceil((title.length + content.length) / 4)

const NAMESPACES = {
  project: { color: '#4a9eff', values: [], single_value: true, description: 'Which product/repo this memory is scoped to. At most one per memory.' },
  topic: { color: '#5fb8b0', values: [], description: 'What part of the system this concerns, or the subject discussed (e.g. sync, graph-canvas, obsidian, billing).' },
  status: { color: '#a875d1', values: ['idea', 'planned', 'done', 'deferred'], description: 'Lifecycle of this memory: idea (proposed, not built), planned, done (shipped), or deferred (paused).' },
  lang: { color: '#e0607e', values: [], description: 'Programming language, for cross-project reference/pattern memories not tied to one project.' },
  kind: { color: '#1d9e75', values: ['pattern', 'doc-mirror', 'snippet', 'decision'], values_mode: 'fixed', description: 'Nature of cross-project knowledge content: pattern, doc-mirror, snippet or decision.' },
  scope: { color: '#ba7517', values: ['team', 'individual'], values_mode: 'fixed', description: 'Who this memory is meant for: team or individual.' },
  role: { color: '#d4a72c', values: ['root', 'index'], values_mode: 'fixed', single_value: true, description: "A memory's place in the project's index tree: root or index. Absent on other memories." },
  space: { color: '#6b8f71', values: [], single_value: true, description: 'Which space this memory belongs to. Set by Mynd from the project; do not set it by hand.' },
}

/** @param {number} now unix seconds; every date is counted back from it */
export function sampleData(now) {
  const ago = days => now - Math.round(days * DAY)
  const memory = layer => ([key, title, tags, memory_type, created, updated, content]) => {
    const text = fill(content)
    // Spread over the day, so memories from one day don't share a time.
    const offset = (parseInt(idFor(key).slice(4, 8), 16) % 600) / 1440
    return {
      id: idFor(key), title, content: text, tags: tags.split(' ').sort(), layer, memory_type,
      created_at: ago(created + offset), updated_at: ago(updated + offset), token_count: tokensOf(title, text),
    }
  }
  const memories = [...WORKSPACE.map(memory('space')), ...PERSONAL.map(memory('personal'))]
  const byKey = key => memories.find(m => m.id === idFor(key))

  // Connections written as links in the text are added by demoApi.js, as Mynd does. These are the others.
  const edge = (n, source, target, relationship, status, days, reason = null, link_text = null) => ({
    id: `edge_sample_${n}`, source_id: idFor(source), target_id: idFor(target), relationship, status,
    created_at: ago(days), link_text, reason,
  })
  const edges = [
    edge(1, 'tea-backup', 'home-photos', 'sibling', 'active', 12),
    edge(2, 'sim-sync', 'sim-amounts', 'sibling', 'active', 40, 'Both decide what is kept when a recipe is edited.'),
    edge(3, 'tea-outage', 'home-power', 'sibling', 'pending', 3, 'Both are failures nobody noticed until something else broke.'),
    edge(4, 'tea-refund', 'tea-cents', 'sibling', 'pending', 2, 'Refund amounts follow the same rule for whole cents.', 'whole cents'),
    edge(5, 'sim-timers', 'sim-touch', 'sibling', 'pending', 1, 'Both shape the cooking screen and are usually changed together.'),
  ]

  const feedback = [
    { id: 'fb_sample_1', memory_id: idFor('tea-deploy'), signal: 'outdated', note: 'Migrations now run before the image is pulled.', status: 'pending', created_at: ago(2.2) },
    { id: 'fb_sample_2', memory_id: idFor('sim-steps'), signal: 'duplicate', note: 'Overlaps with the recipe index.', status: 'pending', created_at: ago(5.4) },
  ]

  const net = byKey('home-net')
  const conflicts = [{
    id: 'conflict_sample_1', memory_id: net.id, status: 'pending', source_device_id: null,
    remote_content: net.content,
    local_content: 'Smart plugs and lights are on their own network and cannot reach the computers. Guests get internet access only, and it turns off at midnight.',
    remote_updated_at: net.updated_at, local_updated_at: ago(17.8), created_at: ago(1.5),
  }]

  const ops = byKey('tea-ops')
  const proposals = [{
    id: 'prop_sample_1', project: 'teapot', layer: 'space', kind: 'stale-pointer', status: 'pending', base: { [ops.id]: ops.content },
    summary: 'Say how long backups are kept in the pointer', created_at: ago(0.6),
    reason: 'The backups memory now says how long copies are kept, and the pointer to it does not.',
    ops: [{
      op: 'update', id: ops.id,
      content: ops.content.replace('Backups: nightly, restore tested monthly', 'Backups: nightly, kept 30 days, restore tested monthly'),
    }],
  }]

  const loadedAtStart = { teapot: ['tea', 'me-commits', 'me-tests'], simmer: ['sim', 'me-commits', 'me-language'], homelab: ['home', 'me-deps'] }
  const projects = Object.keys(loadedAtStart)
  const sessionLogs = Array.from({ length: 30 }, (_, i) => {
    const project_name = projects[(i * i + i) % 5 % 3]
    const loaded = loadedAtStart[project_name].map(key => ({ id: byKey(key).id, title: byKey(key).title, tokens: byKey(key).token_count }))
    const truncated = i % 9 === 4
    return {
      id: `log_sample_${i}`, project_name, project_path: `~/projects/${project_name}`,
      created_at: ago(i + 0.1), max_tokens: 2000,
      used_tokens: truncated ? 1960 : loaded.reduce((sum, l) => sum + l.tokens, 0) + (i * 37) % 420,
      memories_recalled: loaded.length, truncated, loaded,
      skipped: truncated ? [{ query: 'Plain English in documentation', reason: 'budget_exceeded' }] : [],
    }
  })

  return { memories, edges, feedback, conflicts, proposals, sessionLogs, namespaces: NAMESPACES, maxContentTokens: 1500 }
}
