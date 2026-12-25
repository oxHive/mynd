# Mynd: mynd

This project's memory lives in Mynd under project `mynd`: decisions and
context are stored there, not in this repo. If the Mynd tools are available,
session start loads its root index; follow the root's pointers for detail.
Without them, ignore this.
Suggest storing any new architectural decisions made during this session.

## Testing in the lab

`just lab-up` runs several real mynd devices in containers (README, "Local lab").
After changing Hive, sync, org, storage, server or dashboard code, and once the
unit tests pass, test the change there before calling it done:

- If there is a lab, even a stopped one (`podman ps -a --filter name=mynd-lab`),
  use `just lab-restart`: it loads your build and keeps the data. It refuses if
  the lab was started from another checkout. `just lab-up` wipes the lab, so ask
  first unless you started it. If there is none, use `just lab-up`.
- Run `just lab-check`, then exercise the change itself: REST and MCP (`/mcp`) on
  ports 4456 (laptop), 4556 (desktop) and 4656 (pi), dashboards on 4459, 4559 and
  4659, the CLI through `podman exec mynd-lab-laptop mynd ...`.
- There is one lab per machine. Don't use it from two sessions at once.
- Run `just lab-down` when finished, only if you started the lab.

## Dashboard source of truth

The dashboard design lives in https://claude.ai/artifact/S7Z4Bnzfcscc1Du9nBmPya. When it disagrees with `dashboard/`, the design wins.

- Prototype page: "Mynd Dashboard" (`project/hivemind/HiveMind Dashboard.html`).
- Changes made after the Vue handoff: `project/design_handoff_dashboard/CHANGELOG.md` (also the "Changelog" page), entries `MYND-###`. Each entry is tracked as a GitHub issue titled `dashboard: ... (MYND-###)`. Put the entry ID in the commit message when you apply one.
- Shared tokens come from the OxHive design system: `dashboard/src/oxhive-tokens.css` copies `project/_ds/.../colors_and_type.css`, which holds the values from `project/tokens.json` in the OxHive Design System artifact (https://claude.ai/artifact/Y6XC5Fi7JjQ2NLuaz4UwYM). Neither copy updates by itself, so change a shared token in this order: (1) `project/tokens.json` in the OxHive Design System artifact, the source of truth, and `project/tokens.css`, which is generated from it; (2) the copy in the dashboard design; (3) `oxhive-tokens.css`. `dashboard/src/style.css` refers to these tokens and holds only what the design system lacks, such as most dark values.
- The handoff's Vue files use TypeScript, Tailwind v3 and `components/ui/`, `views/<area>/`. This repo uses JS, Tailwind v4 (`dashboard/src/style.css`) and `components/shared/`, `components/<area>/`. Map the paths; don't copy the structure.
- Read the artifact with the Artifact tool (`action: "read"`, `path: "project/..."`), never a web fetch.
