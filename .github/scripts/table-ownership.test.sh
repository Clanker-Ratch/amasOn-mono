#!/usr/bin/env bash
# Tests of table-ownership.sh, run by the "Table ownership" job of CI.
# Each case writes a small crate tree and checks the exit code and the message.

set -uo pipefail

SCRIPT="$(cd "$(dirname "$0")" && pwd)/table-ownership.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0

cat >"$WORK/grants.sql" <<'SQL'
INSERT INTO service_account (service) VALUES
  ('shipments-api'),
  ('management-api');
INSERT INTO service_grant (service, table_name, access) VALUES
  ('*', 'event', 'outbox'),
  ('*', 'setting', 'read'),
  ('management-api', 'audit_log', 'append'),
  ('management-api', 'setting', 'owner'),
  ('shipments-api', 'shipment', 'owner'),
  ('shipments-api', 'v_shipment', 'read');
SQL

# check NAME EXPECTED_EXIT EXPECTED_TEXT CRATE FILE_CONTENT
check() {
  local name=$1 expected=$2 text=$3 crate=$4 content=$5 output status
  rm -rf "$WORK/crates"
  mkdir -p "$WORK/crates/$crate/src"
  printf '%s\n' "$content" >"$WORK/crates/$crate/src/lib.rs"
  output=$("$SCRIPT" "$WORK/grants.sql" "$WORK/crates" 2>&1)
  status=$?
  if [[ $status -ne $expected || $output != *"$text"* ]]; then
    echo "FAIL: $name (exit $status, expected $expected)"
    echo "$output" | sed 's/^/    /'
    failed=1
  else
    echo "ok: $name"
  fi
}

check "owner may read and write its tables" 0 "Every service" shipments-api \
  'const A: &str = "SELECT id FROM {prefix}shipment JOIN {prefix}v_shipment USING (id)";
const B: &str = "INSERT INTO {prefix}shipment (id) VALUES (?)";
const C: &str = "UPDATE {prefix}shipment SET status = ?";
const D: &str = "DELETE FROM {prefix}shipment WHERE id = ?";'

check "a table of another service fails" 1 "shipments-api uses table audit_log" shipments-api \
  'const A: &str = "SELECT * FROM {prefix}audit_log";'

check "the error points to the file and line" 1 "src/lib.rs,line=2::" shipments-api \
  '// first line
const A: &str = "SELECT * FROM {prefix}audit_log";'

check "shared rows apply to every account" 0 "Every service" shipments-api \
  'const A: &str = "INSERT INTO {prefix}event (id) VALUES (?)";
const B: &str = "UPDATE {prefix}event SET published_at = NOW()";
const C: &str = "SELECT value FROM {prefix}setting";'

check "writing a read-only table fails" 1 "may not UPDATE table setting" shipments-api \
  'const A: &str = "UPDATE {prefix}setting SET value = ?";'

check "the owner of a shared table may write it" 0 "Every service" management-api \
  'const A: &str = "UPDATE {prefix}setting SET value = ?";'

check "the outbox cannot be deleted" 1 "may not DELETE table event" shipments-api \
  'const A: &str = "DELETE FROM {prefix}event";'

check "an append-only table cannot be updated" 1 "may not UPDATE table audit_log" management-api \
  'const A: &str = "UPDATE {prefix}audit_log SET action = ?";'

check "INSERT IGNORE counts as a write" 1 "may not INSERT table setting" shipments-api \
  'const A: &str = "INSERT IGNORE INTO {prefix}setting VALUES (?)";'

check "a crate without an account may use no table" 1 "simulator uses table setting" simulator \
  'const A: &str = "SELECT value FROM {prefix}setting";'

check "a crate without SQL passes" 0 "Every service" simulator \
  'fn main() {}'

check "the monolith is skipped" 0 "Every service" api \
  'const A: &str = "UPDATE {prefix}audit_log SET action = ?";'

: >"$WORK/empty.sql"
mkdir -p "$WORK/crates"
if "$SCRIPT" "$WORK/empty.sql" "$WORK/crates" >/dev/null 2>&1; then
  echo "FAIL: a grants file without rows must fail"
  failed=1
else
  echo "ok: a grants file without rows fails"
fi

exit $failed
