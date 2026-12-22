#!/bin/bash
# Starts one lab device: its own keyring, config and seed data on the first
# start, then `mynd up`.
# PORT: API port. SEED: seed file, optional. WARDN_KEY: joins the org, optional.
set -euo pipefail
umask 077 # config.toml and the keyring hold keys

[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || exec dbus-run-session -- "$0"

mkdir -p ~/.cache ~/.local/share/keyrings ~/.config/mynd
printf lab | gnome-keyring-daemon --unlock --components=secrets >/dev/null

config=~/.config/mynd/config.toml
if [ ! -e "$config" ]; then
  if [ -n "${SEED:-}" ]; then
    # Ages are relative, so the growth chart always has recent history.
    jq '.memories |= map(.created_at = ((now - .days_ago * 86400) | floor) | del(.days_ago))' \
      "$SEED" >/tmp/seed.json
    mynd data import /tmp/seed.json
  fi
  cat >/tmp/config.toml <<EOF
[server]
host = "0.0.0.0"
port = $PORT

[dashboard]
port = $((PORT + 3))

[update]
enabled = false

[hive]
enabled = true
sync_interval_seconds = 5
ping_interval_seconds = 5
EOF
  if [ -n "${WARDN_KEY:-}" ]; then
    # shortcut: written straight to the keyring, use `mynd org connect` once #226 adds it
    printf %s "$WARDN_KEY" | secret-tool store --label=mynd-wardn \
      service mynd-wardn username http://wardn:7787
    cat >>/tmp/config.toml <<EOF

[org_sync]
enabled = true
remote_url = "http://sqld:8080"
api_key = "lab"
interval_seconds = 5
wardn_url = "http://wardn:7787"
EOF
  fi
  # Last, so an interrupted first start is retried.
  mv /tmp/config.toml "$config"
fi

# Published ports don't arrive from localhost, and mynd refuses its pairing
# endpoints to anything else. Publish these forwarders instead.
for port in "$PORT" "$((PORT + 3))"; do
  socat "TCP-LISTEN:$((port + 10000)),fork,reuseaddr" "TCP:127.0.0.1:$port" &
done

exec mynd up --headless --plain
