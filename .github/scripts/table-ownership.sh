#!/usr/bin/env bash
# Logic of the "Table ownership" job of .github/workflows/ci.yml (#287).
#
# ADR 0009: each service uses only its own tables, with its own database
# account. The grants of those accounts are listed once, in the service_grant
# rows of docs/database/0011_add_service_database_users.sql. This script reads
# that list and fails when a service crate writes a table name ({prefix}name)
# it has no grant for, or writes to a table it may only read.
#
# A crate is checked under its directory name (crates/shipments-api is the
# shipments-api service). A crate with no account in the list, such as the
# simulator, may use no table at all. Only these crates are skipped:
#   - api: the monolith every service is being extracted from. Until #286
#     renames it management-api, it still uses every table.
#
# Usage: table-ownership.sh [GRANTS_SQL] [CRATES_DIR]

set -euo pipefail

GRANTS_SQL=${1:-docs/database/0011_add_service_database_users.sql}
CRATES_DIR=${2:-crates}
SKIPPED_CRATES=(api)

# Prints "service table access" for every row of service_grant.
grant_rows() {
  sed -nE "s/^[[:space:]]*\('([a-z*-]+)', '([a-z_]+)', '(owner|append|outbox|read)'\)[,;].*/\1 \2 \3/p" "$GRANTS_SQL"
}

# Prints the services that have a database account (rows of service_account).
service_accounts() {
  sed -nE "s/^[[:space:]]*\('([a-z-]+)'\)[,;].*/\1/p" "$GRANTS_SQL"
}

# Prints the SQL verbs an access allows.
allowed_verbs() {
  case "$1" in
    owner) echo "SELECT INSERT UPDATE DELETE" ;;
    append) echo "SELECT INSERT" ;;
    outbox) echo "SELECT INSERT UPDATE" ;;
    read) echo "SELECT" ;;
  esac
}

# Prints "table verbs..." for each table the service may use.
grants_of() {
  local service=$1 has_account=0
  service_accounts | grep -qx "$service" && has_account=1
  grant_rows | while read -r owner table access; do
    if [[ $owner == "$service" || ($owner == '*' && $has_account == 1) ]]; then
      echo "$table $(allowed_verbs "$access")"
    fi
  done
}

# Prints "file:line:VERB:table" for each table a crate names. VERB is the
# write that comes right before the name (INSERT INTO, UPDATE, DELETE FROM,
# REPLACE INTO) or SELECT for any other use, such as FROM and JOIN.
table_uses() {
  grep -rnoE --include='*.rs' --include='*.sql' \
    '((INSERT|REPLACE)[[:space:]]+(IGNORE[[:space:]]+)?INTO|UPDATE|DELETE[[:space:]]+FROM)?[[:space:]]*\{prefix\}[a-z_]+' "$1" |
    awk -F: '{
      use = substr($0, length($1) + length($2) + 3)
      verb = "SELECT"
      if (use ~ /^(INSERT|REPLACE)/) verb = "INSERT"
      else if (use ~ /^UPDATE/) verb = "UPDATE"
      else if (use ~ /^DELETE/) verb = "DELETE"
      sub(/.*\{prefix\}/, "", use)
      print $1 ":" $2 ":" verb ":" use
    }'
}

main() {
  if [[ -z $(grant_rows) ]]; then
    echo "No service_grant rows found in $GRANTS_SQL" >&2
    return 2
  fi
  local failures=0 crate service grants file line verb table allowed
  for crate in "$CRATES_DIR"/*/; do
    service=$(basename "$crate")
    [[ " ${SKIPPED_CRATES[*]} " == *" $service "* ]] && continue
    grants=$(grants_of "$service")
    while IFS=: read -r file line verb table; do
      [[ -z $table ]] && continue
      allowed=$(awk -v t="$table" '$1 == t { $1 = ""; print }' <<<"$grants")
      if [[ -z $allowed ]]; then
        echo "::error file=$file,line=$line::$service uses table $table, which belongs to another service (ADR 0009). Get the data from an event, or move the table in $GRANTS_SQL."
        failures=$((failures + 1))
      elif [[ " $allowed " != *" $verb "* ]]; then
        echo "::error file=$file,line=$line::$service may not $verb table $table: its grant only allows$allowed (ADR 0009)."
        failures=$((failures + 1))
      fi
    done < <(table_uses "$crate")
  done
  if ((failures > 0)); then
    echo "$failures use(s) of tables outside the grants of $GRANTS_SQL." >&2
    return 1
  fi
  echo "Every service uses only the tables it has a grant for."
}

main
