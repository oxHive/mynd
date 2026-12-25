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
