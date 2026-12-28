#!/bin/sh
# scenes.sh : draws the made-up photos of the concepts as pictures for the app test
C="/c/Program Files/Google/Chrome/Application/chrome.exe"; O=../app/art/demo
python - <<'P'
import re
s=open('src.html',encoding='utf-8').read()
js=s[s.index('const SC='):s.index('const I={')]
for k in range(1,6):
    open(f'scene{k}.html','w',encoding='utf-8').write('<body style="margin:0"><style>.wl{display:none}svg{width:1400px;height:1400px;display:block}</style><script>'+js+f'document.body.innerHTML+=scene({k})</script>')
P
for k in 1 2 3 4 5; do "$C" --headless=new --hide-scrollbars --user-data-dir="$TEMP/wa-scene" --window-size=1400,1400 --screenshot="$(cygpath -w "$PWD/scene$k.png")" "file:///C:/Coding/wa-glass/concepts/scene$k.html" >/dev/null 2>&1; done
mv scene?.png "$O"/
rm -f scene?.html; rm -rf "$TEMP/wa-scene"
