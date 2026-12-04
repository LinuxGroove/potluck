# Shared helpers for the snap's hooks, services and commands. Sourced, not run.
#
#   $SNAP/bin                      potluck-players, lemonade and these scripts
#   $SNAP_COMMON/server.key        the Potluck server's AI key (root and the daemon only)
#   $SNAP_COMMON/lemonade.key      the private key for the built-in Lemonade
#   $SNAP_COMMON/lemonade          Lemonade's models and settings
#   $SNAP_COMMON/data              seats' saved places, decision logs, status.json
# shellcheck disable=SC2034
set -euo pipefail

DAEMON_UID=584788
DATA="$SNAP_COMMON/data"

export LC_ALL=C.UTF-8
export PATH="$SNAP/bin:$SNAP/usr/bin:$PATH"
LD_LIBRARY_PATH="$SNAP/usr/lib/$(uname -m)-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export LD_LIBRARY_PATH

log() { echo "$*" >&2; }
fail() { echo "$*" >&2; exit 1; }

cfg() {
  local v
  v="$(snapctl get "$1" 2>/dev/null || true)"
  if [ -z "$v" ]; then echo "${2:-}"; else echo "$v"; fi
}

# The built-in Lemonade's key: made once, never shown.
lemonade_key() {
  local f="$SNAP_COMMON/lemonade.key"
  if [ ! -s "$f" ]; then
    (umask 077; head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n' >"$f")
  fi
  chown "root:$DAEMON_UID" "$f"
  chmod 0640 "$f"
  cat "$f"
}
