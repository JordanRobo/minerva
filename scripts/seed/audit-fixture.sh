#!/usr/bin/env bash
# Seed fixture for the four page restyle AUDITS (milestones, tasks, admin, home).
# Creates a spread of AUDIT-prefixed rows so live page elements exist for
# computed-style extraction. Idempotent: exits if AUDIT rows already exist.
# Teardown: scripts/seed/audit-teardown.sh (deletes every AUDIT* row).
set -euo pipefail
API=http://localhost:3000/api
JAR=/tmp/audit-seed.jar
OUT=/tmp/audit-ids.json

curl -s -c "$JAR" -H 'content-type: application/json' \
  -d '{"email":"admin@example.com","password":"password_123"}' "$API/auth/login" >/dev/null
api() { local m=$1 p=$2 b=${3:-}; if [ -n "$b" ]; then curl -s -b "$JAR" -X "$m" -H 'content-type: application/json' -d "$b" "$API$p"; else curl -s -b "$JAR" -X "$m" "$API$p"; fi; }

if curl -s -b "$JAR" "$API/milestones?q=AUDIT&limit=1" | jq -e '.total > 0' >/dev/null; then
  echo "Already seeded."; exit 0
fi

PERSON=$(curl -s -b "$JAR" "$API/people" | jq -r '.[0].id')
PAST=2020-01-05; FUTURE=2027-06-30

mkms() { # title target_date_or_empty
  local title=$1 target=$2 body
  if [ -n "$target" ]; then body=$(jq -nc --arg t "$title" --arg d "$target" '{title:$t,description:"Audit fixture row.",target_date:$d}')
  else body=$(jq -nc --arg t "$title" '{title:$t,description:"Audit fixture row."}'); fi
  api POST /milestones "$body" | jq -r .id
}

ALPHA=$(mkms "AUDIT Alpha On Track" "$FUTURE")          # on_track (schedule)
BETA=$(mkms "AUDIT Beta Off Track" "$PAST")             # off_track (past date)
GAMMA=$(mkms "AUDIT Gamma Manual" "")                  # then override at_risk
DELTA=$(mkms "AUDIT Delta Complete" "")                # then all-tasks-done -> complete

# Manual override on Gamma.
api PUT "/milestones/$GAMMA/status-override" '{"status":"at_risk"}' >/dev/null

# Task in Delta, then complete it -> Delta computes Complete.
DELTATASK=$(api POST /tasks "$(jq -nc --arg m "$DELTA" '{title:"AUDIT Delta task",milestone_id:$m,status:"to_do"}')" | jq -r .id)
api PATCH "/tasks/$DELTATASK/status" '{"status":"done"}' >/dev/null

# Two tasks in Alpha (one done) so the milestone row shows a partial fill.
A1=$(api POST /tasks "$(jq -nc --arg m "$ALPHA" '{title:"AUDIT Alpha task one",milestone_id:$m,status:"done"}')" | jq -r .id)
A2=$(api POST /tasks "$(jq -nc --arg m "$ALPHA" '{title:"AUDIT Alpha task two",milestone_id:$m,status:"in_progress"}')" | jq -r .id)

# A task-detail subject with an assignee and a comment.
DETAIL=$(api POST /tasks "$(jq -nc --arg m "$ALPHA" --arg a "$PERSON" '{title:"AUDIT Task Detail",milestone_id:$m,status:"backlog",assignee_id:$a,description:"Audit task-detail fixture with comments and a relation."}')" | jq -r .id)
api POST "/tasks/$DETAIL/comments" '{"body":"Audit comment on the detail task."}' >/dev/null
# A blocked relation: DETAIL is blocked_by A2 (stored canonically as blocks).
api POST "/tasks/$DETAIL/relations" "$(jq -nc --arg o "$A2" '{related_task_id:$o,relation_type:"blocked_by"}')" >/dev/null

# Two goals linking milestones (home composition + milestone LinkedGoals panel).
G1=$(api POST /goals "$(jq -nc '{title:"AUDIT Home Goal One",description:"Links Alpha and Beta.",target_date:"2027-09-30"}')" | jq -r .id)
G2=$(api POST /goals "$(jq -nc '{title:"AUDIT Home Goal Two",description:"Links the complete milestone."}')" | jq -r .id)
api PUT "/goals/$G1/milestones/$ALPHA" >/dev/null
api PUT "/goals/$G1/milestones/$BETA" >/dev/null
api PUT "/goals/$G2/milestones/$DELTA" >/dev/null

jq -n --arg alpha "$ALPHA" --arg beta "$BETA" --arg gamma "$GAMMA" --arg delta "$DELTA" \
      --arg g1 "$G1" --arg g2 "$G2" --arg detail "$DETAIL" \
      '{milestones:{alpha:$alpha,beta:$beta,gamma:$gamma,delta:$delta},goals:{g1:$g1,g2:$g2},task_detail:$detail}' > "$OUT"
echo "Seeded. IDs -> $OUT"; cat "$OUT"
