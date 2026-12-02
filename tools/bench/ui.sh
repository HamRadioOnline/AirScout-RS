#!/usr/bin/env bash
# Run ui.ps1 actions in the VM console session and fetch the last screenshot named in them.
# Usage: tools/bench/ui.sh "click 10 10; wait 2; shot x" [local-dir]
set -euo pipefail
host="${BENCH_HOST:?set BENCH_HOST, e.g. bench@<vm-address>}"; out="${2:-.}"
acts="$1"; shot=$(printf '%s' "$acts" | grep -o 'shot [A-Za-z0-9_-]*' | tail -1 | cut -d' ' -f2 || true)
tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
cat > "$tmp" <<PS
Remove-Item C:\\bench\\results\\ui.done -ErrorAction SilentlyContinue
Set-Content -Encoding utf8 C:\\bench\\results\\ui.actions @'
$acts
'@
& C:\\bench\\start-interactive.ps1 -Name bench-ui -Script C:\\bench\\ui.ps1 -Log C:\\bench\\results\\ui.log | Out-Null
PS
"$(dirname "$0")/ssh-run.sh" "$tmp" >/dev/null
until ssh -o BatchMode=yes "$host" 'Test-Path C:\bench\results\ui.done' 2>/dev/null | grep -q True; do sleep 1; done
ssh -o BatchMode=yes "$host" 'Get-Content C:\bench\results\ui.log'
if [ -n "$shot" ]; then scp -q "$host:C:/bench/shots/$shot.png" "$out/$shot.png" && echo "$out/$shot.png"; fi
