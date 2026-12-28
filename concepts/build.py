import base64,re,urllib.request,os
ua={'User-Agent':'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140 Safari/537.36'}
f='font.b64'
if not os.path.exists(f):
    css=urllib.request.urlopen(urllib.request.Request('https://fonts.googleapis.com/css2?family=Instrument+Sans:wdth,wght@75..100,400..700&display=swap',headers=ua)).read().decode()
    url=re.findall(r'/\* latin \*/.*?url\((.*?)\)',css,re.S)[0]
    open(f,'w').write(base64.b64encode(urllib.request.urlopen(urllib.request.Request(url,headers=ua)).read()).decode())
b=open(f).read()
s=open('src.html',encoding='utf-8').read().replace('/*MORE*/',open('more.js',encoding='utf-8').read()).replace('/*FONT*/','@font-face{font-family:"Instrument Sans";font-weight:400 700;font-stretch:75% 100%;src:url(data:font/woff2;base64,'+b+') format("woff2")}')
open('inline.html','w',encoding='utf-8',newline='\n').write(s.replace('body{font:14px','body{margin:0;font:14px'))
s=s.replace("body{font:14px","html{background:var(--background,#12191c)}body{margin:18px auto;max-width:1500px;padding:0 18px;font:14px")
open('index.html','w',encoding='utf-8',newline='\n').write(s);print(len(s))
