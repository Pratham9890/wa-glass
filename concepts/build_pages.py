# pages.html: the engine of index.html with the options in pages.js
s=open('index.html',encoding='utf-8').read()
m='/* ---------- the glass: a distance field'
assert s.count(m)==1
open('pages.html','w',encoding='utf-8',newline='\n').write(s.replace(m,open('pages.js',encoding='utf-8').read()+m).replace('id="cs"','id="cs" hidden'))
