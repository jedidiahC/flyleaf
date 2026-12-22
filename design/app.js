{
const $=(s,e=document)=>e.querySelector(s),$$=(s,e=document)=>[...e.querySelectorAll(s)];
const app=$('#app'),view=$('#view'),pop=$('#pop');
const reduce=matchMedia('(prefers-reduced-motion: reduce)');
const IC={search:'<circle cx="9" cy="9" r="5.5"/><path d="M13.2 13.2L17 17"/>',back:'<path d="M12 4l-6 6 6 6"/>',toc:'<path d="M4 5.5h12M4 10h12M4 14.5h7"/>',type:'<path d="M2.5 15.5L7 4.5l4.500 11M4 12h6M12.500 15.500l2.700-6.500 2.800 6.500M13.400 13.500h3.700"/>',full:'<path d="M4 8V4h4M16 8V4h-4M4 12v4h4M16 12v4h-4"/>',x:'<path d="M5 5l10 10M15 5L5 15"/>',grid:'<path d="M3.500 3.500h5v5h-5zM11.500 3.500h5v5h-5zM3.500 11.500h5v5h-5zM11.500 11.500h5v5h-5z"/>',list:'<path d="M3.500 5h13M3.500 10h13M3.500 15h13"/>',down:'<path d="M6 8.500l4 4 4-4"/>',cloud:'<path d="M6 15.500a3.500 3.500 0 0 1-.3-7A4.500 4.500 0 0 1 14.300 8 3.800 3.800 0 0 1 14 15.500z"/>',minus:'<path d="M5 10h10"/>',plus:'<path d="M5 10h10M10 5v10"/>',side:'<path d="M3.500 4h13v12h-13zM8 4v12"/>',check:'<path d="M4.500 10.500l3.500 3.500 7.500-8"/>',menu:'<path d="M3.500 6h13M3.500 10h13M3.500 14h13"/>',width:'<path d="M3 4v12M17 4v12M6 10h8M8 8l-2 2 2 2M12 8l2 2-2 2"/>',page:'<path d="M5.500 3h9v14h-9z"/>',sun:'<path d="M10 3a7 7 0 1 0 0 14zM10 3a7 7 0 0 1 0 14"/>',up:'<path d="M5 12l5-5 5 5"/>'};
const ic=n=>`<svg class="i" viewBox="0 0 20 20" aria-hidden="true">${IC[n]}</svg>`;
const nf=n=>n.toLocaleString('en');
const store={get(){try{return JSON.parse(localStorage.flyleaf||'{}')}catch{return{}}},set(){try{localStorage.flyleaf=JSON.stringify({theme:S.theme,ty:S.ty,size:S.size,lay:S.lay})}catch{}}};
const saved=store.get(), root=document.documentElement;
const night0=root.dataset.theme?root.dataset.theme==='dark':matchMedia('(prefers-color-scheme: dark)').matches;
const S={v:'library',folder:null,q:'',sort:'title',fmt:'all',lay:'grid',size:1,theme:night0?'night':'day',sel:-1,hero:LIB.find(b=>b.t.startsWith('Thus')).id,top:0,index:null,offline:false,book:null,ch:7,off:0,page:1,zoom:'width',paper:null,side:true,ty:{face:'Literata',fs:20,w:640,lh:1.65},...saved};
S.ty={face:'Literata',fs:20,w:640,lh:1.65,...saved.ty};
const THEMES=[['day','Day','#FFFFFF','#1B1B1B'],['dusk','Dusk','#F6E1D4','#33211B'],['night','Night','#141416','#CFCDC9']];
const SORTS={title:'Title',recent:'Recently opened',size:'File size',pages:'Length'};
let toastT;const toast=m=>{const t=$('#toast');t.textContent=m;t.classList.add('on');clearTimeout(toastT);toastT=setTimeout(()=>t.classList.remove('on'),3200)};
let timers=[];const later=(f,ms)=>{const t=setTimeout(f,ms);timers.push(t);return t};
const clearTimers=()=>{timers.forEach(clearTimeout);timers=[]};
const setField=b=>{const f=field(b,S.theme);app.style.setProperty('--fg',f.bg);app.style.setProperty('--fi',f.ink);app.style.setProperty('--bar',S.theme==='night'||S.v==='pdf'?PAL[b.l][2]:PAL[b.l][0]);return f};
function theme(t){S.theme=t;app.dataset.t=t;store.set();
  if(S.v==='library')library(true);else if(S.book){setField(S.book);if(S.v==='epub'){opener()}else if(S.v==='pdf')drawPages()}
  $$('[data-theme-pick]').forEach(b=>b.setAttribute('aria-checked',b.dataset.themePick===t))}
function go(v){clearTimers();$('#toast').classList.remove('on');closePop();S.v=v;app.dataset.v=v;app.classList.remove('text')}

/* ---------- Library ---------- */
let rows=[],cols=1,cw=150,rh=250,gap=24,range='';
const coll=new Intl.Collator('en',{numeric:true});
const byTitle=(a,b)=>(a.l==='#')-(b.l==='#')||coll.compare(a.key,b.key);
LIB.sort(byTitle);
const order=[...LIB].sort((a,b)=>hash(a.t+a.id)-hash(b.t+b.id)); // order files are found while indexing
function query(){
  const q=S.q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const src=S.index!==null?order.slice(0,S.index):LIB;
  rows=src.filter(b=>(!S.folder||b.f===S.folder)&&(S.fmt==='all'||b.k===S.fmt)&&q.every(w=>(b.t+' '+b.a+' '+b.file).toLowerCase().includes(w)));
  const s={recent:(a,b)=>a.seen-b.seen,size:(a,b)=>b.mb-a.mb,pages:(a,b)=>b.pp-a.pp}[S.sort];if(s&&S.index===null)rows=[...rows].sort(s);
}
const heroOn=()=>!S.folder&&!S.q&&S.fmt==='all'&&S.index===null;
const leftOff=()=>{const p=BOOK[S.ch].p.map(x=>x.replace(/[_|]/g,'')),i=Math.floor((S.k||0)*(p.length-1)),ok=x=>x.length>50&&x.length<125;return p.slice(i).find(ok)||p.find(ok)||BOOK[S.ch].t};
function heroHTML(){const b=LIB.find(x=>x.id===S.hero),z=b.t.startsWith('Thus');
  const oth=LIB.filter(x=>x.p>0&&x.p<1&&x.id!==b.id).sort((a,b)=>a.seen-b.seen).slice(0,4);
  const left=Math.round(b.pp*(1-b.p)*1.6/60);
  return `<button class="big" data-open="${b.id}" aria-label="Open ${esc(b.t)}">${cover(b,160,{now:true})}</button><div class="txt">${z?`<blockquote>${esc(leftOff())}</blockquote><p>Where you left off in ${esc(b.t)}${BOOK[S.ch].n?', chapter '+BOOK[S.ch].n:', the prologue'}</p>`:`<h1>${esc(b.t)}</h1><p>Where you left off: page ${Math.max(1,Math.round(b.pp*b.p))} of ${b.pp}</p>`}<div class="row"><button class="btn" data-open="${b.id}">Continue</button><span>${Math.round(b.p*100)}%${left>=1?`, about ${left} hour${left>1?'s':''} left`:''}</span></div></div><div class="others">${oth.map(o=>`<button data-hero="${o.id}" aria-label="Show ${esc(o.t)}">${cover(o,92,{now:true})}<small>${Math.round(o.p*100)}%</small></button>`).join('')}</div>`}
const folderBtn=(f,n)=>`<button class="f" data-folder="${esc(f||'')}" aria-current="${S.folder===(f||null)}"><span>${f||'All books'}</span><small>${nf(n)}</small></button>`;
function library(keep){
  if(!keep||!$('#side')){S.v='library';app.dataset.v='library'}
  const y=$('#scroll')?.scrollTop??S.top;query();
  $('#where').textContent='';
  view.innerHTML=`<aside id="side"><nav aria-label="Folders">${folderBtn('',S.index??LIB.length)}<h2>Folders</h2>${FOLDERS.map(([f])=>folderBtn(f,(S.index!==null?order.slice(0,S.index):LIB).filter(b=>b.f===f).length)).join('')}</nav><div class="themes" role="radiogroup" aria-label="Theme">${THEMES.map(([k,n,c])=>`<button role="radio" data-theme-pick="${k}" aria-checked="${S.theme===k}"><i style="background:${c}"></i>${n}</button>`).join('')}</div></aside>
  <main id="main"><div id="scroll">${heroOn()?`<section id="hero" aria-label="Continue reading">${heroHTML()}</section>`:''}
  <div id="tools"><h1></h1><span class="n"></span><i class="sp"></i><label class="find">${ic('search')}<input id="q" type="search" autocomplete="off" spellcheck="false" aria-label="Search books" placeholder="Search"><kbd>Ctrl K</kbd></label>
  <div class="seg" role="radiogroup" aria-label="Format">${[['all','All'],['pdf','PDF'],['epub','EPUB']].map(([k,n])=>`<button role="radio" data-fmt="${k}" aria-checked="${S.fmt===k}">${n}</button>`).join('')}</div>
  <button class="dd" id="sort" aria-haspopup="true" aria-expanded="false">${SORTS[S.sort]}${ic('down')}</button><button class="ib" id="lay" aria-label="${S.lay==='grid'?'Show as list':'Show as covers'}">${ic(S.lay==='grid'?'list':'grid')}</button></div>
  <div id="note"></div><div id="grid"></div></div><nav id="rail" aria-label="Jump to letter"></nav><footer id="foot"></footer></main>`;
  $('#q').value=S.q;const f=LIB.find(b=>b.id===S.hero);if(f)setField(f);
  $('#scroll').addEventListener('scroll',paint,{passive:true});
  results();if(keep||S.top){$('#scroll').scrollTop=y;paint()}
}
function results(){
  query();const n=rows.length;
  $('#tools h1').textContent=S.q?`“${S.q.trim()}”`:S.folder||'All books';$('#tools .n').textContent=`${nf(n)} ${n===1?'book':'books'}`;
  const note=$('#note');
  if(S.index!==null)note.innerHTML=`<div class="band"><div class="spec" aria-hidden="true">${Object.keys(PAL).map((l,i)=>`<i style="height:${S.index/LIB.length>=i/27?22:4}px;background:${S.index/LIB.length>=i/27?PAL[l][0]:'var(--line)'}"></i>`).join('')}</div><p><b>Reading your shelves: ${nf(S.index)} of ${nf(LIB.length)}.</b> Anything you can see is ready to open. They sort themselves out once the last one is in.</p></div>`;
  else if(S.offline)note.innerHTML=`<div class="band"><p><b>Google Drive isn’t connected.</b> The ${LIB.filter(b=>b.cached).length} books kept on this PC still open. The rest come back when Drive does.</p><i class="sp"></i><button class="btn" data-act="online">Try again</button></div>`;
  else note.innerHTML='';
  layout();range='';
  const g=$('#grid');
  if(!n){g.style.height='auto';g.innerHTML=S.q?`<div class="empty"><div><h2>Nothing matches “${esc(S.q.trim())}”${S.folder?` in ${esc(S.folder)}`:''}.</h2><p>Search looks at titles, authors and filenames. A shorter word often finds a badly named file.</p><div class="row">${S.folder?`<button class="btn" data-act="everywhere">Look in all ${nf(LIB.length)} books</button>`:''}<button class="btn q" data-act="clear">Clear search</button></div></div></div>`
    :S.index!==null?`<div class="empty"><div><h2>Nothing from here yet.</h2><p>Still reading the shelves. Books from this folder appear as they are found.</p></div></div>`
    :`<div class="empty"><div class="shelf" aria-hidden="true"><i></i><i></i><i></i></div><div><h2>${S.fmt==='all'?`${esc(S.folder)} is empty.`:`No ${S.fmt.toUpperCase()}s in ${esc(S.folder)}.`}</h2><p>${S.fmt==='all'?'Put a PDF or EPUB in this folder on Drive and it will turn up here by itself.':'There may be some in the other format.'}</p><div class="row">${S.fmt==='all'?'<button class="btn" data-act="explorer">Open folder in Explorer</button>':'<button class="btn" data-act="anyfmt">Show every format</button>'}</div></div></div>`}
  rail();paint();foot();
}
function layout(){
  const g=$('#grid'),W=g.clientWidth;
  if(S.lay==='list'){cols=1;rh=44}else{const min=[116,148,188][S.size];gap=[20,26,30][S.size];cols=Math.max(2,Math.floor((W+gap)/(min+gap)));cw=Math.floor((W-(cols-1)*gap)/cols);rh=Math.round(cw*1.5)+30+18}
  if(rows.length)g.style.height=Math.ceil(rows.length/cols)*rh+'px';
}
const cap=b=>b.broken?'':b.p>0&&b.p<1?`<span class="track"><i style="width:${b.p*100}%"></i></span><b>${Math.round(b.p*100)}%</b>`:`${b.p===1?'Finished':`${b.k.toUpperCase()}, ${b.pp} pages`}${b.cached?'':ic('cloud')}`;
const ago=d=>d<1?'Today':d<2?'Yesterday':d<30?`${d} days ago`:d<365?`${Math.round(d/30)||1} months ago`.replace(/^1 months/,'1 month'):'Over a year ago';
const hl=t=>{const w=S.q.trim();if(!w)return esc(t);const i=t.toLowerCase().indexOf(w.toLowerCase());return i<0?esc(t):esc(t.slice(0,i))+'<mark>'+esc(t.slice(i,i+w.length))+'</mark>'+esc(t.slice(i+w.length))};
function paint(){ // draws only visible rows, plus two either side
  const sc=$('#scroll'),g=$('#grid');if(!g)return;S.top=sc.scrollTop;
  const rl=$('#rail'),tb=$('#tools').getBoundingClientRect(),mb=$('#main').getBoundingClientRect();
  rl.style.top=tb.bottom-mb.top+4+'px';rl.style.bottom='44px';rl.classList.toggle('tight',rl.clientHeight<390);
  if(!rows.length)return;
  const y=sc.scrollTop-g.offsetTop,a=Math.max(0,Math.floor(y/rh)-2),z=Math.min(Math.ceil(rows.length/cols),Math.ceil((y+sc.clientHeight)/rh)+2),key=[a,z,cols,cw,S.lay,S.sel].join();
  const first=rows[Math.min(rows.length-1,Math.max(0,Math.floor((y+90)/rh))*cols)];$$('button',rl).forEach(b=>b.setAttribute('aria-current',b.dataset.l===first?.l));
  if(key===range)return;range=key;
  const had=document.activeElement?.dataset?.i,out=[];
  for(let i=a*cols;i<Math.min(rows.length,z*cols);i++){const b=rows[i],t=i===(S.sel<0?a*cols:S.sel)?0:-1,at=`data-i="${i}" data-open="${b.id}" tabindex="${t}"`;
    out.push(S.lay==='list'?`<button class="ln" ${at} style="top:${i*rh}px"><i class="sw" style="background:${PAL[b.l][0]}"></i><b>${hl(b.t)}</b><small class="au">${esc(b.a||b.f)}</small><small class="ty">${b.k.toUpperCase()}</small><small>${b.p>0&&b.p<1?Math.round(b.p*100)+'%':b.pp+' p'}</small><small class="wh">${ago(b.seen)}</small></button>`
    :`<button class="bk" ${at} aria-label="${esc(b.t)}, ${b.k.toUpperCase()}${b.cached?'':', on Drive'}" style="left:${i%cols*(cw+gap)}px;top:${Math.floor(i/cols)*rh}px;width:${cw}px">${cover(b,cw)}<span class="cap">${cap(b)}</span></button>`)}
  g.innerHTML=out.join('');
  if(had!==undefined)$(`[data-i="${had}"]`,g)?.focus({preventScroll:true});
  $$('.cv[data-cv]:not(.on)',g).forEach(c=>{const id=+c.dataset.cv;setTimeout(()=>{loaded.add(id);$$(`.cv[data-cv="${id}"]`).forEach(e=>e.classList.add('on'))},reduce.matches?0:120+hash('d'+id)%700)});
}
function rail(){const r=$('#rail');if(S.sort!=='title'||S.index!==null||rows.length<60){r.innerHTML='';return}
  const c={};rows.forEach(b=>c[b.l]=(c[b.l]||0)+1);
  r.innerHTML=Object.keys(PAL).map(l=>`<button data-l="${l}" tabindex="-1" ${c[l]?'':'disabled'} aria-label="${l==='#'?'Numbers':l}, ${c[l]||0} books">${l}<i style="background:${PAL[l][0]}"></i></button>`).join('')}
function foot(b){const f=$('#foot');if(!f)return;
  if(b)f.innerHTML=`<span><b>${esc(b.t)}</b></span><span>${esc(b.file)}</span><i class="sp"></i><span style="flex:none">${b.mb<.1?'0 bytes':b.mb+' MB'}, ${b.cached?'on this PC':'on Drive'}</span>`;
  else f.innerHTML=`<span>${nf(S.index??LIB.length)} books, ${LIB.filter(b=>b.cached).length} kept on this PC</span><i class="sp"></i><span style="flex:none">${S.offline?'Drive not connected':'Drive connected'}</span><button data-act="keys" style="flex:none">Shortcuts <kbd>?</kbd></button>`}
function select(i){if(!rows.length)return;S.sel=Math.max(0,Math.min(rows.length-1,i));const sc=$('#scroll'),g=$('#grid'),t=g.offsetTop+Math.floor(S.sel/cols)*rh;
  if(t<sc.scrollTop+80)sc.scrollTop=t-80;else if(t+rh>sc.scrollTop+sc.clientHeight)sc.scrollTop=t+rh-sc.clientHeight+8;
  range='';paint();$(`[data-i="${S.sel}"]`)?.focus({preventScroll:true});foot(rows[S.sel])}
function pickFolder(f){S.folder=f||null;S.sel=-1;S.top=0;closePop();$('#scroll').scrollTop=0;library()}
function index(){go('library');S.index=60;S.folder=null;S.q='';S.fmt='all';S.top=0;library();
  const step=()=>{if(S.index===null)return;S.index=Math.min(LIB.length,S.index+31);if(S.index===LIB.length){S.index=null;S.v==='library'&&library(true);toast('All 1,583 books are in.');return}
    if(S.v==='library'){results();$$('#side .f small').forEach((s,i)=>{const src=order.slice(0,S.index);s.textContent=nf(i?src.filter(b=>b.f===FOLDERS[i-1][0]).length:src.length)})}setTimeout(step,130)};setTimeout(step,500)}

/* ---------- Opening ---------- */
let back=null;
function open(b,slow){back=b.id;S.book=b;
  if(b.broken)return broken(b);
  if(!b.cached&&S.offline)return offlineBook(b);
  if(b.cached&&!slow)return read(b);
  go('opening');setField(b);$('#where').textContent='';
  view.innerHTML=`<section id="open">${cover(b,220,{now:true})}<div class="txt"><h2>Fetching from Drive</h2><div class="track" role="progressbar" aria-label="Fetching from Drive" aria-valuemin="0" aria-valuemax="100"><i style="width:0"></i></div><p id="op"></p><p id="op2">After this it opens straight away.</p><button class="btn q" data-act="library">Cancel</button></div></section>`;
  $('#open .btn').focus({preventScroll:true});
  const t0=performance.now(),D=slow?1e9:1500+hash(b.t)%800;
  const tick=()=>{if(S.v!=='opening'||S.book!==b)return;const k=slow?Math.min(.38,(performance.now()-t0)/3000):Math.min(1,(performance.now()-t0)/D);
    $('#open .track i').style.width=k*100+'%';$('#open .track').setAttribute('aria-valuenow',Math.round(k*100));$('#op').textContent=`${(k*b.mb).toFixed(1)} of ${b.mb} MB`;
    if(slow&&k===.38){$('#op2').textContent='Drive is being slow. You can go back to the library and this will carry on without you.';$('#open .btn').textContent='Keep browsing';return}
    if(k<1)later(tick,60);else{b.cached=true;later(()=>read(b),120)}};tick()}
function read(b){if(!b.p)b.p=.01;b.seen=0;b.k==='epub'?epub(b):pdf(b)}
const message=(b,h,p,btns,dl='')=>{go('message');$('#where').textContent='';view.innerHTML=`<section class="full">${b?cover(b,180,{now:true}):''}<div class="txt"><h2>${h}</h2><p>${p}</p>${dl}<div class="row">${btns}</div></div></section>`;$('.full .btn')?.focus({preventScroll:true})};
const broken=b=>message({...b,broken:true},'This one won’t open.','The file is empty, so the upload to Drive probably never finished. If you still have the original, copying it over this one will fix it.','<button class="btn" data-act="library">Back to library</button><button class="btn q" data-act="explorer">Show in Explorer</button><button class="btn q" data-act="retry">Try again</button>',`<dl><dt>File</dt><dd>${esc(b.file)}</dd><dt>Folder</dt><dd>${esc(b.f)}</dd><dt>Size</dt><dd>0 bytes</dd></dl>`);
const offlineBook=b=>message(b,'This book is still on Drive.','Google Drive isn’t connected, and there is no copy on this PC yet. Once Drive is back it takes about two seconds to fetch.','<button class="btn" data-act="library">Back to library</button><button class="btn q" data-act="retry">Try again</button>');
function home(){go('library');library();const i=rows.findIndex(b=>b.id===back);S.sel=i;if(i>=0){range='';paint();$(`[data-i="${i}"]`)?.focus({preventScroll:true})}}

/* ---------- EPUB ---------- */
const words=BOOK.map(c=>c.p.join(' ').split(' ').length),total=words.reduce((a,b)=>a+b,0);let idle;
const FACES=[['Literata','Literata'],['"Source Serif 4"','Source Serif'],['"Atkinson Hyperlegible"','Atkinson']];
const applyType=()=>{const e=$('#ep');if(!e)return;const t=S.ty;e.style.setProperty('--face',t.face+(t.face.includes('Atk')?',sans-serif':',Georgia,serif'));e.style.setProperty('--fs',t.fs+'px');e.style.setProperty('--lh',Math.round(t.fs*t.lh)+'px');e.style.setProperty('--meas',t.w+'px');store.set()};
function opener(){const o=$('.open .mo');if(o)o.innerHTML=motif({t:S.book.t+S.ch},field(S.book,S.theme))}
function epub(b){go('epub');setField(b);
  if(!b.t.startsWith('Thus'))toast('In this prototype every EPUB opens the same sample text.');
  const parts=[...new Set(BOOK.map(c=>c.s))];
  view.innerHTML=`<section id="ep"><div id="text" tabindex="0" aria-label="${esc(b.t)}"></div><div class="top"><button class="ib" data-act="library" aria-label="Back to library">${ic('back')}</button><button class="ib" data-pop="toc" aria-label="Contents" aria-expanded="false">${ic('toc')}</button><div class="t">${esc(b.t)}</div><i class="sp"></i><button class="ib" data-pop="type" aria-label="Type and theme" aria-expanded="false">${ic('type')}</button><button class="ib" data-act="full" aria-label="Full screen">${ic('full')}</button></div>
  <div class="bot"><div class="r"><span id="l1"></span><span id="l2"></span></div><div id="chap">${parts.map(p=>{const ix=BOOK.findIndex(c=>c.s===p),w=words.filter((_,i)=>BOOK[i].s===p).reduce((a,b)=>a+b,0);return `<button data-ch="${ix}" data-part="${p}" style="flex:${w}" aria-label="Go to ${p.toLowerCase()}"><i><u></u></i></button>`}).join('')}</div></div></section>`;
  applyType();chapter(S.ch,S.off);
  const T=$('#text');T.addEventListener('scroll',()=>{prog();away(true)},{passive:true});
  $('#ep').addEventListener('pointermove',e=>{const r=$('#ep').getBoundingClientRect();if(e.clientY-r.top<90||r.bottom-e.clientY<70)away(false)});
  $('#ep').addEventListener('focusin',e=>{if(e.target.closest('.top,.bot'))away(false)});
  T.focus({preventScroll:true})}
function away(on){const e=$('#ep');if(!e)return;clearTimeout(idle);
  if(on){if(!pop.innerHTML&&!e.contains(document.activeElement?.closest?.('.top,.bot'))&&$('#text').scrollTop>40)e.classList.add('away');else e.classList.remove('away')}
  else{e.classList.remove('away');idle=setTimeout(()=>away(true),2600)}}
const md=t=>esc(t).replace(/_([^_]+)_/g,'<em>$1</em>');
function chapter(i,off=0){S.ch=Math.max(0,Math.min(BOOK.length-1,i));const c=BOOK[S.ch],n=BOOK[S.ch+1],T=$('#text');
  T.innerHTML=`<header class="open"><span class="mo"></span><div class="in"><p>${c.n?`${c.s}, chapter ${c.n}`:c.s}</p><h1>${esc(c.t)}</h1></div></header><article id="copy">${c.p.map(p=>p[0]==='#'?`<h3>${p.slice(1)}</h3>`:p[0]==='|'?`<p class="v">${md(p.slice(1))}</p>`:`<p>${md(p)}</p>`).join('')}${n?`<button class="next" data-ch="${S.ch+1}"><span><small>Next chapter</small>${esc(n.t)}</span>${ic('back').replace('class="i"','class="i" style="transform:scaleX(-1)"')}</button>`:''}</article>`;
  opener();T.scrollTop=off;$('#where').textContent='';prog();$('#ep').classList.remove('away')}
function prog(){const T=$('#text'),max=Math.max(1,T.scrollHeight-T.clientHeight),k=Math.min(1,T.scrollTop/max);S.off=T.scrollTop;S.k=k;
  app.classList.toggle('text',T.scrollTop>$('.open').offsetHeight-56);
  const done=words.slice(0,S.ch).reduce((a,b)=>a+b,0)+words[S.ch]*k,p=done/total;S.book.p=Math.max(.01,Math.min(1,p));
  const m=Math.ceil(words[S.ch]*(1-k)/240);$('#l1').textContent=k>=.995?'End of chapter':`${BOOK[S.ch].t}, ${m} minute${m===1?'':'s'} left`;$('#l2').textContent=Math.round(p*100)+'%';
  let acc=0;$$('#chap button').forEach(b=>{const w=words.filter((_,i)=>BOOK[i].s===b.dataset.part).reduce((a,b)=>a+b,0);$('u',b).style.width=Math.max(0,Math.min(1,(done-acc)/w))*100+'%';acc+=w})}
const turn=d=>{const T=$('#text'),step=T.clientHeight-Math.round(S.ty.fs*S.ty.lh)*2-52,max=T.scrollHeight-T.clientHeight;
  if(d>0&&T.scrollTop>=max-2)return S.ch<BOOK.length-1&&chapter(S.ch+1);if(d<0&&T.scrollTop<=0){if(S.ch>0){chapter(S.ch-1);T.scrollTop=1e7}return}
  T.scrollTo({top:T.scrollTop+d*step,behavior:reduce.matches?'auto':'smooth'})};

/* ---------- PDF ---------- */
let Z=1;
const paper=()=>S.paper||(S.theme==='night'?'dark':S.theme==='dusk'?'dim':'white');
const pg=(i,z)=>`<span class="fr" style="width:${612*z}px;height:${792*z}px"><span class="pp paper-${paper()}" style="transform:scale(${z})">${PDF[i](esc(S.book.t))}${i?`<span class="no">${i+1}</span>`:''}</span></span>`;
function pdf(b){go('pdf');setField(b);S.page=b.t.startsWith('Virtual')?3:1;$('#where').textContent='';
  if(!b.t.startsWith('Virtual'))toast('In this prototype every PDF opens the same eight sample pages.');
  view.innerHTML=`<section id="pd"><div class="top"><button class="ib" data-act="library" aria-label="Back to library">${ic('back')}</button><button class="ib" data-act="side" aria-label="Page thumbnails" aria-pressed="${S.side}">${ic('side')}</button><div class="t">${esc(b.t)}</div>
  <div class="pn"><button class="ib" data-page="-1" aria-label="Previous page">${ic('up')}</button><input id="pn" inputmode="numeric" aria-label="Page number"><span>of ${PDF.length}</span><button class="ib" data-page="1" aria-label="Next page">${ic('down')}</button></div><i class="sp"></i>
  <button class="ib hide" data-z="-" aria-label="Zoom out">${ic('minus')}</button><button class="zm" data-pop="zoom" aria-haspopup="true" aria-expanded="false" aria-label="Zoom level"></button><button class="ib hide" data-z="+" aria-label="Zoom in">${ic('plus')}</button><button class="ib" data-pop="paper" aria-label="Page brightness" aria-expanded="false">${ic('sun')}</button><button class="ib hide" data-act="full" aria-label="Full screen">${ic('full')}</button></div>
  <div class="body">${S.side?'<nav id="thumbs" aria-label="Pages"></nav>':''}<div id="pages" tabindex="0" aria-label="${esc(b.t)}"></div></div></section>`;
  const P=$('#pages');P.addEventListener('scroll',seePage,{passive:true});P.addEventListener('wheel',e=>{if(e.ctrlKey){e.preventDefault();zoom(e.deltaY<0?'+':'-')}},{passive:false});
  drawPages();P.focus({preventScroll:true})}
function drawPages(){const P=$('#pages');if(!P)return;const p=S.page;
  Z=S.zoom==='width'?Math.min(2,(P.clientWidth-56)/612):S.zoom==='page'?(P.clientHeight-48)/792:S.zoom;if(S.zoom==='width')Z=Math.min(Z,1.45);
  P.innerHTML=PDF.map((_,i)=>pg(i,Z)).join('');const t=$('#thumbs');if(t)t.innerHTML=PDF.map((_,i)=>`<button data-go="${i+1}" aria-label="Page ${i+1}">${pg(i,120/612)}${i+1}</button>`).join('');
  $('.zm').textContent=Math.round(Z*100)+'%';goPage(p,true)}
function goPage(n,now){S.page=Math.max(1,Math.min(PDF.length,n||1));const P=$('#pages'),f=$$(':scope > .fr',P)[S.page-1];P.scrollTo({top:f.offsetTop-24,behavior:now||reduce.matches?'auto':'smooth'});marks()}
function seePage(){const P=$('#pages'),y=P.scrollTop+P.clientHeight*.4,f=$$(':scope > .fr',P);let n=1;f.forEach((e,i)=>{if(e.offsetTop<=y)n=i+1});if(P.scrollTop>=P.scrollHeight-P.clientHeight-2)n=f.length;if(n!==S.page||!$('#pn').value){S.page=n;marks()}S.book.p=Math.max(.01,S.page/PDF.length)}
function marks(){if(document.activeElement!==$('#pn'))$('#pn').value=S.page;$$('#thumbs button').forEach((b,i)=>{const on=i+1===S.page;b.setAttribute('aria-current',on);if(on){const t=$('#thumbs');if(b.offsetTop-t.offsetTop<t.scrollTop||b.offsetTop-t.offsetTop+180>t.scrollTop+t.clientHeight)t.scrollTop=b.offsetTop-t.offsetTop-60}})}
const STEPS=[.5,.67,.8,.9,1,1.1,1.25,1.5,1.75,2,3];
function zoom(z){S.zoom=z==='+'?STEPS.find(s=>s>Z+.01)||3:z==='-'?[...STEPS].reverse().find(s=>s<Z-.01)||.5:z;drawPages()}

/* ---------- Popovers ---------- */
let opener0=null;
function closePop(focus){if(!pop.innerHTML)return;pop.innerHTML='';opener0?.setAttribute('aria-expanded',false);if(focus)opener0?.focus?.();opener0=null;$('#side')?.classList.remove('show')}
function menu(btn,html,cls='menu',id=''){const same=opener0===btn&&pop.innerHTML;closePop();if(same)return;opener0=btn;btn?.setAttribute('aria-expanded',true);if(S.v==='epub')away(false);
  pop.innerHTML=`<div class="panel ${cls}" ${id?`id="${id}"`:''} role="dialog">${html}</div>`;const p=pop.firstChild;
  if(cls==='menu'){const a=app.getBoundingClientRect(),r=btn.getBoundingClientRect();p.style.top=r.bottom-a.top+6+'px';p.style.right=Math.max(8,a.right-r.right)+'px'}
  else if(id!=='sheet'){p.style.top='100px'}
  ($('button[aria-current=true]',p)||$('button[aria-checked=true]',p)||$('button',p))?.focus({preventScroll:id!=='toc'})}
const item=(at,t,on)=>`<button ${at} aria-checked="${!!on}">${t}${on?ic('check'):''}</button>`;
const POPS={
  toc:b=>{let s='';menu(b,BOOK.map((c,i)=>`${c.s!==s?`<h3>${s=c.s}</h3>`:''}<button data-ch="${i}" aria-current="${i===S.ch}"><span>${esc(c.t)}</span><small>${Math.ceil(words[i]/240)} min</small></button>`).join(''),'','toc');$('#toc [aria-current=true]')?.scrollIntoView({block:'center'})},
  type:b=>menu(b,typeHTML(),'','type'),
  zoom:b=>menu(b,item('data-zoom="width"','Fit width',S.zoom==='width')+item('data-zoom="page"','Fit page',S.zoom==='page')+[.8,1,1.25,1.5,2].map(z=>item(`data-zoom="${z}"`,z*100+'%',S.zoom===z)).join('')),
  paper:b=>menu(b,item('data-paper=""','Match theme',!S.paper)+[['white','White page'],['dim','Dimmed page'],['dark','Dark page']].map(([k,n])=>item(`data-paper="${k}"`,n,S.paper===k)).join(''))};
const step=(k,l,v)=>`<div class="st"><span>${l}</span><button class="ib" data-st="${k}-" aria-label="Less ${l.toLowerCase()}">${ic('minus')}</button><output>${v}</output><button class="ib" data-st="${k}+" aria-label="More ${l.toLowerCase()}">${ic('plus')}</button></div>`;
const typeHTML=()=>`<div class="g" role="radiogroup" aria-label="Theme">${THEMES.map(([k,n,c,i])=>`<button class="th" role="radio" data-theme-pick="${k}" aria-checked="${S.theme===k}" style="background:${c};color:${i}"><b>Aa</b>${n}</button>`).join('')}</div><div class="g" role="radiogroup" aria-label="Typeface">${FACES.map(([f,n])=>`<button class="fa" role="radio" data-face='${f}' aria-checked="${S.ty.face===f}"><b style='font-family:${f}'>Ag</b>${n}</button>`).join('')}</div>${step('fs','Size',S.ty.fs+' px')}${step('w','Line width',S.ty.w+' px')}${step('lh','Line spacing',S.ty.lh.toFixed(2))}`;
const reType=()=>{applyType();if($('#type'))$('#type').innerHTML=typeHTML();prog()};
function setType(k,d){const L={fs:[14,32,1],w:[480,840,40],lh:[1.35,2,.05]}[k],T=$('#text'),r=T.scrollTop/T.scrollHeight;S.ty[k]=+Math.max(L[0],Math.min(L[1],S.ty[k]+d*L[2])).toFixed(2);reType();T.scrollTop=r*T.scrollHeight}
const KEYS=[['Search','Ctrl K'],['Move between books','Arrows'],['Open','Enter'],['Back','Esc'],['Jump to a letter','Shift A to Z'],['Cover size','Ctrl + and −'],['Next screen or page','Space'],['Contents or thumbnails','T'],['Type and theme','A'],['Bigger, smaller','+ and −'],['Change theme','D'],['Go to page','G'],['Fit width, fit page','W, F'],['Full screen','F11']];
const sheet=()=>menu(document.activeElement,`<h2>Shortcuts</h2><div class="c">${KEYS.map(([a,b])=>`<div><span>${a}</span><kbd>${b}</kbd></div>`).join('')}</div>`,'','sheet');
const protoMenu=b=>menu(b,`<p>Not part of the app. Jumps to states that are hard to reach by clicking. Most titles are samples.</p>${[['index','First run, indexing'],['pending','Covers still arriving'],['fetch','Fetching from Drive'],['slow','Drive is slow'],['offline','Drive not connected'],['broken','File that won’t open'],['empty','Empty folder'],['none','No search results']].map(([k,n])=>`<button data-state="${k}">${n}</button>`).join('')}`);
const STATES={index,pending(){go('library');loaded.clear();S.folder='Computer Science';S.q='';S.fmt='all';S.top=0;library()},
  fetch(){const b=LIB.find(b=>b.t.startsWith('SPARC'));b.cached=false;open(b)},slow(){open(LIB.find(b=>b.t==='Creative Illustration'),true)},
  offline(){go('library');S.offline=true;S.folder='Art';S.q='';S.top=0;library()},broken(){open(LIB.find(b=>b.t==='0043 scan'))},
  empty(){go('library');S.q='';S.fmt='all';S.top=0;S.folder='日本語';library()},none(){go('library');S.folder='Design';S.fmt='all';S.top=0;S.q='marginalia';library()}};
const full=()=>{(document.fullscreenElement?document.exitFullscreen():app.requestFullscreen?.())?.catch?.(()=>toast('Full screen isn’t available in this frame.'))};
const ACT={library:home,clear(){S.q='';library();$('#q').focus()},everywhere(){S.folder=null;library()},anyfmt(){S.fmt='all';library()},explorer(){toast('The real app opens Explorer here.')},online(){S.offline=false;library();toast('Drive is back.')},
  retry(){if(S.book.broken)toast('Still empty. Nothing has changed on Drive.');else open(S.book)},keys:sheet,full,side(){S.side=!S.side;const p=S.page;pdf(S.book);goPage(p,true)}};

/* ---------- Events ---------- */
app.addEventListener('click',e=>{const t=e.target.closest('button');if(!t){if(!e.target.closest('.panel,#side'))closePop();return}const d=t.dataset;
  if(t.id==='proto')return protoMenu(t);
  if(t.id==='menu'){$('#side')?.classList.toggle('show');return}
  if(t.id==='sort')return menu(t,Object.entries(SORTS).map(([k,n])=>item(`data-sort="${k}"`,n,S.sort===k)).join('')+(S.lay==='grid'?'<p style="margin-bottom:2px">Cover size</p>'+['Small','Medium','Large'].map((n,i)=>item(`data-size="${i}"`,n,S.size===i)).join(''):''));
  if(t.id==='lay'){S.lay=S.lay==='grid'?'list':'grid';S.sel=-1;store.set();library();return $('#lay').focus()}
  if(d.state){closePop();S.offline=false;S.sel=-1;return STATES[d.state]()}
  if(d.act)return closePop(),ACT[d.act]();
  if(d.themePick){theme(d.themePick);if($('#type'))$('#type').innerHTML=typeHTML();return $(`[data-theme-pick=${d.themePick}]`)?.focus()}
  if(d.folder!==undefined)return pickFolder(d.folder);
  if(d.fmt){S.fmt=d.fmt;S.sel=-1;library();return $(`[data-fmt=${d.fmt}]`).focus()}
  if(d.sort){S.sort=d.sort;S.sel=-1;closePop();library(true);return $('#sort').focus()}
  if(d.size){S.size=+d.size;store.set();closePop();library(true);return $('#sort').focus()}
  if(d.hero){S.hero=+d.hero;setField(LIB.find(b=>b.id===S.hero));$('#hero').innerHTML=heroHTML();return $('#hero .btn').focus({preventScroll:true})}
  if(d.l){const i=rows.findIndex(b=>b.l===d.l);$('#scroll').scrollTop=$('#grid').offsetTop+Math.floor(i/cols)*rh-76;return}
  if(d.open)return open(LIB.find(b=>b.id===+d.open));
  if(d.pop)return POPS[d.pop](t);
  if(d.ch){closePop();chapter(+d.ch);return $('#text').focus({preventScroll:true})}
  if(d.face){S.ty.face=d.face;reType();return $('.fa[aria-checked=true]').focus()}
  if(d.st){setType(d.st.slice(0,-1),d.st.endsWith('+')?1:-1);return $(`[data-st="${d.st}"]`).focus()}
  if(d.page)return goPage(S.page+ +d.page);if(d.go)return goPage(+d.go);if(d.z)return zoom(d.z);
  if(d.zoom){closePop(true);return zoom(isNaN(d.zoom)?d.zoom:+d.zoom)}
  if(d.paper!==undefined){S.paper=d.paper||null;closePop(true);return drawPages()}
});
app.addEventListener('input',e=>{if(e.target.id!=='q')return;const had=!!$('#hero');S.q=e.target.value;S.sel=-1;
  if(had!==heroOn()){const c=e.target.selectionStart;S.top=0;library();$('#scroll').scrollTop=0;const q=$('#q');q.focus();q.setSelectionRange(c,c)}else{$('#scroll').scrollTop=0;results()}});
app.addEventListener('change',e=>{if(e.target.id==='pn'){const n=parseInt(e.target.value);e.target.blur();goPage(n||S.page);$('#pages').focus({preventScroll:true})}});
view.addEventListener('pointerover',e=>{if(S.v!=='library')return;const b=e.target.closest('[data-i]');if(b)foot(rows[b.dataset.i]);else if($('#foot kbd')===null)foot()});
addEventListener('keydown',e=>{const k=e.key,ctrl=e.ctrlKey||e.metaKey,inp=/INPUT/.test(e.target.tagName),stop=()=>e.preventDefault();
  if(k==='Escape'){stop();if(pop.innerHTML)return closePop(true);if(inp&&S.v==='library'){if(S.q){S.q='';library();$('#q').focus()}else e.target.blur();return}if(S.v!=='library')home();else if(S.q||S.folder)S.q?ACT.clear():pickFolder('');return}
  if(k==='F11'){stop();return full()}
  if(ctrl&&k.toLowerCase()==='k'){stop();if(S.v!=='library')home();$('#q').focus();return $('#q').select()}
  if(S.v==='library'&&ctrl&&'+=-'.includes(k)){stop();S.size=Math.max(0,Math.min(2,S.size+(k==='-'?-1:1)));store.set();return library(true)}
  if(inp){if(S.v==='library'&&k==='ArrowDown'){stop();select(0)}return}
  if(ctrl||e.altKey)return;
  if(k==='?')return sheet();
  if(pop.innerHTML){if(k==='ArrowDown'||k==='ArrowUp'){stop();const b=$$('button',pop),i=b.indexOf(document.activeElement);b[(i+(k==='ArrowDown'?1:-1)+b.length)%b.length]?.focus()}return}
  if(k==='d')return theme(THEMES[(THEMES.findIndex(t=>t[0]===S.theme)+1)%3][0]);
  if(S.v==='library'){
    if(k==='/'){stop();return $('#q').focus()}
    if(e.shiftKey&&/^[A-Z]$/.test(k)){const i=rows.findIndex(b=>b.l===k);if(i>=0&&S.sort==='title')select(i);return}
    const m={ArrowRight:1,ArrowLeft:-1,ArrowDown:cols,ArrowUp:-cols}[k];if(m&&!e.target.closest?.('#side,#tools,#hero')){stop();return select(S.sel<0?Math.max(0,Math.floor((S.top-$('#grid').offsetTop+72)/rh)*cols):S.sel+m)}
    if(m&&e.target.closest?.('#side')&&Math.abs(m)>=cols){stop();const b=$$('#side .f'),i=b.indexOf(document.activeElement);b[i+Math.sign(m)]?.focus()}
  }
  const btn=e.target.closest?.('button');
  if(S.v==='epub'){
    if([' ','PageDown','ArrowRight'].includes(k)&&!(btn&&k===' ')){stop();turn(e.shiftKey?-1:1)}else if(['PageUp','ArrowLeft'].includes(k)){stop();turn(-1)}
    else if(k==='t')POPS.toc($('[data-pop=toc]'));else if(k==='a')POPS.type($('[data-pop=type]'));else if(k==='+'||k==='=')setType('fs',1);else if(k==='-')setType('fs',-1)}
  if(S.v==='pdf'){
    if([' ','PageDown','ArrowRight'].includes(k)&&!(btn&&k===' ')){stop();goPage(S.page+(e.shiftKey?-1:1))}else if(['PageUp','ArrowLeft'].includes(k)){stop();goPage(S.page-1)}
    else if(k==='Home')goPage(1);else if(k==='End')goPage(PDF.length);else if(k==='t')ACT.side();else if(k==='g'){stop();$('#pn').focus();$('#pn').select()}
    else if(k==='+'||k==='=')zoom('+');else if(k==='-')zoom('-');else if(k==='w')zoom('width');else if(k==='f')zoom('page')}
});
const ro=new ResizeObserver(()=>{if(S.v==='library'&&$('#grid')){layout();range='';paint()}else if(S.v==='pdf')drawPages()});
addEventListener('claude:export',e=>{if(S.v==='library')e.detail.setRows('#grid',rows.map(b=>({Title:b.t,Author:b.a,Folder:b.f,Format:b.k.toUpperCase(),Pages:String(b.pp),File:b.file})))});
$('#menu').innerHTML=ic('menu');
function start(d){if(d?.S){Object.assign(S,d.S);S.book=LIB.find(b=>b.id===d.book)||null}app.dataset.t=S.theme;
  if(S.book&&S.v==='epub')epub(S.book);else if(S.book&&S.v==='pdf')pdf(S.book);else{go('library');library()}ro.observe(view)}
const hot=window.claude?.hot;hot?.snapshot?.(()=>({S:{...S,book:null,index:null},book:S.book?.id}));
hot?.ready?hot.ready(start):start(hot?.data??{});
}
