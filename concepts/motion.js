/* ================= Pools, moving: glass drawn live, everything on springs ================= */
const SW=1280,SH=820,calm=matchMedia('(prefers-reduced-motion: reduce)').matches;
const KS=[0,'g',3,2,8,5,1,'f',4,6,9,10,11],BARS=['tools','tabs','plus','search'];
Object.assign(I,{full:'M9 4H4v5M15 20h5v-5M4 4l6 6M20 20l-6-6',less:'M4 10h6V4M20 14h-6v6M10 10 4 4M14 14l6 6',float:'M4 5h16v14H4zM13 12h5v5h-5z',tuck:'M5 12h11M12 8l4 4-4 4M20 5v14'});
const un={0:3,2:1,5:2,g:4};
const S={mode:'win',open:[],f:null,max:null,photo:null,big:false,panel:false,side:'r',hy:300,pos:{},tuck:{}};
/* ---------- springs ---------- */
const sp=(x,k,z)=>({x,v:0,t:x,k,c:2*z*Math.sqrt(k),w:0,k0:k,z0:z});
const V={feel:'now',water:'pull',photo:'lift'};
const FEEL={calm:[.5,1.3],now:[1,1],bouncy:[1.05,.6],quick:[2.4,1.12]};
const feel=n=>{V.feel=n;const [a,c]=FEEL[n];all.forEach(s=>{s.k=s.k0*a;s.c=2*Math.min(1,s.z0*c)*Math.sqrt(s.k)})};
const Que=[],later=(d,f)=>{Que.push([now+d,f]);Que.sort((a,b)=>a[0]-b[0])};
const mk=()=>({hx:sp(640,230,.7),hy:sp(410,230,.7),hs:sp(0,260,.62),cx:sp(640,150,.74),w:sp(0,150,.74),cy:sp(410,128,.7),h:sp(0,128,.7),r:sp(20,200,1),op:sp(0,120,1),lb:sp(0,420,1)});
const E={};KS.concat(BARS,['photo','sheet']).forEach(k=>E[k]=mk());
const all=Object.values(E).flatMap(e=>Object.values(e));
let slow=1,now=0,rip=[];
function step(dt){now+=dt;while(Que.length&&Que[0][0]<=now)Que.shift()[1]();for(const s of all){if(s.w>now)continue;const a=(s.t-s.x)*s.k-s.v*s.c;s.v+=a*dt;s.x+=s.v*dt}
 for(const k of KS){const e=E[k];if(e.op.t)continue;const f=Math.pow(1-Math.min(1,Math.max(0,e.op.x)),6)*dt*60;e.cx.x+=(e.hx.x-e.cx.x)*Math.min(1,f);e.cy.x+=(e.hy.x-e.cy.x)*Math.min(1,f)}}
const still=()=>!Que.length&&rip.every(r=>now-r[2]>1.6)&&all.every(s=>s.w<=now&&Math.abs(s.v)<.4&&Math.abs(s.t-s.x)<.08);
const to=(e,o,d=0)=>{for(const n in o){const s=e[n];if(s.t!==o[n]){s.t=o[n];s.w=now+d}}};
const head=(k,x,y,s,l=0,d=0)=>to(E[k],{hx:x,hy:y,hs:s,cx:x,cy:y,w:s*.5,h:s*.5,r:s*.25,op:0,lb:l},d);
const body=(k,x,y,w,h,d=0)=>to(E[k],{hx:x+62,hy:y+44,hs:88,cx:x+w/2,cy:y+44+(h-44)/2,w,h:h-44,r:32,op:1,lb:0},d);
const box=(k,x,y,w,h,r,v=1,d=0)=>to(E[k],{cx:x+w/2,cy:y+h/2,w:v?w:0,h:v?h:0,r:v?r:0,op:v,hs:0},d);
/* ---------- where everything goes ---------- */
const HOME={0:[340,304,190],g:[640,248,164],3:[900,296,140],2:[1096,248,112],8:[510,514,104],5:[730,504,120],f:[950,544,100],4:[1124,474,84],1:[178,514,96],6:[340,554,76],9:[1136,646,62],10:[246,642,58],11:[840,666,56]};
const SIDE1={2:[136,204,104],8:[236,354,84],1:[124,458,78],4:[230,554,62],9:[136,622,50],10:[236,644,42],3:[1130,204,112],g:[1040,334,88],5:[1152,406,84],f:[1050,508,68],6:[1146,594,58],0:[1048,634,56],11:[1150,668,34]};
let wd={};/* how wide each open chat is meant to be */
function layout(first){
 wd={};const op=S.open,way=S.mode=='win'?V.photo:'beside',lift=S.photo&&way=='lift',ph=lift?null:S.photo;let j=0;const lag=()=>first?0:(j++)*.022;
 if(S.mode=='win'){
  to(E.sheet,{cx:640,cy:410,w:1200,h:752,r:34,op:0});
  const full=S.max!=null,bars=!full&&!(S.photo&&S.big);box('tools',1022,52,200,44,22);box('tabs',58,710,150,48,24,bars);box('plus',1114,710,48,48,24,bars);box('search',1172,710,48,48,24,bars);
  const shore=(ex,y=732,s0=74,s1=40,x=246,lim=1096)=>KS.filter(k=>!ex.includes(k)).sort((a,b)=>op.includes(b)-op.includes(a)).forEach((k,n)=>{const s=Math.max(s1,s0-n*4.500);if(x+s>lim){head(k,lim-10,y,0,0,lag());return}head(k,x+s/2,y,s*(GN[k]?1.08:1),0,lag());x+=s+(GN[k]?20:14)});
  if(full){body(S.max,54,66,ph?430:1172,706);wd[S.max]=ph?430:1172;shore([S.max],74,42,36,wd[S.max]>500?330:510,1010);if(ph)box('photo',514,110,712,662,32)}
  else if(ph){const k=ph.k,one=way=='inside';body(k,62,64,one?1156:400,604);wd[k]=400;shore([k]);one?box('photo',470,122,734,532,26):box('photo',492,108,726,560,32)}
  else if(!op.length)KS.forEach(k=>head(k,...HOME[k],1,lag()));
  else if(op.length==1){const k=op[0];body(k,340,64,600,604);wd[k]=600;KS.filter(q=>q!=k).forEach(q=>head(q,...SIDE1[q],1,lag()))}
  else{const W=op.length==2?[640,502]:[448,346,334];let r=1,x=62;op.forEach(k=>{const w=k==S.f?W[0]:W[r++];wd[k]=w;body(k,x,64,w,604);x+=w+14});shore(op)}
  if(lift)box('photo',190,96,900,628,34);
  if(S.photo&&S.big)box('photo',54,48,1172,724,26);
 }else{
  const R=S.side=='r',ex=R?SW:0,q=R?-1:1,inP=KS.filter(k=>!op.includes(k)&&!S.tuck[k]);
  BARS.forEach(b=>to(E[b],{cx:ex,cy:S.hy,w:0,h:0,r:0,op:0}));
  if(S.panel){const H=620,cy=Math.min(SH-H/2-30,Math.max(H/2+20,S.hy));to(E.sheet,{cx:ex+q*44,cy,w:104,h:H,r:46,op:1});let y=cy-H/2+20;inP.forEach((k,n)=>{const s=Math.max(42,60-n*3);if(y+s>cy+H/2-150){head(k,ex+q*46,cy,0);return}head(k,ex+q*46,y+s/2,s,0,n*.035);y+=s+19})}
  else{to(E.sheet,{cx:ex+q*4,cy:S.hy,w:84,h:84,r:42,op:1});inP.forEach(k=>head(k,ex+q*14,S.hy,0))}
  op.forEach((k,n)=>{if(S.tuck[k]){head(k,S.tuck[k].s=='r'?SW-8:8,S.tuck[k].y,84);return}const d=[[736,64,400,590],[378,236,334,470],[20,54,330,440]][n%3],p=S.pos[k]||(S.pos[k]=[R?d[0]:SW-d[0]-d[2],d[1],d[2],d[3]]);wd[k]=p[2];body(k,...p)});
  if(ph){const p=S.pos[ph.k],w=460,l=p[0]-w-18;box('photo',l>10?l:Math.min(SW-w-10,p[0]+p[2]+18),p[1]+44,w,380,32);if(S.big)box('photo',90,50,1100,700,30)}
 }
 if(ph&&!S.big&&way!='inside'){const e=E[ph.k],q=E.photo,l=e.cx.t<q.cx.t,x=l?(e.cx.t+e.w.t/2+q.cx.t-q.w.t/2)/2:(q.cx.t+q.w.t/2+e.cx.t-e.w.t/2)/2;to(q,{hx:x,hy:q.cy.t-20,hs:58},.09)}else to(E.photo,{hs:0});
 if(ph&&way=='pour'&&S.pour){const q=E.photo;to(q,{cx:q.cx.t-150,cy:388,w:120,h:120,r:60,hs:0});q.op.t=1}
 if(!S.photo){const e=E.photo,h=E[lastPh]||e;if(thumb)to(e,{cx:thumb[0],cy:thumb[1],w:thumb[2],h:thumb[3],r:13,op:0})}
 if(first||calm)all.forEach(s=>{s.x=s.t;s.v=0;s.w=0});
 content();wake();
}
let thumb=null,lastPh=null;
/* ---------- words and pictures on the glass ---------- */
const st=$('#st'),mkd=(c,h='')=>{const d=document.createElement('div');d.className='a '+c;d.innerHTML=h;st.append(d);return d};
const dom={};
KS.forEach(k=>{const z=160,av=GR[k]?`<div style="position:relative;width:${z}px;height:${z}px">${GR[k].map((q,n)=>o(q,z*.52-18,`position:absolute;left:${[0,.52,.22][n]*z+4}px;top:${[.02,.06,.5][n]*z+7}px`)).join('')}</div>`:P[k].pic?o(k,z):`<div class="o" style="width:${z}px;height:${z}px;font-size:${z*.4}px;background:none;color:#fff">${P[k].i}</div>`;
 dom[k]={b:mkd('bd'),l:mkd('lb',`<h3>${nm(k)}</h3>`),h:mkd('hd',av),n:mkd('bg n')};dom[k].h.dataset.h=k;dom[k].h.setAttribute('role','button');dom[k].h.tabIndex=0;dom[k].h.setAttribute('aria-label',nm(k));dom[k].b.dataset.b=k});
dom.dim=mkd('dm');dom.photo=mkd('ph');dom.sheet=mkd('pn');
dom.tools=mkd('br',b('gear','Settings')+`<button class="b" data-do="side" aria-label="Side mode" title="Side mode">${ic('float')}</button>`+b('min','Minimize')+b('max','Fill the screen')+b('x','Close'));
dom.tabs=mkd('br',b('chat','Chats','on')+b('ring','Updates')+b('phone','Calls'));dom.plus=mkd('br',b('plus','New chat'));dom.plus.style.color='#12191c';dom.search=mkd('br',b('search','Search'));
const chatH=k=>{const f=k==S.f,mx=k==S.max,w=wd[k],pic=mx&&(!S.photo||V.photo=='lift')?250:f?112:104,col=mx&&w>900?'left:50%;width:820px;margin-left:-410px;':'left:0;right:0;';
 return `<div class="hdr row" data-g="${k}"><div class="sp" style="min-width:0"><h2 class="el">${nm(k)}</h2><div class="s el">${sub(k)}</div></div>${w>380?b('phone','Call')+(w>420?b('video','Video call'):''):''}<button class="b" data-do="max" data-k="${k}" aria-label="${mx?'Back to normal size':'Full screen'}" title="${mx?'Back to normal size':'Full screen'}">${ic(mx?'less':'full',18)}</button><button class="b" data-do="close" data-k="${k}" aria-label="Close ${nm(k)}">${ic('x')}</button></div><div style="position:absolute;${col}top:0;bottom:0">${lm(M[k],pic)}${flatC(GN[k]?'everyone':nm(k),f)}</div>`};
const seen={};
function content(){
 for(const k in wd){const key=[wd[k],k==S.f,k==S.max,!!S.photo].join(),kk=k in GN?k:+k,d=dom[k].b;if(seen[k]!=key){seen[k]=key;d.innerHTML=`<div class="chat" style="width:${wd[k]}px;height:100%">${chatH(kk)}</div>`;let i=0;d.querySelectorAll('.pic').forEach(p=>{p.dataset.pic=i++;p.setAttribute('role','button');p.tabIndex=0;p.setAttribute('aria-label','Open photo')})}}
 document.querySelectorAll('#st .pic').forEach(p=>{const q=S.photo||hid;p.style.visibility=q&&p.closest('.bd').dataset.b==q.k&&p.dataset.pic==q.i?'hidden':''});
 KS.forEach(k=>{dom[k].n.textContent=un[k]||'';dom[k].h.classList.toggle('held',S.mode=='win'&&S.open.includes(k)&&!(k in wd))});
 if(S.photo){const m=M[S.photo.k].filter(m=>m.pic)[S.photo.i],key=S.photo.k+'/'+S.photo.i;if(seen.photo!=key){seen.photo=key;dom.photo.innerHTML=scene(m.pic)+`<div class="cap"><div class="sp"><h2>${m.t}</h2><div class="s" style="color:#fff">${nm(S.photo.k)}</div></div>${['down','fwd','star'].map((q,j)=>b(q,['Save','Forward','Star'][j],'on')).join('')}<button class="b on" data-do="big" aria-label="Photo full screen">${ic('full',18)}</button><button class="b on" data-do="unphoto" aria-label="Close photo">${ic('x')}</button></div>`}}
 const tot=Object.values(un).reduce((a,c)=>a+c,0),R=S.side=='r';dom.sheet.style.display=S.mode=='side'?'':'none';
 dom.sheet.innerHTML=S.panel?`<div class="pbt" style="${R?'right:26px':'left:26px'}">${b('plus','New chat')}<button class="b" data-do="win" aria-label="Back to the window" title="Back to the window">${ic('max')}</button><button class="b" data-do="tuckp" aria-label="Tuck away" title="Tuck away" style="${R?'':'transform:scaleX(-1)'}">${ic('tuck')}</button></div>`:`<div class="hnd" style="${R?'left:9px':'right:9px'}">${ic('chat',22)}</div>${tot?`<span class="n" style="position:absolute;${R?'left:-6px':'right:-6px'};top:2px">${tot}</span>`:''}`;
}
/* ---------- the glass itself ---------- */
const cv=$('#gl'),gl=cv.getContext('webgl2',{antialias:false,preserveDrawingBuffer:true}),ORD=KS.concat(['photo'],BARS),CNT=ORD.length;
const FS=`#version 300 es
precision highp float;out vec4 O;uniform vec2 px;uniform sampler2D a0,a1,a2,w0,w1,w2;uniform float work,time;uniform vec4 Hd[${CNT}],Bd[${CNT}],Q[${CNT}];uniform vec3 T[${CNT}];uniform vec4 Sh;uniform vec2 Sr;uniform vec3 R[4];uniform int wt;uniform vec2 Wv[${CNT}];
float bx(vec2 p,vec4 b,float r){r=min(r,min(b.z,b.w));vec2 q=abs(p-b.xy)-b.zw+r;return min(max(q.x,q.y),0.)+length(max(q,0.))-r;}
float sm(float a,float b,float k){float t=max(k-abs(a-b),0.)/k;return min(a,b)-t*t*k*.25;}
vec3 tx(vec2 p,float l){vec2 u=clamp(p/vec2(${SW}.,${SH}.),.001,.999);vec3 a=l<1.?mix(texture(a0,u).rgb,texture(a1,u).rgb,l):mix(texture(a1,u).rgb,texture(a2,u).rgb,l-1.);vec3 b=l<1.?mix(texture(w0,u).rgb,texture(w1,u).rgb,l):mix(texture(w1,u).rgb,texture(w2,u).rgb,l-1.);return mix(a,b,work);}
float en(int i,vec2 p){float d=1e3;vec4 h=Hd[i];if(h.z>1.){if(h.w>.5){float s=h.z*2.,r=s*.26;d=length(p-h.xy-s*vec2(-.27,-.23))-r;d=sm(d,length(p-h.xy-s*vec2(.25,-.19))-r,s*.16);d=sm(d,length(p-h.xy-s*vec2(-.05,.25))-r,s*.16);}else d=length(p-h.xy)-h.z;}
 if(min(Bd[i].z,Bd[i].w)>1.){float b=bx(p,Bd[i],Q[i].x);d=d>900.?b:sm(d,b,4.+42.*Q[i].y);}
 if(Wv[i].x>.05&&d<60.){vec2 c=Q[i].y>.3?Bd[i].xy:h.xy;vec2 v=p-c;d+=Wv[i].x*(sin(atan(v.y,v.x)*3.+Wv[i].y)*.6+sin(atan(v.y,v.x)*2.-Wv[i].y*1.3)*.6);}return d;}
float fd(vec2 p){float d=1e3;for(int i=0;i<${CNT};i++){float e=en(i,p);if(e<60.)d=d>900.?e:sm(d,e,17.);}return d;}
vec2 lens(float d,vec2 n,float e,float a){float t=clamp(1.+d/e,0.,1.);return -n*(1.-sqrt(max(0.,1.-t*t)))*a;}
float rim(float d,vec2 n){float k=dot(n,vec2(-.55,-.83));float L=.2+.8*k*k*(k>0.?1.:.62);return max(0.,1.-abs(d+.8))*L*.95+max(0.,1.+d/9.)*.16*(k>0.?1.:.45);}
vec2 wav(vec2 p){vec2 o=vec2(0);if(wt==0||wt==4)return o;for(int i=0;i<4;i++){float t=time-R[i].z;if(t<0.||t>1.6)continue;vec2 v=p-R[i].xy;float l=length(v)+.01;if(wt==2){float z=(l-t*620.)/120.;o+=v/l*z*exp(-z*z)*30.*exp(-t*1.7)*min(1.,l/60.);continue;}if(wt==3){o+=v/l*min(1.,l/90.)*exp(-l/300.)*34.*exp(-t*3.4)*sin(t*10.);continue;}float f=t*900.,z=(l-f)/46.;o+=v/l*sin(z*3.)*exp(-z*z)*15.*exp(-t*2.6);}return o;}
vec3 un(vec2 p,float l){float d=bx(p,Sh,Sr.x);if(d>.6){return tx(p,l)*(1.-.3*exp(-max(bx(p-vec2(0,12),Sh,Sr.x),0.)/20.));}
 vec2 n=normalize(vec2(bx(p+vec2(1,0),Sh,Sr.x)-bx(p-vec2(1,0),Sh,Sr.x),bx(p+vec2(0,1),Sh,Sr.x)-bx(p-vec2(0,1),Sh,Sr.x))+1e-5);float e=min(56.,.9*min(Sh.z,Sh.w));vec2 w=wav(p);
 vec3 c=tx(p+lens(d,n,e,e*1.7)+w,max(l,1.+Sr.y*.8));c=mix(c,vec3(.05,.09,.11),.46+.22*Sr.y);c+=dot(w,vec2(-.55,-.83))*.007;c+=rim(d,n);return mix(tx(p,0.),c,clamp(.5-d,0.,1.));}
void main(){vec2 p=vec2(gl_FragCoord.x,px.y-gl_FragCoord.y)*vec2(${SW}.,${SH}.)/px;float d=fd(p);vec3 c=un(p,0.);
 if(d<60.){float s=fd(p-vec2(0,9));c*=1.-.3*exp(-max(s,0.)/13.)*step(0.,d+1.);}
 if(d<1.){vec2 n=normalize(vec2(fd(p+vec2(.8,0))-fd(p-vec2(.8,0)),fd(p+vec2(0,.8))-fd(p-vec2(0,.8)))+1e-5);
  float ws=0.,dk=0.,lt=0.;vec3 tc=vec3(0);for(int i=0;i<${CNT};i++){float e=en(i,p);if(e>60.)continue;float w=exp(-max(e,-60.)*.22);ws+=w;dk+=w*Q[i].y*Q[i].w;lt+=w*Q[i].z;tc+=w*Q[i].z*T[i];}
  dk/=ws;tc/=max(lt,1e-4);lt/=ws;vec2 f=lens(d,n,24.,32.);float bl=mix(.7,1.9,clamp(dk*1.6,0.,1.));
  vec3 g=vec3(un(p+f*.9,bl).r,un(p+f,bl).g,un(p+f*1.12,bl).b);g=mix(vec3(dot(g,vec3(.3,.59,.11))),g,1.2);g=mix(g,vec3(.05,.085,.1),dk);g=mix(g,tc,lt);g+=rim(d,n);c=mix(c,g,clamp(.5-d,0.,1.));}
 O=vec4(c,1);}`;
const sh=(t,s)=>{const x=gl.createShader(t);gl.shaderSource(x,s);gl.compileShader(x);if(!gl.getShaderParameter(x,gl.COMPILE_STATUS))throw gl.getShaderInfoLog(x);return x};
const pr=gl.createProgram();gl.attachShader(pr,sh(gl.VERTEX_SHADER,'#version 300 es\nvoid main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);gl_Position=vec4(p,0,1);}'));gl.attachShader(pr,sh(gl.FRAGMENT_SHADER,FS));gl.linkProgram(pr);gl.useProgram(pr);
const U=n=>gl.getUniformLocation(pr,n),u={};['px','work','time','Hd','Bd','Q','T','Sh','Sr','R','wt','Wv'].forEach(n=>u[n]=U(n));
const rgb=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255);
async function textures(){const svg=s=>{s=s.replace('<svg ','<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="820" ');return new Promise(r=>{const i=new Image;i.onload=()=>r(i);i.src='data:image/svg+xml,'+encodeURIComponent(s)})};
 const a=await svg(DESK),w=await svg(WORK);let n=0;for(const on of [0,1])for(const bl of [0,4,17]){const c=document.createElement('canvas'),q=bl?1:1.5;c.width=SW*q;c.height=SH*q;const x=c.getContext('2d'),dr=()=>{x.drawImage(a,0,0,c.width,c.height);if(on)x.drawImage(w,0,0,c.width,c.height)};dr();if(bl){x.filter=`blur(${bl}px)`;dr()}
  gl.activeTexture(gl.TEXTURE0+n);gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,c);for(const [p,v] of [[gl.TEXTURE_MIN_FILTER,gl.LINEAR],[gl.TEXTURE_MAG_FILTER,gl.LINEAR],[gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE],[gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE]])gl.texParameteri(gl.TEXTURE_2D,p,v);gl.uniform1i(U(['a0','a1','a2','w0','w1','w2'][n]),n);n++}}
const pz=v=>Math.max(0,v),cl1=v=>Math.min(1,Math.max(0,v));
function paint(){
 const H=[],B=[],Qa=[],Tc=[],side=E.sheet.op.x;
 ORD.forEach(k=>{const e=E[k],p=GN[k]?null:P[k],bar=BARS.includes(k),op=cl1(e.op.x),lit=un[k]&&!GN[k];
  H.push(e.hx.x,e.hy.x,pz(e.hs.x)/2,GN[k]&&op<.35?1:0);const air=k=='photo'&&V.photo=='lift'&&S.mode=='win'?0:1;B.push(e.cx.x,e.cy.x,air*pz(e.w.x)/2,air*pz(e.h.x)/2);
  const col=k=='plus'?[.95,.96,.96]:p?rgb(p.c):[.1,.15,.17];
  Qa.push(Math.max(2,e.r.x),op,k=='plus'?.88*op:bar||k=='photo'||GN[k]?0:(lit?.8:.2)*(1-op),bar?.3:k=='photo'?.4:.6+.16*side);Tc.push(...col)});
 gl.viewport(0,0,cv.width,cv.height);gl.uniform2f(u.px,cv.width,cv.height);gl.uniform1f(u.work,cl1(side));gl.uniform1f(u.time,now);gl.uniform4fv(u.Hd,H);gl.uniform4fv(u.Bd,B);gl.uniform4fv(u.Q,Qa);gl.uniform3fv(u.T,Tc);
 const s=E.sheet;gl.uniform4f(u.Sh,s.cx.x,s.cy.x,pz(s.w.x)/2,pz(s.h.x)/2);gl.uniform2f(u.Sr,s.r.x,cl1(side));const r=[];for(let i=0;i<4;i++)r.push(...(rip[i]||[0,0,-99]));gl.uniform3fv(u.R,r);gl.uniform1i(u.wt,['none','rings','swell','pull','jelly'].indexOf(V.water));gl.uniform2fv(u.Wv,ORD.flatMap(k=>{const t=now-(E[k].wob??-9);return V.water=='jelly'&&t<1.6&&!calm?[11*Math.min(1,t*12)*Math.exp(-t*3.2)*Math.min(1,Math.max(E[k].hs.x,E[k].w.x)/150),t*19]:[0,0]}));gl.drawArrays(gl.TRIANGLES,0,3);
 KS.forEach(k=>{const e=E[k],d=dom[k],hs=pz(e.hs.x),z=GR[k]?hs/160:pz(hs-15)/160,op=cl1(e.op.x);
  d.h.style.transform=`translate(${e.hx.x-(GR[k]?.53*hs:80*z)}px,${e.hy.x-(GR[k]?.52*hs:80*z)}px) scale(${z})`;const lost=op<.4&&KS.concat('photo').some(q=>{const g=E[q];return q!==k&&g.op.x>.4&&Math.abs(e.hx.x-g.cx.x)<g.w.x/2-6&&Math.abs(e.hy.x-g.cy.x)<g.h.x/2-6});if(lost)e.lb.x=Math.min(e.lb.x,.2);d.h.style.opacity=lost?0:1;d.h.style.visibility=hs<8?'hidden':'';
  d.n.style.transform=`translate(${e.hx.x+hs*.24}px,${e.hy.x-hs*.5}px) scale(${un[k]&&hs>30&&!lost?1:0})`;
  d.l.style.transform=`translate(${e.hx.x-80}px,${e.hy.x+hs/2+5}px)`;d.l.style.opacity=cl1(e.lb.x);
  const w=pz(e.w.x),h=pz(e.h.x),y=cl1((op-.45)/.5);d.b.style.display=y>0?'':'none';if(y>0){d.b.style.transform=`translate(${e.cx.x-w/2}px,${e.cy.x-h/2}px)`;d.b.style.width=w+'px';d.b.style.height=h+'px';d.b.style.opacity=y}});
 const pe=E.photo,gone=!S.photo&&pe.op.x<.04;dom.photo.style.display=gone?'none':'';if(gone&&hid){hid=null;content()}
 dom.dim.style.opacity=V.photo=='lift'&&S.mode=='win'?cl1(pe.op.x):0;
 if(!gone){const m=S.big?0:8*cl1(pe.op.x),w=pz(pe.w.x-2*m),h=pz(pe.h.x-2*m);Object.assign(dom.photo.style,{transform:`translate(${pe.cx.x-w/2}px,${pe.cy.x-h/2}px)`,width:w+'px',height:h+'px',borderRadius:Math.max(8,pe.r.x-m)+'px',boxShadow:V.photo=='lift'&&S.mode=='win'?`0 30px 70px rgba(4,10,13,${.6*cl1(pe.op.x)}),0 0 0 1.5px rgba(255,255,255,${.45*cl1(pe.op.x)})`:'none'});const c=dom.photo.querySelector('.cap');if(c)c.style.opacity=cl1((pe.op.x-.6)*3)*cl1((w-330)/90)}
 BARS.concat('sheet').forEach(k=>{const e=E[k],d=dom[k],w=pz(e.w.x),h=pz(e.h.x);d.style.transform=`translate(${e.cx.x-w/2}px,${e.cy.x-h/2}px)`;d.style.width=w+'px';d.style.height=h+'px';d.style.opacity=k=='sheet'?1:cl1((e.op.x-.5)*2);d.style.visibility=e.op.x<.1?'hidden':''});
}
let run=0,last=0,hid=null,ready=0;
function wake(){if(!run&&ready){run=1;last=performance.now();requestAnimationFrame(tick)}}
function tick(t){let dt=Math.min(.034,(t-last)/1000)*slow;last=t;while(dt>0){step(Math.min(dt,1/240));dt-=1/240}paint();if(still()&&!drag){run=0;all.forEach(s=>{s.x=s.t;s.v=0});paint()}else requestAnimationFrame(tick)}
/* ---------- what people do ---------- */
const id=v=>v==null?null:isNaN(v)?v:+v,ripple=(x,y,k)=>{if(E[k])E[k].wob=now;if(!calm){rip.unshift([x,y,now]);rip.length=Math.min(4,rip.length)}};
const Do={
 open(k){if(!M[k])return;ripple(E[k].hx.x,E[k].hy.x,k);delete un[k];if(S.tuck[k]){delete S.tuck[k];S.f=k;apart(k);return layout()}if(!S.open.includes(k)){if(S.max!=null)S.open=S.open.filter(x=>x!=S.max||S.open.length<3);S.open.push(k);if(S.open.length>3)S.open.splice(S.open.findIndex(x=>x!=S.f&&x!=k),1)}Do.drop();S.f=k;if(S.max!=null)S.max=k;layout();if(S.mode=='side'){apart(k);layout()}},
 close(k){if(S.photo&&S.photo.k==k)Do.drop();S.open=S.open.filter(x=>x!=k);delete S.pos[k];delete S.tuck[k];if(S.max==k)S.max=null;if(S.f==k)S.f=S.open[0]??null;layout()},
 focus(k){if(S.f!==k){S.f=k;layout()}},
 max(k){delete un[k];if(S.mode=='side'){S.mode='win';S.tuck={};S.max=k}else S.max=S.max==k?null:k;S.f=k;ripple(E[k].hx.x,E[k].hy.x,k);Do.drop();layout()},
 photo(k,i,el){const z=st.getBoundingClientRect(),c=z.width/SW;if(S.photo){S.photo=null}const q=el.getBoundingClientRect();hid=null;thumb=[(q.left+q.width/2-z.left)/c,(q.top+q.height/2-z.top)/c,q.width/c,q.height/c];const e=E.photo;[['cx',0],['cy',1],['w',2],['h',3]].forEach(([n,j])=>{e[n].x=e[n].t=thumb[j];e[n].v=0});e.r.x=13;e.op.x=0;[['hx',0],['hy',1]].forEach(([n,j])=>{e[n].x=e[n].t=thumb[j];e[n].v=0});S.photo={k,i};S.f=k;S.big=false;ripple(thumb[0],thumb[1],'photo');S.pour=V.photo=='pour'&&S.mode=='win';layout();if(S.pour)later(.3,()=>{S.pour=false;if(S.photo)layout()})},
 drop(){if(S.photo){const p=S.photo;hid=p;S.photo=null;S.big=false;thumbBack(p)}},
 unphoto(){Do.drop();layout();thumbBack(lastP);layout()},
 big(){S.big=!S.big;layout()},
 side(){S.mode='side';S.max=null;Do.drop();S.panel=false;S.pos={};S.tuck={};layout()},
 win(){S.mode='win';S.panel=false;S.tuck={};Do.drop();layout()},
 panel(){S.panel=true;layout()},tuckp(){S.panel=false;layout()},
 tuck(k,s,y){S.tuck[k]={s,y};layout()},
};
let lastP=null;
/* where the picture will be once the chat has its size back */
function thumbBack(p){lastP=p;if(!p)return;const d=dom[p.k],el=d.b.querySelector(`[data-pic="${p.i}"]`),e=E[p.k];if(!el||!e.op.t){thumb=[e.hx.t,e.hy.t,20,20];return}let x=0,y=0,q=el;while(q&&q!=d.b){x+=q.offsetLeft;y+=q.offsetTop;q=q.offsetParent}thumb=[e.cx.t-e.w.t/2+x+el.offsetWidth/2,e.cy.t-e.h.t/2+y+el.offsetHeight/2,el.offsetWidth,el.offsetHeight]}
function apart(k){const a=S.pos[k];if(S.mode!='side'||!a||S.tuck[k])return;const lo=S.panel&&S.side=='l'?112:12,hi=SW-(S.panel&&S.side=='r'?112:12);a[0]=Math.max(lo,Math.min(hi-a[2],a[0]));a[1]=Math.max(8,Math.min(SH-a[3]-8,a[1]));
 S.open.forEach(q=>{const b=S.pos[q];if(q===k||!b||S.tuck[q])return;const ox=Math.min(a[0]+a[2],b[0]+b[2])-Math.max(a[0],b[0]),oy=Math.min(a[1]+a[3],b[1]+b[3])-Math.max(a[1]+0,b[1]);if(ox<-14||oy<-14)return;
  const L=a[0]-18-b[2],R=a[0]+a[2]+18,near=b[0]+b[2]/2<a[0]+a[2]/2,okL=L>=lo,okR=R+b[2]<=hi;const nx=near?(okL?L:okR?R:null):(okR?R:okL?L:null);const hit=nx!=null&&S.open.some(z=>{const c=S.pos[z];return z!==q&&z!==k&&c&&!S.tuck[z]&&nx<c[0]+c[2]&&nx+b[2]>c[0]&&b[1]<c[1]+c[3]&&b[1]+b[3]>c[1]});
  if(nx==null||hit)S.tuck[q]={s:near?'l':'r',y:Math.max(60,Math.min(SH-60,b[1]+120))};else b[0]=nx})}
let drag=null;const pt=e=>{const z=st.getBoundingClientRect(),c=z.width/SW;return [(e.clientX-z.left)/c,(e.clientY-z.top)/c]};
st.addEventListener('pointerdown',e=>{const q=e.target;if(q.closest('button'))return;const h=q.closest('[data-h]'),g=q.closest('[data-g]'),n=q.closest('.pn');if(!h&&!g&&!n)return;const k=h?id(h.dataset.h):g?id(g.dataset.g):'sheet',[x,y]=pt(e);drag={k,x,y,x0:x,y0:y,on:0,p:S.pos[k]&&S.pos[k].slice()};e.preventDefault()});
addEventListener('pointermove',e=>{if(!drag)return;const [x,y]=pt(e),D=drag,dx=x-D.x0,dy=y-D.y0;if(!D.on&&Math.hypot(dx,dy)<7)return;D.on=1;D.x=x;D.y=y;const s=E[D.k];
 if(D.k=='sheet'){if(!S.panel)to(s,{cx:x,cy:y})}else if(S.mode=='side'&&D.p&&!S.tuck[D.k]){S.pos[D.k][0]=D.p[0]+dx;S.pos[D.k][1]=D.p[1]+dy;body(D.k,...S.pos[D.k])}else if(s.op.t<.5||S.tuck[D.k])to(s,{hx:x,hy:y,cx:x,cy:y,lb:0});else to(s,{hx:x,hy:y});wake()});
addEventListener('pointerup',e=>{const D=drag;drag=null;if(!D)return;const k=D.k;
 if(!D.on){if(k=='sheet'){if(!S.panel)Do.panel()}else if(S.tuck[k]||!(k in wd))Do.open(k);else Do.focus(k);return}
 if(k=='sheet'){if(!S.panel){S.side=D.x<SW/2?'l':'r';S.hy=Math.max(60,Math.min(SH-60,D.y))}return layout()}
 if(S.mode=='side'){const s=D.x<56?'l':D.x>SW-56?'r':null,y=Math.max(60,Math.min(SH-60,D.y));if(S.open.includes(k)){if(s&&S.panel&&s==S.side)return Do.close(k);if(s){if(D.p)S.pos[k]=D.p;return Do.tuck(k,s,y)}if(S.tuck[k])return Do.open(k)}else if(!s){S.pos[k]=[Math.max(10,Math.min(SW-430,D.x-62)),Math.max(10,Math.min(200,D.y-44)),420,580];return Do.open(k)}apart(k);return layout()}
 if(k in wd&&D.y>690)return Do.close(k);if(!(k in wd)&&Math.hypot(D.x-D.x0,D.y-D.y0)>110)return Do.open(k);layout()});
st.addEventListener('click',e=>{const d=e.target.closest('[data-do]'),p=e.target.closest('[data-pic]'),c=e.target.closest('[data-b]');if(d){Do[d.dataset.do](id(d.dataset.k));return}if(p){Do.photo(id(p.closest('.bd').dataset.b),+p.dataset.pic,p);return}if(e.target.closest('.ph')){Do.big();return}if(c&&!e.target.closest('[data-g]'))Do.focus(id(c.dataset.b))});
st.addEventListener('dblclick',e=>{const g=e.target.closest('[data-g]');if(g&&!e.target.closest('button'))Do.max(id(g.dataset.g))});
addEventListener('keydown',e=>{if(e.key=='Escape'){if(S.big)Do.big();else if(S.photo)Do.unphoto();else if(S.max!=null)Do.max(S.max)}if((e.key=='Enter'||e.key==' ')&&document.activeElement.dataset.h){e.preventDefault();Do.open(id(document.activeElement.dataset.h))}});
/* shortcuts above the picture */
const reset=(o,f)=>{Que.length=0;S.pour=false;Do.drop();Object.assign(S,{mode:'win',open:o,f,max:null,panel:false,tuck:{},pos:{}});o.forEach(k=>delete un[k]);layout()};
const pick=k=>dom[k].b.querySelector('.pic'),sho=k=>Do.photo(k,0,pick(k));
const demo={feel(){reset([],null);later(.7,()=>Do.open(0));later(1.5,()=>Do.open('g'));later(2.3,()=>Do.open(3))},water(){reset([],null);later(.8,()=>Do.open(5));later(2.4,()=>Do.close(5));later(3.300,()=>Do.open(2))},photo(){reset([0],0);later(1,()=>sho(0));later(3.200,()=>{if(S.photo&&!S.big)Do.unphoto()})}};
const PICK=[['water','Water',[['rings','Rings','Small waves run out from the drop'],['swell','Swell','One wide, slow wave'],['pull','Pull','Chosen: the water is sucked in and swings back'],['jelly','Jelly','The water stays calm, the glass itself wobbles'],['none','Still','No waves at all']]],['photo','Photo',[['beside','Beside','Grows out on the right, joined by a neck'],['pour','Pour','Shrinks to a drop, flows over, then spreads'],['inside','Inside','The chat itself widens and holds the photo'],['lift','Lift','Chosen: rises above everything, the chats stay put']]],['feel','Bounce',[['calm','Calm','Slow, no bounce'],['now','Medium','Chosen'],['bouncy','Bouncy','Swings before it settles'],['quick','Quick','Fast and firm']]]];
const picks=()=>{$('#pick').innerHTML=PICK.map(([g,n,l])=>`<div class="pk" role="group" aria-label="${n}"><b>${n}</b>${l.map(([k,t])=>`<button data-v="${g}/${k}" aria-pressed="${V[g]==k}">${t}</button>`).join('')}<span>${l.find(x=>x[0]==V[g])[2]}</span></div>`).join('')};
const set=(g,k)=>{g=='feel'?feel(k):V[g]=k;picks()};
$('#pick').addEventListener('click',e=>{const t=e.target.closest('[data-v]');if(!t)return;const [g,k]=t.dataset.v.split('/');set(g,k);$(`[data-v="${g}/${k}"]`).focus();demo[g]();wake()});picks();
const TRY=[['Drops',()=>reset([],null)],['One chat',()=>reset([0],0)],['Three chats',()=>reset([0,'g',3],0)],['Open a photo',()=>{if(S.photo)return Do.unphoto();if(!(0 in wd))reset([0],0);later(S.mode=='win'?.35:0,()=>sho(0));wake()}],['Full screen',()=>{if(S.f==null)S.open=[S.f=0];Do.max(S.f)}],['Side mode',()=>S.mode=='win'?Do.side():Do.win()]];
$('#try').innerHTML=TRY.map((t,j)=>`<button data-t="${j}">${t[0]}</button>`).join('')+'<button id="slo" aria-pressed="false">Slow motion</button>';
$('#try').addEventListener('click',e=>{const t=e.target.closest('[data-t]');if(t)TRY[t.dataset.t][1]();else if(e.target.id=='slo'){slow=slow==1?.2:1;e.target.setAttribute('aria-pressed',slow!=1)}});
function fit(){const w=$('#fit').clientWidth,k=Math.min(1.5,w/SW);st.style.transform=`scale(${k})`;$('#fit').style.height=SH*k+'px';const q=Math.min(1.5,k*(devicePixelRatio||1));cv.width=SW*q;cv.height=SH*q;if(ready)paint()}
/* for pictures of single moments: #three,photo0,w200 */
const CMD=c=>{const m=c.match(/^([a-z]+):?(.*)$/),v=id(m[2]);({w:()=>{for(let i=0;i<v/1000*240;i++)step(1/240);paint()},set:()=>set(...m[2].split('/')),one:()=>reset([0],0),three:()=>reset([0,'g',3],0),open:()=>Do.open(v),close:()=>Do.close(v),max:()=>Do.max(v),photo:()=>sho(v),unphoto:Do.unphoto,big:Do.big,side:Do.side,win:Do.win,panel:Do.panel,tuck:()=>Do.tuck(v,'l',300)})[m[1]]()};
fit();addEventListener('resize',fit);
textures().then(()=>{ready=1;layout(1);paint();const h=location.hash.slice(1);if(h){document.querySelectorAll('.nav,.say,#pick').forEach(e=>e.style.display='none');document.body.style.cssText='margin:0;padding:0;max-width:none';fit();ready=0;h.split(',').forEach(CMD);let n=20;const again=()=>{paint();if(n--)requestAnimationFrame(again)};again()}});
