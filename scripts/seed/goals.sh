#!/usr/bin/env bash
# Seed data for the goals-restyle verification. Idempotent guard: exits early
# if the seed goals already exist (re-running would trip the invite/login
# limiters for nothing).
set -euo pipefail
API=http://localhost:3000/api
JAR=/tmp/minerva-seed.jar
OUT=/tmp/seed-ids.json

login() {
  curl -s -c "$JAR" -H 'content-type: application/json' \
    -d '{"email":"admin@example.com","password":"password_123"}' \
    "$API/auth/login" >/dev/null
}

# Guard: already seeded?
login
if curl -s -b "$JAR" "$API/goals?q=Seed%20Multi%20Sum" | jq -e '.total > 0' >/dev/null; then
  echo "Already seeded."
  curl -s -b "$JAR" "$API/goals?q=Seed" | jq -r '.items[] | "\(.title) \(.id) status=\(.status) src=\(.status_source) pct=\(.percent_complete) tasks=\(.task_counts.done)/\(.task_counts.total) miles=\(.milestone_count)"'
  exit 0
fi

api() { # method path [json]
  local m=$1 p=$2 body=${3:-}
  if [ -n "$body" ]; then
    curl -s -b "$JAR" -X "$m" -H 'content-type: application/json' -d "$body" "$API$p"
  else
    curl -s -b "$JAR" -X "$m" "$API$p"
  fi
}

mk_milestone() { # title
  api POST /milestones "$(jq -nc --arg t "$1" '{title:$t}')" | jq -r .id
}
mk_task() { # milestone_id title status
  api POST /tasks "$(jq -nc --arg m "$1" --arg t "$2" --arg s "$3" '{milestone_id:$m,title:$t,status:$s}')" >/dev/null
}
mk_goal() { # title
  api POST /goals "$(jq -nc --arg t "$1" '{title:$t}')" | jq -r .id
}

M1=$(mk_milestone "Seed Alpha One")
mk_task "$M1" "Alpha task one" done
mk_task "$M1" "Alpha task two" done
mk_task "$M1" "Alpha task three" done
mk_task "$M1" "Alpha task four" to_do

M2=$(mk_milestone "Seed Beta Two")
mk_task "$M2" "Beta task one" done
mk_task "$M2" "Beta task two" done

M3=$(mk_milestone "Seed Gamma Three")
mk_task "$M3" "Gamma task one" to_do

G1=$(mk_goal "Seed Multi Sum")
G2=$(mk_goal "Seed Zero Tasks")
G3=$(mk_goal "Seed All Done Only")
G4=$(mk_goal "Seed Delete Scratch")

api PUT "/goals/$G1/milestones/$M1" >/dev/null
api PUT "/goals/$G1/milestones/$M2" >/dev/null
api PUT "/goals/$G3/milestones/$M2" >/dev/null

# Manual override on G1 (pin at_risk) and an owner.
api PUT "/goals/$G1/status-override" '{"status":"at_risk"}' >/dev/null
ADMIN_ID=$(api GET /people | jq -r '.[] | select(.display_name=="Jordan Robinson") | .id')
api PUT "/goals/$G1/owner" "$(jq -nc --arg u "$ADMIN_ID" '{owner_id:$u}')" >/dev/null

# Read-only seed user.
INV=$(api POST /invites '{"email":"viewer@seed.test","role":"read_only"}')
LINK=$(echo "$INV" | jq -r .link)
TOKEN=$(echo "$LINK" | sed -n 's/.*token=\([^&"]*\).*/\1/p')
if [ -z "$TOKEN" ]; then echo "invite link shape unexpected: $LINK" >&2; exit 1; fi
curl -s -c /tmp/minerva-viewer.jar -H 'content-type: application/json' \
  -d "$(jq -nc --arg t "$TOKEN" '{token:$t,password:"password_123"}')" \
  "$API/auth/accept-invite" >/dev/null

jq -n --arg m1 "$M1" --arg m2 "$M2" --arg m3 "$M3" --arg g1 "$G1" --arg g2 "$G2" --arg g3 "$G3" --arg g4 "$G4" \
  '{m1:$m1,m2:$m2,m3:$m3,g1:$g1,g2:$g2,g3:$g3,g4:$g4}' > "$OUT"
echo "Seeded. ids -> $OUT"
cat "$OUT"
echo "--- list check ---"
api GET "/goals?q=Seed&limit=50" | jq -r '.items[] | "\(.title): status=\(.status) src=\(.status_source) auto=\(.automatic_status) pct=\(.percent_complete) tasks=\(.task_counts.done)/\(.task_counts.total) miles=\(.milestone_count)"'
