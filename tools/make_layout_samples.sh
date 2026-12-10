#!/bin/sh
# Runs make_layout_samples.ps1 once per sample (name:catalogue index), killing Publisher if one hangs.
cd "$(dirname "$0")/.." || exit 1
for e in "$@"; do
  n=${e%%:*}; i=${e##*:}
  timeout 40 powershell -NoProfile -File tools/make_layout_samples.ps1 -OutDir samples/gen -Name "$n" -Index "$i" 2>&1 | tr -d '\r'
  taskkill //F //IM MSPUB.EXE >/dev/null 2>&1
done
python tools/scrub_paths.py samples/gen/layout-*.pub
