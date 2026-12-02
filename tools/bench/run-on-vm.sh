#!/usr/bin/env bash
# Start the benchmark orchestrator on the bench VM and return at once.
# Copies tools/bench/vm/*.ps1 and docs/benchmarks/protocol.md to C:\bench\, then runs
# C:\bench\run-bench.ps1 <args> in the console session through start-interactive.ps1.
# Usage: tools/bench/run-on-vm.sh -Phase all -DryRun
# Exit code 1 (nothing started) if the task is still running from an earlier start.
#   env: BENCH_HOST (required, e.g. bench@<vm-address>), BENCH_TASK (scheduled task, default bench-run),
#        BENCH_CONSOLE_LOG (raw console output, default C:\bench\results\run-bench-console.log)
# Progress: ssh "$BENCH_HOST" 'Get-Content -Tail 30 C:\bench\results\run.log' (or <Out>\run.log).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
host="${BENCH_HOST:?set BENCH_HOST, e.g. bench@<vm-address>}"
task="${BENCH_TASK:-bench-run}"
clog="${BENCH_CONSOLE_LOG:-C:\\bench\\results\\run-bench-console.log}"
[ $# -gt 0 ] || { echo "usage: $0 <run-bench.ps1 args, e.g. -Phase all -DryRun>" >&2; exit 2; }

scp -q -o BatchMode=yes "$here"/vm/*.ps1 "$repo/docs/benchmarks/protocol.md" "$host:C:/bench/"

args="$*"
tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
# single-quoted PowerShell strings: double any single quote
q() { printf "%s" "$1" | sed "s/'/''/g"; }
cat > "$tmp" <<PS
& 'C:\\bench\\start-interactive.ps1' -Name '$(q "$task")' -Script 'C:\\bench\\run-bench.ps1' -ScriptArgs '$(q "$args")' -Log '$(q "$clog")'
exit \$LASTEXITCODE
PS
"$here/ssh-run.sh" "$tmp"
