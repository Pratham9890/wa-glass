s=open('src.html',encoding='utf-8').read(); b=open('font.b64').read()
css=s[s.index('<style>')+7:s.index('</style>')].replace('/*FONT*/','@font-face{font-family:"Instrument Sans";font-weight:400 700;font-stretch:75% 100%;src:url(data:font/woff2;base64,'+b+') format("woff2")}')
js=s[s.index('const $='):s.index('/*MORE*/')]+open('more.js',encoding='utf-8').read()
desk=s[s.index('const DESK='):s.index('let ci=0')]
css+='''#gl{position:absolute;inset:0;width:100%;height:100%}#st{touch-action:none;user-select:none}
#st>.a{left:0;top:0;transform-origin:0 0;will-change:transform}
.bd{overflow:hidden;border-radius:32px;z-index:2}.hd{z-index:3;cursor:grab;border-radius:50%}.hd:focus-visible{outline:4px solid #fff;outline-offset:14px}.hd:active{cursor:grabbing}
.held{box-shadow:0 0 0 7px var(--milk)}.bg{z-index:3;transform-origin:50% 50%;transition:scale .2s;pointer-events:none}.lb{width:160px;text-align:center;font-size:13px;pointer-events:none;z-index:1}.lb h3{font-size:13.5px}
.hdr{position:absolute;left:112px;right:10px;top:7px;height:56px;gap:0;cursor:grab;z-index:2}.ph{overflow:hidden;z-index:4;cursor:zoom-in}.ph svg.sc{width:100%;height:100%;display:block}
.ph .wl{display:none}.cap{position:absolute;left:0;right:0;bottom:0;padding:40px 18px 16px 22px;display:flex;gap:8px;align-items:flex-end;background:linear-gradient(transparent,rgba(10,18,22,.72))}
.chat{position:relative}.dm{inset:0;left:40px!important;top:34px!important;width:1200px;height:752px;border-radius:34px;background:rgba(8,14,18,.5);z-index:3;pointer-events:none}
.pk{display:flex;flex-wrap:wrap;gap:4px;align-items:center;margin-bottom:6px;font-size:13.5px}.pk b{width:58px;font-weight:600}.pk button{padding:5px 11px;border-radius:99px}.pk button[aria-pressed=true]{background:var(--foreground,#e9eef0);color:var(--background,#12191c);font-weight:600}.pk span{opacity:.72;margin-left:8px}
.br{display:flex;align-items:center;justify-content:center;overflow:hidden;z-index:5}.pn{z-index:2;cursor:pointer}.hnd{position:absolute;top:31px}.pbt{position:absolute;bottom:14px;display:grid;gap:2px}.bd .pic{cursor:zoom-in}.b:hover{background:rgba(255,255,255,.16)}.bd .b[style*=milk]:hover{background:#fff!important}
'''
html='''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>WA Glass: Pools, moving</title><style>'''+css+'''</style></head><body>
<p class="say" style="min-height:0">Pick a kind of water, photo or bounce and it plays by itself; click it again to replay. You can also click or drag everything: click a photo, double-click a chat’s name for full screen. In side mode, drag a chat by its name to an edge of the screen to tuck it away.</p>
<div class="nav" id="try" role="group" aria-label="Show me"></div><div id="pick" style="margin-bottom:12px"></div><div id="fit"><div id="st"><canvas id="gl"></canvas></div></div><script>'''+js+desk+open('motion.js',encoding='utf-8').read()+'''</script></body></html>'''
open('motion-inline.html','w',encoding='utf-8',newline='\n').write(html.replace('body{font:14px','body{margin:0;font:14px'))
open('motion.html','w',encoding='utf-8',newline='\n').write(html.replace('body{font:14px','html{background:#12191c}body{margin:18px auto;max-width:1500px;padding:0 18px;font:14px'))
print(len(html))
