#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TASK_FILE="${TASK_FILE:-$ROOT/specs/task-queue.md}"
RUN_DIR="${RUN_DIR:-$ROOT/.codex/codex-loop}"
CODEX_BIN="${CODEX_BIN:-codex}"
CODEX_ARGS="${CODEX_ARGS:-}"
MAX_REVISIONS="${MAX_REVISIONS:-2}"

mkdir -p "$RUN_DIR"

WORK_SCHEMA="$RUN_DIR/worker-schema.json"
REVIEW_SCHEMA="$RUN_DIR/review-schema.json"

cat > "$WORK_SCHEMA" <<'JSON'
{
  "type": "object",
  "properties": {
    "task_id": {"type": "string"},
    "status": {"type": "string", "enum": ["done", "needs_review", "blocked"]},
    "summary": {"type": "string"},
    "files_changed": {"type": "array", "items": {"type": "string"}},
    "tests": {"type": "array", "items": {"type": "string"}},
    "followups": {"type": "array", "items": {"type": "string"}}
  },
  "required": ["task_id", "status", "summary", "files_changed", "tests", "followups"],
  "additionalProperties": false
}
JSON

cat > "$REVIEW_SCHEMA" <<'JSON'
{
  "type": "object",
  "properties": {
    "task_id": {"type": "string"},
    "verdict": {"type": "string", "enum": ["accept", "improve", "block"]},
    "notes": {"type": "string"},
    "improvement_prompt": {"type": "string"}
  },
  "required": ["task_id", "verdict", "notes", "improvement_prompt"],
  "additionalProperties": false
}
JSON

next_task() {
  python3 - "$TASK_FILE" <<'PY'
import re, sys
path = sys.argv[1]
for i, line in enumerate(open(path, "r", encoding="utf-8"), 1):
    m = re.match(r"- \[ \] (.+)", line)
    if not m:
        continue
    text = m.group(1).strip()
    task_id = text.split(":", 1)[0].strip()
    print(f"{i}\t{task_id}\t{text}")
    break
PY
}

mark_task() {
  local line_no="$1"
  local state="$2" # one of: ' ', '~', 'x'
  python3 - "$TASK_FILE" "$line_no" "$state" <<'PY'
import re, sys
path, line_no, state = sys.argv[1], int(sys.argv[2]), sys.argv[3]
lines = open(path, "r", encoding="utf-8").read().splitlines()
idx = line_no - 1
if idx < 0 or idx >= len(lines):
    raise SystemExit(f"invalid line: {line_no}")
line = lines[idx]
lines[idx] = re.sub(r"^- \[[ x~]\]", f"- [{state}]", line)
open(path, "w", encoding="utf-8").write("\n".join(lines) + "\n")
PY
}

read_json_field() {
  local file="$1"
  local key="$2"
  python3 - "$file" "$key" <<'PY'
import json, sys
path, key = sys.argv[1], sys.argv[2]
with open(path, "r", encoding="utf-8") as f:
    data = json.load(f)
print(data.get(key, ""))
PY
}

while true; do
  task_line="$(next_task || true)"
  if [[ -z "$task_line" ]]; then
    echo "No pending tasks in $TASK_FILE."
    exit 0
  fi

  IFS=$'\t' read -r line_no task_id task_text <<<"$task_line"
  run_dir="$RUN_DIR/$task_id"
  mkdir -p "$run_dir"

  echo "Starting task: $task_text"
  mark_task "$line_no" "~"

  revision=0
  worker_prompt="You are Codex running headless in the repo root.\n\nTask: $task_text\n\nFollow AGENTS.md instructions. Use the specs in specs/*.md. Make focused changes, update or add tests if needed, and keep output concise. After completing the task, output ONLY JSON that matches the provided schema."

  while true; do
    worker_out="$run_dir/worker-r$revision.json"
    echo "Worker pass $revision..."
    printf "%b" "$worker_prompt" | (cd "$ROOT" && "$CODEX_BIN" exec --sandbox workspace-write --full-auto --output-schema "$WORK_SCHEMA" -o "$worker_out" $CODEX_ARGS -)

    review_out="$run_dir/review-r$revision.json"
    review_prompt="You are a reviewer Codex agent. Review the changes for task: $task_text.\n\nActions:\n- Inspect git status and diff.\n- Verify changes match the specs in specs/*.md.\n- Note missing tests or regressions.\n\nThen output ONLY JSON matching the review schema. If improvements are needed, set verdict=improve and include precise instructions in improvement_prompt."

    echo "Review pass $revision..."
    printf "%b" "$review_prompt" | (cd "$ROOT" && "$CODEX_BIN" exec --sandbox workspace-write --full-auto --output-schema "$REVIEW_SCHEMA" -o "$review_out" $CODEX_ARGS -)

    verdict="$(read_json_field "$review_out" verdict)"
    improvement_prompt="$(read_json_field "$review_out" improvement_prompt)"

    if [[ "$verdict" == "accept" ]]; then
      echo "Accepted: $task_id"
      mark_task "$line_no" "x"
      break
    fi

    if [[ "$verdict" == "improve" && $revision -lt $MAX_REVISIONS ]]; then
      echo "Improvements requested for $task_id"
      revision=$((revision + 1))
      worker_prompt="You are Codex running headless in the repo root.\n\nTask: $task_text\n\nReview feedback:\n$improvement_prompt\n\nApply the feedback. After completing, output ONLY JSON matching the provided schema."
      continue
    fi

    echo "Review verdict '$verdict' for $task_id; stopping loop."
    mark_task "$line_no" " "
    exit 1
  done

done
