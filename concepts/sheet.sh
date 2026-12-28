#!/bin/sh
# sheet.sh name pictures... : one contact sheet
C="/c/Program Files/Google/Chrome/Application/chrome.exe"; W=$(cygpath -w "$PWD/shots"); n=$1; h=shots/_$n.html; shift
echo '<body style="margin:0;display:grid;grid-template-columns:1fr 1fr;gap:6px;background:#fff">'>$h; for s in "$@"; do echo "<img src='$s.png' style='width:100%;display:block'>">>$h; done
"$C" --headless=new --hide-scrollbars --user-data-dir="$TEMP/wa-m$n" --window-size=1960,1890 --screenshot="$W\\_$n.png" "file:///C:/Coding/wa-glass/concepts/$h" >/dev/null 2>&1; rm -rf "$TEMP/wa-m$n" $h
