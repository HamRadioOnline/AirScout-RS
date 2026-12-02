#!/usr/bin/env bash
# Run a local PowerShell script on the bench VM (Windows PowerShell 5.1 over OpenSSH).
# Inline quoting over SSH breaks, so the script travels as -EncodedCommand (UTF-16LE base64).
# Usage: tools/bench/ssh-run.sh script.ps1   (host: $BENCH_HOST, required, e.g. bench@<vm-address>)
set -euo pipefail
host="${BENCH_HOST:?set BENCH_HOST, e.g. bench@<vm-address>}"
enc=$( { printf '$ProgressPreference="SilentlyContinue"\n'; cat "$1"; } | iconv -f UTF-8 -t UTF-16LE | base64 | tr -d '\n')
exec ssh -o BatchMode=yes "$host" "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $enc"
