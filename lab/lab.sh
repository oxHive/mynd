#!/bin/bash
# Local lab: three mynd devices, sqld and Wardn in containers. See the
# README's "Local lab" section. Usage: lab/lab.sh up|restart|check|down
set -euo pipefail
cd "$(dirname "$0")/.."

devices=(laptop:4456 desktop:4556 pi:4656)

die() { echo "lab: $*" >&2; exit 1; }
# A device that accepts a connection but never answers must fail, not hang.
fetch() { curl -fsS --max-time 5 "$@"; }
compose() { podman-compose -p mynd-lab -f lab/compose.yml "$@"; }
memories() { fetch "http://127.0.0.1:$1/api/v1/memories?limit=1000"; }

# Runs a command until it succeeds, for up to $1 seconds.
wait_for() {
  local end=$((SECONDS + $1)); shift
  until "$@" >/dev/null 2>&1; do
    [ "$SECONDS" -lt "$end" ] || return 1
    sleep 1
  done
}

logs() {
  local d
  for d in "${devices[@]}"; do
    echo "--- ${d%:*}, last 30 log lines ---"
    podman logs --tail 30 "mynd-lab-${d%:*}" 2>&1 || true
  done >&2
}

wait_ready() {
  local d port
  for d in "${devices[@]}"; do
    port=${d#*:}
    wait_for 60 fetch --fail-early "http://127.0.0.1:$port/api/v1/status" "http://127.0.0.1:$((port + 3))/" \
      || { logs; die "${d%:*} did not start within 60 s"; }
  done
  wait_for 60 fetch http://127.0.0.1:7788/healthz \
    || { podman logs --tail 30 mynd-lab-wardn >&2 || true; die "wardn did not start within 60 s"; }
}

build_mynd() {
  just dashboard build
  cargo build
}

# Sets WARDN_BIN and wardn_source.
get_wardn() {
  local dir
  if [ -n "${WARDN_VERSION:-}" ]; then
    [[ $WARDN_VERSION =~ ^v[0-9][0-9A-Za-z.-]*$ ]] \
      || die "WARDN_VERSION must be a release tag such as v0.1.0, got '$WARDN_VERSION'"
    dir=$PWD/.lab/wardn/$WARDN_VERSION
    if [ ! -x "$dir/wardn" ]; then
      mkdir -p "$dir"
      curl -fsSL https://get.oxhive.dev/wardn | VERSION=$WARDN_VERSION INSTALL_DIR=$dir sh \
        || die "could not download wardn $WARDN_VERSION"
    fi
    export WARDN_BIN=$dir/wardn
    wardn_source="release $WARDN_VERSION"
  else
    dir=${WARDN_DIR:-../wardn}
    [ -f "$dir/Cargo.toml" ] \
      || die "no wardn checkout at $dir: set WARDN_DIR to one, or WARDN_VERSION to a release"
    dir=$(cd "$dir" && pwd)
    (cd "$dir" && cargo build --bin wardn) || die "could not build wardn in $dir"
    export WARDN_BIN=$dir/target/debug/wardn
    wardn_source="$dir ($(git -C "$dir" rev-parse --abbrev-ref HEAD) $(git -C "$dir" describe --always --dirty))"
  fi
}

# Fails when a host binary can't run in the image, e.g. on an older glibc.
runs_in_image() {
  podman run --rm --security-opt label=disable -v "$1:/bin/probe:ro" \
    --entrypoint /bin/probe localhost/mynd-lab --help >/dev/null \
    || die "$1 does not run in the lab image (see lab/Containerfile)"
}

wardn() { compose run --rm -T wardn "$@"; }

# Invites a member and prints an API key for them.
member_key() {
  local id
  id=$(wardn org invite "$1@lab.test" --role "$2" | grep "$1@lab.test" | cut -f1)
  wardn keys create --member "$id" --name "$1" | grep -o 'wd_[[:alnum:]_-]*'
}

up() {
  # Everything that can fail on a bad build or version comes before `down`,
  # so the old lab survives it.
  get_wardn
  build_mynd
  export MYND_BIN=$PWD/target/debug/mynd
  podman build -q -t localhost/mynd-lab -f lab/Containerfile lab
  runs_in_image "$MYND_BIN"
  runs_in_image "$WARDN_BIN"

  down
  compose up -d sqld
  wardn init --name Lab
  LAPTOP_KEY=$(member_key laptop admin)
  DESKTOP_KEY=$(member_key desktop member)
  export LAPTOP_KEY DESKTOP_KEY
  compose up -d
  wait_ready
  pair
  pi_is_empty

  echo
  echo "Lab is up, with wardn from $wardn_source"
  local d port
  for d in "${devices[@]}"; do
    port=${d#*:}
    printf '  %-8s API http://127.0.0.1:%s   dashboard http://127.0.0.1:%s\n' "${d%:*}" "$port" $((port + 3))
  done
}

# Pairs laptop and desktop the way a user does on two headless devices.
pair() {
  local join
  join=$(podman exec mynd-lab-laptop mynd hive pair | grep -o 'mynd hive join .*') \
    || { logs; die "laptop did not issue a pairing code"; }
  # shellcheck disable=SC2086 # the printed command, split into its words
  podman exec mynd-lab-desktop $join || { logs; die "desktop could not join laptop"; }
}

# Only on a fresh lab: pi can be paired by hand later.
pi_is_empty() {
  local count
  count=$(memories 4656 | jq .count) || { logs; die "pi does not answer"; }
  [ "$count" = 0 ] || die "pi should be empty but has $count memories"
}

restart() {
  local mounted
  podman container exists mynd-lab-laptop || die "there is no lab: use lab-up"
  # The containers keep the binary path they were created with.
  mounted=$(podman inspect mynd-lab-laptop \
    -f '{{range .Mounts}}{{if eq .Destination "/usr/local/bin/mynd"}}{{.Source}}{{end}}{{end}}')
  [ "$mounted" = "$PWD/target/debug/mynd" ] \
    || die "the lab runs $mounted, not this checkout's build: restart from there, or use lab-up here"
  build_mynd
  podman start mynd-lab-sqld mynd-lab-wardn
  podman restart mynd-lab-laptop mynd-lab-desktop mynd-lab-pi
  wait_ready
}

leftovers() {
  podman ps -a --filter name=^mynd-lab- --format '{{.Names}}'
  podman volume ls -q --filter name=^mynd-lab_
}

down() {
  local left
  # podman-compose prints an error for everything that isn't there, and
  # succeeds even when it couldn't remove something.
  [ -n "$(leftovers)" ] || return 0
  compose down -v
  left=$(leftovers)
  [ -z "$left" ] || die "could not remove: $left"
}

hive_ids() { memories "$1" | jq -r '.memories[] | select(.layer != "org") | .id' | sort; }

# Stores a memory on laptop: title, layer.
store() {
  fetch -o /dev/null -H 'content-type: application/json' \
    -d "{\"title\":\"$1\",\"content\":\"Written by lab-check.\",\"tags\":[],\"layer\":\"$2\"}" \
    http://127.0.0.1:4456/api/v1/memories \
    || { logs; die "check failed: laptop refused a memory in layer $2"; }
}

hive_synced() {
  local laptop desktop
  laptop=$(hive_ids 4456) && desktop=$(hive_ids 4556) || return 1
  [ -n "$laptop" ] && [ "$laptop" = "$desktop" ]
}

org_synced() {
  memories 4556 | jq -e --arg t "$1" 'any(.memories[]; .title == $t and .layer == "org")'
}

check() {
  local title
  title="lab-check $(date +%s)-$$"
  # A new one each time: devices that synced earlier still hold the same ids.
  store "$title" workspace
  wait_for 90 hive_synced \
    || { logs; die "check failed: laptop and desktop don't hold the same memories after 90 s"; }
  store "$title" org
  wait_for 60 org_synced "$title" \
    || { logs; die "check failed: an org memory from laptop did not reach desktop within 60 s"; }
  echo "lab-check passed: hive and org sync work"
}

case "${1:-}" in
  up|restart|check|down) "$1" ;;
  *) die "usage: lab/lab.sh up|restart|check|down" ;;
esac
