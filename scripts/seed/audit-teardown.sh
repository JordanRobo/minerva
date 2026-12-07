#!/usr/bin/env bash
# Teardown for the audit seed (scripts/seed/audit-fixture.sh): deletes every
# AUDIT-prefixed task, goal and milestone. Tasks first (comments/relations
# cascade), then goals (link rows + history cascade), then milestones.
set -euo pipefail
API=http://localhost:3000/api
JAR=$(mktemp)
trap 'rm -f "$JAR"' EXIT

curl -s -c "$JAR" -H 'content-type: application/json' \
  -d '{"email":"admin@example.com","password":"password_123"}' "$API/auth/login" >/dev/null

del() { local kind=$1; shift; for id in "$@"; do
  code=$(curl -s -o /dev/null -w '%{http_code}' -b "$JAR" -X DELETE "$API/$kind/$id"); echo "  DELETE $kind/$id -> $code"; done; }

mapfile -t TASK_IDS < <(curl -s -b "$JAR" "$API/tasks?q=AUDIT&limit=200" | jq -r '.items[].id')
mapfile -t GOAL_IDS < <(curl -s -b "$JAR" "$API/goals?q=AUDIT&limit=200" | jq -r '.items[].id')
mapfile -t MILE_IDS < <(curl -s -b "$JAR" "$API/milestones?q=AUDIT&limit=200" | jq -r '.items[].id')

echo "Tasks: ${#TASK_IDS[@]}  Goals: ${#GOAL_IDS[@]}  Milestones: ${#MILE_IDS[@]}"
del tasks "${TASK_IDS[@]}"
del goals "${GOAL_IDS[@]}"
del milestones "${MILE_IDS[@]}"

echo "remaining: tasks=$(curl -s -b "$JAR" "$API/tasks?q=AUDIT&limit=200" | jq '.total') goals=$(curl -s -b "$JAR" "$API/goals?q=AUDIT&limit=200" | jq '.total') miles=$(curl -s -b "$JAR" "$API/milestones?q=AUDIT&limit=200" | jq '.total')"
