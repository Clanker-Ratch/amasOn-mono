#!/usr/bin/env bash
# Logic of .github/workflows/time-tracking.yml. Sourced, not executed.
#
# What it keeps true, so that nobody has to remember it:
#   - an issue has "Estimate (min): N" in its body when it is opened;
#   - when a merged PR closes an issue, the "Time spent: X min" line of the PR
#     becomes "Actual (min): X" in the issue;
#   - both numbers are copied to the "Estimate (min)" and "Actual (min)" fields
#     of the Projects board, when PROJECT_TOKEN is set.
# When a number is missing it only labels the issue and mentions the assignee.
# It never fails a pull request.

MARKER='<!-- time-tracking-check -->'
LABEL='time-tracking-missing'
EST_LABEL='Estimate (min)'
ACT_LABEL='Actual (min)'

# ---------------------------------------------------------------- parsing

# Prints the number that follows "<label>" in an issue body, or nothing.
# Accepts "Estimate (min): 60" and the layout of an issue form
# ("### Estimate (min)", a blank line and the number).
minutes_in_body() {
  local label body="$2"
  label=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
  # Lower-cased first: IGNORECASE is not portable across awk versions.
  printf '%s' "$body" | tr -d '\r' | tr '[:upper:]' '[:lower:]' | awk -v name="$label" '
    {
      if (found == 0 && (i = index($0, name)) > 0) {
        rest = substr($0, i + length(name))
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

# Prints the number on the same line as "Time spent:" in a PR body, or nothing.
# Same line only: the PR template has a heading and a comment with that text.
time_spent_in_pr() {
  printf '%s' "$1" | tr -d '\r' | grep -i -o -E 'time spent:[[:space:]]*\**[0-9]+' | head -1 | grep -o -E '[0-9]+$'
}

# The numbers of the issues a PR closes ("Closes #12", "fixes #3", ...).
closed_issues_in_pr() {
  printf '%s' "$1" | tr -d '\r' | grep -i -o -E '\b(close[sd]?|fix(e[sd])?|resolve[sd]?):?[[:space:]]+#[0-9]+' | grep -o -E '[0-9]+$' | sort -un
}

# Succeeds when the value is a positive whole number.
is_positive() { [[ "$1" =~ ^[0-9]+$ ]] && [ "$1" -gt 0 ]; }

# Last "Actual (min): N" written in a comment of the issue, for issues that
# were closed by hand and not by a PR.
actual_in_comments() {
  local repo="$1" number="$2" text
  text=$(gh api "repos/$repo/issues/$number/comments" --paginate --jq '.[].body' 2>/dev/null || true)
  printf '%s' "$text" | grep -i -o -E 'actual \(min\):[[:space:]]*\**[0-9]+' | tail -1 | grep -o -E '[0-9]+$'
}

# ---------------------------------------------------------- labels, comment

add_label() { gh api -X POST "repos/$1/issues/$2/labels" -f "labels[]=$LABEL" >/dev/null; }
remove_label() { gh api -X DELETE "repos/$1/issues/$2/labels/$LABEL" >/dev/null 2>&1 || true; }

# One comment per issue, edited in place so a repeated check never piles up.
marker_comment_id() {
  gh api "repos/$1/issues/$2/comments" --paginate \
    --jq "[.[] | select(.body | contains(\"$MARKER\"))] | first | .id // empty"
}
upsert_comment() {
  local repo="$1" number="$2" body="$3" id
  id=$(marker_comment_id "$repo" "$number")
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$repo/issues/comments/$id" -f body="$body" >/dev/null
  else
    gh api -X POST "repos/$repo/issues/$number/comments" -f body="$body" >/dev/null
  fi
}

mentions() {
  if [ -z "$1" ]; then printf 'the person who closed it'; return; fi
  printf '%s' "$1" | tr ' ' '\n' | sed 's/^/@/' | paste -sd' ' -
}

# report_missing REPO NUMBER "estimate actual" "logins"
report_missing() {
  local repo="$1" number="$2" missing="$3" who="$4" text=''
  case " $missing " in *" estimate "*) text+=$'- Add `Estimate (min): N` to the issue body.\n';; esac
  case " $missing " in *" actual "*) text+=$'- Put `Time spent: X min` in the body of the PR that closes it (with `Closes #N`), or write `Actual (min): X` in the issue.\n';; esac
  add_label "$repo" "$number"
  upsert_comment "$repo" "$number" "$MARKER
$(mentions "$who"), this issue is missing its time tracking:

${text}
The board fields are filled in by the workflow from those numbers; do not edit them by hand. This label and comment update by themselves. See *Time tracking* in \`CONTRIBUTING.md\`. This check never blocks a merge."
}

# report_ok REPO NUMBER
report_ok() {
  local repo="$1" number="$2" id
  remove_label "$repo" "$number"
  id=$(marker_comment_id "$repo" "$number")
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$repo/issues/comments/$id" -f body="$MARKER
Time tracking is complete. Thank you." >/dev/null
  fi
}

# ------------------------------------------------------------------- board
# Needs PROJECT_TOKEN (a token with the "project" scope), ORG and
# PROJECT_NUMBER. GITHUB_TOKEN cannot reach an organization Project.

board_enabled() { [ -n "${PROJECT_TOKEN:-}" ]; }

# Loads the ids of the project and of its two number fields, once.
board_init() {
  [ -n "${BOARD_PROJECT_ID:-}" ] && return 0
  local out
  out=$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f org="$ORG" -F n="${PROJECT_NUMBER:-1}" -f query='
    query($org:String!,$n:Int!){organization(login:$org){projectV2(number:$n){id
      fields(first:50){nodes{...on ProjectV2Field{id name}}}}}}' \
    --jq '.data.organization.projectV2 | [.id, (.fields.nodes[] | select(.name=="Estimate (min)") | .id), (.fields.nodes[] | select(.name=="Actual (min)") | .id)] | @tsv') || return 1
  IFS=$'\t' read -r BOARD_PROJECT_ID BOARD_EST_FIELD BOARD_ACT_FIELD <<<"$out"
  [ -n "$BOARD_PROJECT_ID" ] && [ -n "$BOARD_EST_FIELD" ] && [ -n "$BOARD_ACT_FIELD" ]
}

# board_set REPO NUMBER "Estimate (min)"|"Actual (min)" VALUE
# Adds the issue to the board if the automation has not yet (adding twice is
# harmless) and sets the number field. A failure only warns: the issue body
# keeps the number and the daily audit retries.
board_set() {
  board_enabled || return 0
  local repo="$1" number="$2" label="$3" value="$4" field node item
  board_init || { echo "::warning::Could not read the board fields"; return 0; }
  [ "$label" = "$EST_LABEL" ] && field="$BOARD_EST_FIELD" || field="$BOARD_ACT_FIELD"
  node=$(gh api "repos/$repo/issues/$number" --jq .node_id) || return 0
  item=$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f project="$BOARD_PROJECT_ID" -f content="$node" -f query='
    mutation($project:ID!,$content:ID!){addProjectV2ItemById(input:{projectId:$project,contentId:$content}){item{id}}}' \
    --jq .data.addProjectV2ItemById.item.id) || { echo "::warning::Could not add #$number to the board"; return 0; }
  GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f project="$BOARD_PROJECT_ID" -f item="$item" -f field="$field" -F value="$value" -f query='
    mutation($project:ID!,$item:ID!,$field:ID!,$value:Float!){updateProjectV2ItemFieldValue(input:{projectId:$project,itemId:$item,fieldId:$field,value:{number:$value}}){projectV2Item{id}}}' \
    >/dev/null || echo "::warning::Could not set $label on #$number"
}

# ----------------------------------------------------------------- handlers

# Appends "Actual (min): X" to the issue body unless it already has one.
write_actual_in_body() {
  local repo="$1" number="$2" body="$3" minutes="$4"
  is_positive "$(minutes_in_body "$ACT_LABEL" "$body")" && return 0
  gh api -X PATCH "repos/$repo/issues/$number" -f body="$body

Actual (min): $minutes" >/dev/null
}

# True when the issue was closed by a commit or PR (the PR job handles those).
closed_by_pr() {
  local n
  n=$(gh api "repos/$1/issues/$2/events" --paginate --jq '[.[] | select(.event=="closed")] | last | .commit_id // empty' 2>/dev/null || true)
  [ -n "$n" ]
}

# handle_issue: an issue was opened, edited, closed or reopened.
# Needs REPO NUMBER STATE STATE_REASON BODY ASSIGNEES EVENT_ACTION.
handle_issue() {
  local est act missing=''
  est=$(minutes_in_body "$EST_LABEL" "$BODY")
  act=$(minutes_in_body "$ACT_LABEL" "$BODY")
  is_positive "$est" || missing+=' estimate'
  is_positive "$est" && board_set "$REPO" "$NUMBER" "$EST_LABEL" "$est"

  if [ "$STATE" = closed ] && [ "$STATE_REASON" = completed ]; then
    # Closed by hand: the number may be in the body or in a closing comment.
    # Closed by a merged PR: handle_pr_merged writes it, so wait for it.
    if ! is_positive "$act" && ! closed_by_pr "$REPO" "$NUMBER"; then
      act=$(actual_in_comments "$REPO" "$NUMBER")
    fi
    if is_positive "$act"; then
      board_set "$REPO" "$NUMBER" "$ACT_LABEL" "$act"
    elif ! closed_by_pr "$REPO" "$NUMBER"; then
      missing+=' actual'
    fi
  fi

  # An open issue nobody has taken yet is still being written: no nagging.
  if [ "$STATE" = open ] && [ -z "$ASSIGNEES" ] && [ "$EVENT_ACTION" != opened ]; then return 0; fi
  if [ -n "$missing" ]; then report_missing "$REPO" "$NUMBER" "$missing" "$ASSIGNEES"; else report_ok "$REPO" "$NUMBER"; fi
}

# handle_pr_merged: a PR was merged. Needs REPO PR_BODY PR_AUTHOR.
handle_pr_merged() {
  local minutes issue body assignees est missing
  minutes=$(time_spent_in_pr "$PR_BODY")
  for issue in $(closed_issues_in_pr "$PR_BODY"); do
    body=$(gh api "repos/$REPO/issues/$issue" --jq '.body // ""') || continue
    assignees=$(gh api "repos/$REPO/issues/$issue" --jq '[.assignees[].login] | join(" ")')
    [ -n "$assignees" ] || assignees="$PR_AUTHOR"
    missing=''
    est=$(minutes_in_body "$EST_LABEL" "$body")
    is_positive "$est" || missing+=' estimate'
    if is_positive "$minutes"; then
      write_actual_in_body "$REPO" "$issue" "$body" "$minutes"
      board_set "$REPO" "$issue" "$ACT_LABEL" "$minutes"
    else
      missing+=' actual'
    fi
    if [ -n "$missing" ]; then report_missing "$REPO" "$issue" "$missing" "$assignees"; else report_ok "$REPO" "$issue"; fi
  done
}

# audit_board: daily. For each closed card in Done, completes the board fields
# from the issue body and labels what is still missing. Needs ORG REPO SINCE.
audit_board() {
  board_enabled || { echo "PROJECT_TOKEN is not set: the board audit is skipped."; return 0; }
  local rows number est act who body e a missing
  rows=$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql --paginate -f org="$ORG" -F n="${PROJECT_NUMBER:-1}" -f query='
    query($org:String!,$n:Int!,$endCursor:String){organization(login:$org){projectV2(number:$n){items(first:100,after:$endCursor){pageInfo{hasNextPage endCursor}nodes{
      status:fieldValueByName(name:"Status"){...on ProjectV2ItemFieldSingleSelectValue{name}}
      est:fieldValueByName(name:"Estimate (min)"){...on ProjectV2ItemFieldNumberValue{number}}
      act:fieldValueByName(name:"Actual (min)"){...on ProjectV2ItemFieldNumberValue{number}}
      content{...on Issue{number state closedAt repository{nameWithOwner} assignees(first:5){nodes{login}}}}}}}}}' \
    --jq '.data.organization.projectV2.items.nodes[]
          | select(.status.name == "Done" and .content.repository.nameWithOwner == env.REPO and .content.state == "CLOSED" and .content.closedAt >= env.SINCE)
          | [.content.number, (.est.number // 0), (.act.number // 0), ([.content.assignees.nodes[].login] | join(" "))] | @tsv')
  while IFS=$'\t' read -r number est act who; do
    [ -n "$number" ] || continue
    body=$(gh api "repos/$REPO/issues/$number" --jq '.body // ""')
    missing=''
    if [ "$est" -le 0 ]; then
      e=$(minutes_in_body "$EST_LABEL" "$body")
      if is_positive "$e"; then board_set "$REPO" "$number" "$EST_LABEL" "$e"; else missing+=' estimate'; fi
    fi
    if [ "$act" -le 0 ]; then
      a=$(minutes_in_body "$ACT_LABEL" "$body")
      is_positive "$a" || a=$(actual_in_comments "$REPO" "$number")
      if is_positive "$a"; then board_set "$REPO" "$number" "$ACT_LABEL" "$a"; else missing+=' actual'; fi
    fi
    if [ -n "$missing" ]; then report_missing "$REPO" "$number" "$missing" "$who"; else report_ok "$REPO" "$number"; fi
  done <<<"$rows"
}
