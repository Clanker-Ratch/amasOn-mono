#!/usr/bin/env bash
# Logic of .github/workflows/time-tracking.yml. Sourced, not executed.
#
# What it keeps true, so that nobody has to remember it:
#   - an issue has "Estimate (min): N" in its body when it is opened;
#   - when an issue is closed by a merged PR, the "Time spent: X min" line of
#     that PR becomes "Actual (min): X" in the issue;
#   - both numbers are copied to the "Estimate (min)" and "Actual (min)" fields
#     of the Projects board, when PROJECT_TOKEN is set.
# When a number is missing it only labels the issue and mentions the assignee.
# It never fails a pull request.

MARKER='<!-- time-tracking-check -->'
LABEL='time-tracking-missing'
EST_LABEL='Estimate (min)'
ACT_LABEL='Actual (min)'
SP_LABEL='Story points'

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

# Prints the sprint named in an issue body ("Sprint: Sprint 3" or the layout of
# an issue form: a "### Sprint" heading and the value below), or nothing.
sprint_in_body() {
  printf '%s' "$1" | tr -d '\r' | awk '
    function trim(v) { gsub(/^[[:space:]*_`]+|[[:space:]*_`]+$/, "", v); return v }
    {
      line = $0; low = tolower(line); sub(/^[[:space:]]*[-*][[:space:]]+/, "", low)
      if (want) {
        if (line ~ /^[[:space:]]*$/) next
        v = trim(line); if (tolower(v) != "no response") print v
        exit
      }
      if (low ~ /^#+[[:space:]]*sprint[[:space:]]*$/) { want = 1; next }
      if (low ~ /^[[:space:]*_`]*sprint[[:space:]*_`]*:/) {
        i = index(line, ":"); v = trim(substr(line, i + 1)); if (v != "") print v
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

# Loads the project and its fields once.
board_init() {
  [ -n "${BOARD_JSON:-}" ] && return 0
  BOARD_JSON=$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f org="$ORG" -F n="${PROJECT_NUMBER:-1}" -f query='
    query($org:String!,$n:Int!){organization(login:$org){projectV2(number:$n){id
      fields(first:50){nodes{
        ...on ProjectV2Field{id name}
        ...on ProjectV2IterationField{id name configuration{iterations{id title startDate duration}}}}}}}}' \
    --jq .data.organization.projectV2) && [ -n "$BOARD_JSON" ]
}

# Id of a field of the board, by name.
board_field() { printf '%s' "$BOARD_JSON" | jq -r --arg n "$1" '.fields.nodes[] | select(.name == $n) | .id' | head -1; }

# Id of the iteration whose title is, or starts with, the given text (case
# ignored), or nothing.
iteration_by_title() {
  printf '%s' "$BOARD_JSON" | jq -r --arg t "$1" \
    '[.fields.nodes[] | select(.name == "Sprint") | .configuration.iterations[]? | select((.title | ascii_downcase) | startswith($t | ascii_downcase))] | sort_by(.startDate) | first | .id // empty'
}

# Id of the iteration (sprint) that contains today, or the latest one that
# started if there are gaps between sprints.
current_iteration() {
  printf '%s' "$BOARD_JSON" | jq -r --arg d "$(date -u +%F)" \
    '[.fields.nodes[] | select(.name == "Sprint") | .configuration.iterations[]? | select(.startDate <= $d)] | sort_by(.startDate) | last | .id // empty'
}

# board_number ITEM FIELD_NAME VALUE: sets a number field.
board_number() {
  local field
  field=$(board_field "$2")
  [ -n "$field" ] || { echo "::warning::The board has no field named $2"; return 0; }
  GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f project="$BOARD_PROJECT_ID" -f item="$1" -f field="$field" -F value="$3" -f query='
    mutation($project:ID!,$item:ID!,$field:ID!,$value:Float!){updateProjectV2ItemFieldValue(input:{projectId:$project,itemId:$item,fieldId:$field,value:{number:$value}}){projectV2Item{id}}}' \
    >/dev/null || echo "::warning::Could not set $2"
}

# board_sync REPO NUMBER ESTIMATE STORY_POINTS ACTUAL [SPRINT_TITLE]
# Puts the issue on the board if the automation has not yet (adding twice is
# harmless), sets the numbers that are given, and sets Sprint: the one named in
# the issue if any, else the iteration that contains today when it is empty. It never writes Status: the board automations
# move the cards. A failure only warns, because the issue keeps the numbers
# and the daily audit retries.
board_sync() {
  board_enabled || return 0
  local repo="$1" number="$2" est="${3:-}" sp="${4:-}" act="${5:-}" title="${6:-}" node item sprint current
  board_init || { echo "::warning::Could not read the board"; return 0; }
  BOARD_PROJECT_ID=$(printf '%s' "$BOARD_JSON" | jq -r .id)
  node=$(gh api "repos/$repo/issues/$number" --jq .node_id) || return 0
  item=$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f project="$BOARD_PROJECT_ID" -f content="$node" -f query='
    mutation($project:ID!,$content:ID!){addProjectV2ItemById(input:{projectId:$project,contentId:$content}){item{id}}}' \
    --jq .data.addProjectV2ItemById.item.id) || { echo "::warning::Could not add #$number to the board"; return 0; }
  is_positive "$est" && board_number "$item" "$EST_LABEL" "$est"
  is_positive "$sp" && board_number "$item" "$SP_LABEL" "$sp"
  is_positive "$act" && board_number "$item" "$ACT_LABEL" "$act"

  # Sprint. A sprint named in the issue wins, so issues created in bulk for the
  # next sprint land in it. Without one, only an empty Sprint is filled in, so
  # a sprint chosen by hand is kept.
  sprint=$(board_field Sprint)
  [ -n "$sprint" ] || return 0
  if [ -n "$title" ]; then
    current=$(iteration_by_title "$title")
    [ -n "$current" ] || { echo "::warning::No sprint called \"$title\" on the board"; return 0; }
  else
    current=$(current_iteration)
    [ -n "$current" ] || return 0
    [ -n "$(GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f item="$item" -f query='
        query($item:ID!){node(id:$item){...on ProjectV2Item{fieldValueByName(name:"Sprint"){...on ProjectV2ItemFieldIterationValue{iterationId}}}}}' \
        --jq '.data.node.fieldValueByName.iterationId // empty')" ] && return 0
  fi
  GH_TOKEN="$PROJECT_TOKEN" gh api graphql -f project="$BOARD_PROJECT_ID" -f item="$item" -f field="$sprint" -f it="$current" -f query='
    mutation($project:ID!,$item:ID!,$field:ID!,$it:String!){updateProjectV2ItemFieldValue(input:{projectId:$project,itemId:$item,fieldId:$field,value:{iterationId:$it}}){projectV2Item{id}}}' \
    >/dev/null || echo "::warning::Could not set Sprint"
}

# ----------------------------------------------------------------- handlers

# Appends "Actual (min): X" to the issue body unless it already has one.
write_actual_in_body() {
  local repo="$1" number="$2" body="$3" minutes="$4"
  is_positive "$(minutes_in_body "$ACT_LABEL" "$body")" && return 0
  gh api -X PATCH "repos/$repo/issues/$number" -f body="$body

Actual (min): $minutes" >/dev/null
}

# The commit that closed the issue (a merged PR leaves one), or nothing.
closing_commit() {
  gh api "repos/$1/issues/$2/events" --paginate --jq '[.[] | select(.event=="closed")] | last | .commit_id // empty' 2>/dev/null || true
}

# "Time spent" of the PR that closed the issue, or nothing. The PR is found
# from the closing commit, so no event of the PR itself is needed (the
# pull_request_target trigger is restricted on public repositories).
time_spent_of_closing_pr() {
  local repo="$1" commit body
  commit=$(closing_commit "$repo" "$2")
  [ -n "$commit" ] || return 0
  body=$(gh api "repos/$repo/commits/$commit/pulls" --jq '[.[] | select(.merged_at != null)] | first | .body // ""' 2>/dev/null || true)
  time_spent_in_pr "$body"
}

# handle_issue: an issue was opened, edited, closed or reopened, or got a
# comment. Needs REPO NUMBER STATE STATE_REASON BODY ASSIGNEES EVENT_ACTION.
handle_issue() {
  local est sp act='' missing=''
  est=$(minutes_in_body "$EST_LABEL" "$BODY")
  sp=$(minutes_in_body "$SP_LABEL" "$BODY")
  is_positive "$est" || missing+=' estimate'

  if [ "$STATE" = closed ] && [ "$STATE_REASON" = completed ]; then
    act=$(minutes_in_body "$ACT_LABEL" "$BODY")
    if ! is_positive "$act"; then
      # Closed by a merged PR: its "Time spent". Closed by hand: a comment.
      act=$(time_spent_of_closing_pr "$REPO" "$NUMBER")
      if is_positive "$act"; then
        write_actual_in_body "$REPO" "$NUMBER" "$BODY" "$act"
      else
        act=$(actual_in_comments "$REPO" "$NUMBER")
      fi
    fi
    is_positive "$act" || missing+=' actual'
  fi
  board_sync "$REPO" "$NUMBER" "$est" "$sp" "$act" "$(sprint_in_body "$BODY")"

  # An open issue nobody has taken yet is still being written: no nagging.
  if [ "$STATE" = open ] && [ -z "$ASSIGNEES" ] && [ "$EVENT_ACTION" != opened ]; then return 0; fi
  if [ -n "$missing" ]; then report_missing "$REPO" "$NUMBER" "$missing" "$ASSIGNEES"; else report_ok "$REPO" "$NUMBER"; fi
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
      if is_positive "$e"; then board_sync "$REPO" "$number" "$e" "$(minutes_in_body "$SP_LABEL" "$body")" "" "$(sprint_in_body "$body")"; else missing+=' estimate'; fi
    fi
    if [ "$act" -le 0 ]; then
      a=$(minutes_in_body "$ACT_LABEL" "$body")
      if ! is_positive "$a"; then
        # The closing PR may not have been readable yet when the issue closed.
        a=$(time_spent_of_closing_pr "$REPO" "$number")
        is_positive "$a" && write_actual_in_body "$REPO" "$number" "$body" "$a"
      fi
      is_positive "$a" || a=$(actual_in_comments "$REPO" "$number")
      if is_positive "$a"; then board_sync "$REPO" "$number" "" "" "$a"; else missing+=' actual'; fi
    fi
    if [ -n "$missing" ]; then report_missing "$REPO" "$number" "$missing" "$who"; else report_ok "$REPO" "$number"; fi
  done <<<"$rows"
}

# check_pr_link: every PR must close an issue. Labels and comments the PR when
# it has no "Closes #N"; never fails. Needs REPO NUMBER PR_BODY PR_AUTHOR BASE.
check_pr_link() {
  local marker='<!-- pr-link-check -->' label='no-linked-issue' id
  # Release PRs (dev to main) and bots have no issue of their own.
  [ "$BASE" = dev ] || return 0
  case "$PR_AUTHOR" in *"[bot]") return 0;; esac
  id=$(gh api "repos/$REPO/issues/$NUMBER/comments" --paginate --jq "[.[] | select(.body | contains(\"$marker\"))] | first | .id // empty")
  if [ -n "$(closed_issues_in_pr "$PR_BODY")" ]; then
    gh api -X DELETE "repos/$REPO/issues/$NUMBER/labels/$label" >/dev/null 2>&1 || true
    [ -n "$id" ] && gh api -X PATCH "repos/$REPO/issues/comments/$id" -f body="$marker
This PR closes an issue. Thank you." >/dev/null
    return 0
  fi
  gh api -X POST "repos/$REPO/issues/$NUMBER/labels" -f "labels[]=$label" >/dev/null
  local text="$marker
@$PR_AUTHOR, every PR must close an issue. Add \`Closes #N\` to the description, where N is the issue it solves (open one first if there is none, after searching that it does not exist). The merge is not blocked; the issue gets its actual time from the \`Time spent\` line of this PR."
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$REPO/issues/comments/$id" -f body="$text" >/dev/null
  else
    gh api -X POST "repos/$REPO/issues/$NUMBER/comments" -f body="$text" >/dev/null
  fi
}
