#!/usr/bin/env bash
# Helpers for .github/workflows/time-tracking.yml. Sourced, not executed.
# The check only labels and comments: it never fails a pull request.

MARKER='<!-- time-tracking-check -->'
LABEL='time-tracking-missing'

# Prints the minutes found after "<name> (min)" in an issue body, or nothing.
# Accepts "Estimate (min): 60" and the heading of the issue form
# ("### Estimate (min)" followed by the number on the next line).
minutes_in_body() {
  local name="$1" body="$2"
  # Lower-cased first: IGNORECASE is not portable across awk versions.
  name=$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')
  printf '%s' "$body" | tr -d '\r' | tr '[:upper:]' '[:lower:]' | awk -v name="$name" '
    {
      if (found == 0 && match($0, name " \\(min\\)")) {
        rest = substr($0, RSTART + RLENGTH)
        found = 1
        if (match(rest, /[0-9]+/)) { print substr(rest, RSTART, RLENGTH); exit }
        next
      }
      if (found == 1) {
        if ($0 ~ /^[[:space:]]*$/) next
        if (match($0, /^[[:space:]*_`]*[0-9]+/)) {
          v = substr($0, RSTART, RLENGTH); gsub(/[^0-9]/, "", v); print v
        }
        exit
      }
    }'
}

# Succeeds when the value is a positive whole number.
is_positive() { [[ "$1" =~ ^[0-9]+$ ]] && [ "$1" -gt 0 ]; }

# add_label REPO NUMBER, remove_label REPO NUMBER: both are idempotent.
add_label() { gh api -X POST "repos/$1/issues/$2/labels" -f "labels[]=$LABEL" >/dev/null; }
remove_label() { gh api -X DELETE "repos/$1/issues/$2/labels/$LABEL" >/dev/null 2>&1 || true; }

# upsert_comment REPO NUMBER BODY: one comment per issue, edited in place so a
# repeated check never piles up messages.
upsert_comment() {
  local repo="$1" number="$2" body="$3" id
  id=$(gh api "repos/$repo/issues/$number/comments" --paginate \
    --jq "[.[] | select(.body | contains(\"$MARKER\"))] | first | .id // empty")
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$repo/issues/comments/$id" -f body="$body" >/dev/null
  else
    gh api -X POST "repos/$repo/issues/$number/comments" -f body="$body" >/dev/null
  fi
}

# mentions "login1 login2" -> "@login1 @login2", or a neutral text when empty.
mentions() {
  if [ -z "$1" ]; then printf 'the person who closed it'; return; fi
  printf '%s' "$1" | tr ' ' '\n' | sed 's/^/@/' | paste -sd' ' -
}

# missing_text "estimate actual" -> bullet list for the comment.
missing_text() {
  local out=''
  case " $1 " in *" estimate "*) out+=$'- `Estimate (min): N` in the issue and the `Estimate (min)` field of its card.\n';; esac
  case " $1 " in *" actual "*) out+=$'- `Actual (min): N` in the issue and the `Actual (min)` field of its card.\n';; esac
  printf '%s' "$out"
}

# report_missing REPO NUMBER "estimate actual" "logins"
report_missing() {
  local repo="$1" number="$2" missing="$3" who="$4"
  add_label "$repo" "$number"
  upsert_comment "$repo" "$number" "$MARKER
$(mentions "$who"), this issue is missing its time tracking:

$(missing_text "$missing")
Edit the issue (and the board card) and this label and comment update by themselves. See *Time tracking* in \`CONTRIBUTING.md\`. This check never blocks a merge."
}

# report_ok REPO NUMBER: removes the label and marks the comment as resolved
# when there is one.
report_ok() {
  local repo="$1" number="$2" id
  remove_label "$repo" "$number"
  id=$(gh api "repos/$repo/issues/$number/comments" --paginate \
    --jq "[.[] | select(.body | contains(\"$MARKER\"))] | first | .id // empty")
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$repo/issues/comments/$id" \
      -f body="$MARKER
Time tracking is complete. Thank you." >/dev/null
  fi
}
