#!/bin/sh
# mshot.sh name commands : one moment of motion.html
C="/c/Program Files/Google/Chrome/Application/chrome.exe"
"$C" --headless=new --hide-scrollbars --enable-logging=stderr --v=0 --user-data-dir="$TEMP/wa-mo-$1" --window-size=1280,820 --virtual-time-budget=4000 --screenshot="$(cygpath -w "$PWD/shots/m-$1.png")" "file:///C:/Coding/wa-glass/concepts/motion.html#$2" 2>&1 | grep -iE "CONSOLE.*(error|uncaught|motion)" | head -5; rm -rf "$TEMP/wa-mo-$1"
