// Generated covers. Everything is a rectangle with per-corner radii, so it ports to GPUI divs directly.
const esc=s=>String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const mix=(a,b,t)=>'#'+[1,3,5].map(i=>Math.round(parseInt(a.substr(i,2),16)*(1-t)+parseInt(b.substr(i,2),16)*t).toString(16).padStart(2,'0')).join('');
// Large colour fields: full strength by day, sunk halfway into the night ground after dark.
const field=(b,theme)=>{const p=PAL[b.l];return theme==='night'?{bg:mix(p[0],'#141416',.62),ink:p[3],a:mix(p[1],'#141416',.35),b:mix(p[2],'#141416',.45),c:mix(p[3],'#141416',.45)}:{bg:p[0],ink:p[4],a:p[1],b:p[2],c:p[3]}};

// box = x,y,w,h in percent of the motif; r = css radius
const bx=(x,y,w,h,c,r='0')=>`<i style="left:${x}%;top:${y}%;width:${w}%;height:${h}%;background:${c};border-radius:${r}"></i>`;
const Q=['100% 0 0 0','0 100% 0 0','0 0 100% 0','0 0 0 100%'];
function tiles(seed,cols,rows,c){ // quarter circles, dots, leaves and blocks on a square grid
  const r=rng(seed),w=100/cols,h=100/rows;let s='';
  for(let y=0;y<rows;y++)for(let x=0;x<cols;x++){const k=r(),col=c[Math.floor(r()*c.length)],e=.15;
    if(k<.5)s+=bx(x*w,y*h,w+e,h+e,col,Q[Math.floor(r()*4)]);
    else if(k<.64)s+=bx(x*w,y*h,w,h,col,'50%');
    else if(k<.78)s+=bx(x*w,y*h,w+e,h+e,col,r()<.5?'100% 0 100% 0':'0 100% 0 100%');
    else if(k<.88)s+=bx(x*w,y*h,w+e,h+e,col);
  } return s}
function motif(b,c){ // 4:3 box
  const s=hash(b.t),v=[0,0,2,3,4,5,6,1][s%8],r=rng(s+9),C=[c.a,c.b,c.c];
  if(v<2)return tiles(s,4,3,C);
  if(v===2)return bx(0,33.4,50,66.6,C[0],Q[Math.floor(r()*4)])+bx(50,33.4,50,66.6,C[1],Q[Math.floor(r()*4)])+bx(r()<.5?12.5:62.5,50,25,33.3,C[2],'50%');
  if(v===3){const f=r()<.5;return[75,57,39,21].map((n,i)=>bx(f?0:100-n,100-n*1.3333,n,n*1.3333,[C[0],C[1],C[2],c.bg][i],f?'0 100% 0 0':'100% 0 0 0')).join('')}
  if(v===4){const n=7,f=r()<.5;return Array.from({length:n},(_,i)=>{const k=f?i:n-1-i,h=18+k*13;return bx(i*100/n,100-h,100/n+.2,h,C[[0,0,1,0,2,0,1][(i+s)%7]])}).join('')}
  if(v===5)return bx(14,40,72,96,C[0],'50%')+bx(26,56,48,64,C[1],'50%')+bx(38,72,24,32,C[2],'50%');
  return bx(0,66.7,100,33.3,C[0])+bx(8+r()*40,10,42.5,56.7,C[1],'100% 100% 0 0 / 100% 100% 0 0')+bx(0,78,100,2.4,c.bg)+bx(0,89,100,2.4,c.bg);
}
// Title size: by length, then capped so the longest word fits the 84% measure.
function titleSize(t,w,serif){const n=t.length,L=Math.max(...t.split(/[\s-]+/).map(x=>x.length));
  const k=n<=12?.165:n<=24?.132:n<=42?.108:n<=80?.088:.072;return Math.max(.06*w,Math.min(k*w,.84*w/(L*(serif?.6:.585))))}
function cover(b,w,{now=false}={}){
  const p=PAL[b.l],c={bg:p[0],ink:p[4],a:p[1],b:p[2],c:p[3]},s=b.k==='epub',h=w*1.5,fs=titleSize(b.t,w,s),lines=Math.floor(.64*w/(fs*1.06));
  if(b.broken)return `<span class="cv cvx" style="width:${w}px;height:${h}px;padding:${.08*w}px"><b style="font-size:${fs}px;-webkit-line-clamp:${lines}">${esc(b.t)}</b><em>Can’t open</em></span>`;
  const on=now||loaded.has(b.id)?' on':'';
  return `<span class="cv${s?' se':''}${on}" data-cv="${b.id}" style="width:${w}px;height:${h}px;background:${c.bg};color:${c.ink}"><b style="font-size:${fs.toFixed(1)}px;left:${.08*w}px;right:${.08*w}px;top:${.075*w}px;-webkit-line-clamp:${lines}">${esc(b.t)}</b><span class="mo">${motif(b,c)}</span><i class="hinge" style="left:${.035*w}px"></i>${b.page?`<span class="pg"><b style="font-size:${Math.max(.05*w,fs*.62).toFixed(1)}px">${esc(b.t)}</b><u></u></span>`:''}</span>`;
}
const loaded=new Set();
