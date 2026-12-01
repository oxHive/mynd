import type { Plugin } from "@opencode-ai/plugin"
import { existsSync, mkdirSync, readdirSync, copyFileSync } from "node:fs"
import { resolve, join } from "node:path"
import { homedir } from "node:os"

const MYND_INSTRUCTIONS = `# Mynd Memory System

You have access to Mynd via MCP tools: memory_store, memory_recall,
memory_search, memory_update, memory_delete, memory_store_edge,
memory_get_edges, memory_tree, mynd_session_start.

At the start of every session, before doing anything else:

1. If a <mynd-context> block is already in the session context (injected by
   the SessionStart hook), use it and do not call mynd_session_start.
2. Otherwise, if the project's AGENTS.md or CLAUDE.md says its memory lives in
   Mynd, call \`mynd_session_start\` with the project root path. If the Mynd
   tools are missing because the server failed to start, say so once and
   continue without memory.
3. Otherwise do not call it; the Mynd tools stay available on demand.
4. Incorporate the context silently: do not narrate it.

After session start:

- If budget.truncated is true, mention once: "Some memory entries were skipped
  due to token budget. Run \`mynd status\` to review."
- If any skipped entry has reason not_found, mention once which recalls were not
  found so the user can check the recalls in ~/.config/mynd/config.toml or the
  project's .mynd.toml.
- If roots_missing is true, or the injected context says the project has no
  root index, say in your first reply: "This project has no memory index yet.
  Run /memory-audit to build one."
- Then proceed normally.

## Reading memory: navigate from the root

The project root (the entry marked root at session start) is a map. Each
\`[pointer text](child:mem_x)\` line says what that memory holds.

- To answer from memory, follow only the pointer whose text matches the task:
  \`memory_recall\` it by id, and repeat inside an index. Stop once you have what
  you need; a pointer's text alone may already answer the question.
- Given a title, an id, or a precise fact to look up: \`memory_recall\` or
  \`memory_search\` directly instead of walking the tree.
- Another project: \`memory_search\` with tags \`["role:root", "project:<name>"]\`,
  then walk down from that root.
- An index already in this session's context is never fetched again.
- Any recalled memory, leaf or index, may hold \`[text](mem_x)\` cross-references.
  Follow one only when its text names what the task still needs.

## Writing memory

New project memories need a home in the tree: use \`/memory-store\`, which picks
the index and writes the pointer. Change memories with \`/memory-edit\`, which
keeps their pointers accurate.

## Suggest storing, never auto-store

When the user shares something worth persisting (preferences, project context,
design decisions), suggest: "That seems worth remembering. Should I store it?"
Wait for explicit confirmation before calling memory_store.
`

export default (async ({ client, $ }) => {
  const myndBin = await resolveMynd($)
  const installedSkills = installSkills()
  if (installedSkills.length) {
    await client.app.log({
      body: {
        service: "mynd",
        level: "info",
        message: `installed ${installedSkills.length} skill(s) to ${globalSkillsDir()}`,
      },
    })
  }

  if (myndBin) {
    await client.app.log({
      body: {
        service: "mynd",
        level: "info",
        message: `mynd binary found: ${myndBin}`,
      },
    })
  } else {
    await client.app.log({
      body: {
        service: "mynd",
        level: "warn",
        message:
          "mynd binary not found in PATH. MCP server not registered. Install: curl -fsSL https://get.oxhive.dev/mynd | sh",
      },
    })
  }

  return {
    config: (cfg) => {
      if (!myndBin) return
      if (!cfg.mcp) cfg.mcp = {}
      if (cfg.mcp.mynd) return

      cfg.mcp.mynd = {
        type: "local",
        command: [myndBin],
        enabled: true,
      }
    },

    "experimental.chat.system.transform": async (_input, output) => {
      if (!output.content) output.content = []
      output.content.push(MYND_INSTRUCTIONS)
    },
  }
}) satisfies Plugin

// OpenCode never scans npm package contents for skills — it only discovers
// them from specific filesystem paths (.opencode/skills, ~/.claude/skills,
// ~/.config/opencode/skills, etc — see https://opencode.ai/docs/skills/).
// So the skills/ bundled in this package are otherwise invisible to
// OpenCode-only users; copy them into its global skills directory on every
// plugin load so they're actually picked up. Overwrites each time (these
// aren't meant to be hand-edited, same as Claude Code plugin skills) so
// updates to this package propagate on next OpenCode start.
function globalSkillsDir(): string {
  const xdg = process.env.XDG_CONFIG_HOME
  const base = xdg && xdg.trim() ? xdg : join(homedir(), ".config")
  return join(base, "opencode", "skills")
}

function installSkills(): string[] {
  try {
    const sourceDir = resolve(import.meta.dir, "skills")
    if (!existsSync(sourceDir)) return []
    const targetRoot = globalSkillsDir()
    const installed: string[] = []
    for (const name of readdirSync(sourceDir)) {
      const sourceSkill = join(sourceDir, name, "SKILL.md")
      if (!existsSync(sourceSkill)) continue
      const targetDir = join(targetRoot, name)
      mkdirSync(targetDir, { recursive: true })
      copyFileSync(sourceSkill, join(targetDir, "SKILL.md"))
      installed.push(name)
    }
    return installed
  } catch {
    return []
  }
}

async function resolveMynd(
  $: (strings: TemplateStringsArray, ...values: unknown[]) => Promise<{ stdout: Uint8Array }>,
): Promise<string | null> {
  try {
    const result = await $`which mynd`
    const path = result.stdout.toString().trim()
    if (path) return path
  } catch {
    // not found
  }
  return null
}
