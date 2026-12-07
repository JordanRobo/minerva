#!/usr/bin/env bash
# Teardown for the goals-restyle seed (scripts/seed/goals.sh): deletes every
# goal and milestone whose title starts with "Seed". Goals first (their link
# rows and progress history cascade), then milestones (tasks survive unlinked).
# The seed viewer user is left in place (the API deactivates, never deletes).
set -euo pipefail
API=http://localhost:3000/api
JAR=$(mktemp)
trap 'rm -f "$JAR"' EXIT

curl -s -c "$JAR" -H 'content-type: application/json' \
  -d '{"email":"admin@example.com","password":"password_123"}' \
  "$API/auth/login" >/dev/null

del() { # kind ids...
  local kind=$1; shift
  for id in "$@"; do
    code=$(curl -s -o /dev/null -w '%{http_code}' -b "$JAR" -X DELETE "$API/$kind/$id")
    echo "  DELETE $kind/$id -> $code"
  done
}

mapfile -t GOAL_IDS < <(curl -s -b "$JAR" "$API/goals?q=Seed&limit=200" | jq -r '.items[].id')
mapfile -t MILE_IDS < <(curl -s -b "$JAR" "$API/milestones?q=Seed&limit=200" | jq -r '.items[].id')

echo "Goals: ${#GOAL_IDS[@]}  Milestones: ${#MILE_IDS[@]}"
del goals "${GOAL_IDS[@]}"
del milestones "${MILE_IDS[@]}"

# Verify none remain.
echo "remaining goals:  $(curl -s -b "$JAR" "$API/goals?q=Seed&limit=200" | jq '.total')"
echo "remaining miles:  $(curl -s -b "$JAR" "$API/milestones?q=Seed&limit=200" | jq '.total')"
