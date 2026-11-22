#!/usr/bin/env bash
# Convenience wrapper for Git Bash. The authoritative implementation is
# build-installer.ps1 (Windows PowerShell 5.1+); this just forwards arguments.
#
#   ./build-installer.sh                 # build + verify installer
#   ./build-installer.sh -Verify         # verify existing artifacts only
#   ./build-installer.sh -SkipBuild      # reuse an existing release binary
#
# Optional environment overrides: MAKENSIS_PATH, SEVENZIP_PATH, CARGO_TARGET_DIR.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec powershell.exe -NoProfile -ExecutionPolicy Bypass \
  -File "$SCRIPT_DIR/build-installer.ps1" "$@"
