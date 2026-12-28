#!/bin/sh
# shots.sh concept screen... : pictures of single screens
C="/c/Program Files/Google/Chrome/Application/chrome.exe"; c=$1; shift; mkdir -p shots
for s in "$@"; do "$C" --headless=new --disable-gpu-sandbox --hide-scrollbars --user-data-dir="$TEMP/wa-shot-$c-$s" --window-size=1280,820 --virtual-time-budget=3000 --screenshot="$(cygpath -w "$PWD/shots/$c-$s.png")" "file:///C:/Coding/wa-glass/concepts/index.html#$c/$s/bare" >/dev/null 2>&1; rm -rf "$TEMP/wa-shot-$c-$s"; done
