const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)];
const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;

/* reveals — once */
const io=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){e.target.classList.add('in');io.unobserve(e.target)}}),{threshold:.12});
$$('.rv').forEach(el=>io.observe(el));

/* segmented controls: sliding thumb */
function segInit(seg,onPick){
  if(!seg)return;
  const thumb=document.createElement('span');thumb.className='thumb';seg.prepend(thumb);
  const btns=[...seg.querySelectorAll('button')];
  const move=b=>{thumb.style.left=b.offsetLeft+'px';thumb.style.width=b.offsetWidth+'px'};
  const pick=b=>{btns.forEach(x=>x.setAttribute('aria-selected',x===b?'true':'false'));move(b);onPick&&onPick(b)};
  btns.forEach(b=>b.addEventListener('click',()=>pick(b)));
  const cur=btns.find(b=>b.getAttribute('aria-selected')==='true')||btns[0];
  requestAnimationFrame(()=>move(cur));
  addEventListener('resize',()=>move(btns.find(b=>b.getAttribute('aria-selected')==='true')||btns[0]));
  return pick;
}
$$('.seg').forEach(seg=>{
  const kind=seg.dataset.seg;
  segInit(seg,b=>{
    if(kind==='fan')fanPick(+b.dataset.i);
    if(kind==='dl')dlPick(b.dataset.pane);
  });
});

/* hero fan */
const docs=$$('.doc'),cap=$('#fan-cap');
const ANG=[-14,-7,0,7,14];
function fanPick(active){
  docs.forEach((d,i)=>{
    const off=i-active;
    d.style.transform=`rotate(${off*7}deg) translateX(${off*46}px) translateY(${Math.abs(off)*14}px) scale(${i===active?1:.94})`;
    d.style.zIndex=i===active?10:10-Math.abs(off);
    d.style.opacity=Math.abs(off)>2?.0:1;
    d.style.pointerEvents=Math.abs(off)>2?'none':'auto';
  });
  if(cap&&docs[active]){cap.style.opacity=0;setTimeout(()=>{cap.textContent=docs[active].dataset.cap;cap.style.opacity=.75},reduced?0:160)}
}
docs.forEach((d,i)=>d.addEventListener('click',()=>{
  const seg=$('.seg[data-seg="fan"]');seg&&seg.querySelectorAll('button')[i].click();
}));
fanPick(2);

/* download panes */
function dlPick(pane){
  $$('.dl-pane-body').forEach(el=>el.style.display=el.dataset.pane===pane?'':'none');
}

/* counters + bars */
const cio=new IntersectionObserver(es=>es.forEach(e=>{
  if(!e.isIntersecting)return;cio.unobserve(e.target);
  const el=e.target,target=+el.dataset.count,t0=performance.now(),dur=reduced?0:1000;
  const tick=t=>{const p=dur?Math.min(1,(t-t0)/dur):1;el.textContent=Math.round(target*(1-Math.pow(1-p,3))).toLocaleString('en-US');if(p<1)requestAnimationFrame(tick)};
  requestAnimationFrame(tick);
}),{threshold:.4});
$$('[data-count]').forEach(el=>cio.observe(el));
const bio=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){e.target.style.width=e.target.dataset.w+'%';bio.unobserve(e.target)}}),{threshold:.4});
$$('.bar-fill').forEach(el=>bio.observe(el));

/* sticky workspace rows */
const rows=$$('.ws-row'),wsImg=$('#ws-img'),wsCap=$('#ws-cap-l'),wsIdx=$('#ws-cap-r');
function wsPick(row){
  rows.forEach(r=>r.classList.toggle('active',r===row));
  if(wsImg&&wsImg.getAttribute('src')!==row.dataset.img){
    wsImg.style.opacity=0;
    const pre=new Image();pre.onload=()=>{wsImg.src=row.dataset.img;wsImg.alt=row.dataset.alt||'';wsImg.style.opacity=1};
    pre.src=row.dataset.img;
  }
  if(wsCap)wsCap.textContent=row.dataset.cap||'';
  if(wsIdx)wsIdx.textContent=row.dataset.idx||'';
}
rows.forEach(r=>{r.addEventListener('click',()=>wsPick(r))});
const wio=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting)wsPick(e.target)}),{rootMargin:'-38% 0px -38% 0px'});
rows.forEach(r=>wio.observe(r));

/* faq accordion */
$$('.faq-item').forEach(item=>{
  const q=item.querySelector('.faq-q'),a=item.querySelector('.faq-a');
  q.addEventListener('click',()=>{
    const open=item.classList.toggle('open');
    a.style.maxHeight=open?a.scrollHeight+'px':'0';
    q.setAttribute('aria-expanded',open);
  });
});

/* dock: show after hero + scrollspy */
const dock=$('.dock'),hero=$('#top');
if(dock&&hero){
  new IntersectionObserver(es=>es.forEach(e=>dock.classList.toggle('show',!e.isIntersecting)),{threshold:.25}).observe(hero);
  const links=$$('.dock a');
  const sio=new IntersectionObserver(es=>es.forEach(e=>{
    if(e.isIntersecting)links.forEach(l=>l.classList.toggle('active',l.getAttribute('href')==='#'+e.target.id));
  }),{rootMargin:'-40% 0px -55% 0px'});
  links.forEach(l=>{const t=$(l.getAttribute('href'));t&&sio.observe(t)});
}

/* command palette */
const pal=$('#palette'),palIn=$('#palette-input'),palList=$('#palette-list');
function palOpen(o){pal.classList.toggle('open',o);if(o){palIn.value='';palFilter('');setTimeout(()=>palIn.focus(),30)}}
function palFilter(q){
  let first=true;
  $$('#palette-list li').forEach(li=>{
    const show=li.textContent.toLowerCase().includes(q.toLowerCase());
    li.style.display=show?'':'none';
    li.querySelector('a').classList.toggle('sel',show&&first);if(show)first=false;
  });
}
if(pal){
  addEventListener('keydown',e=>{
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k'){e.preventDefault();palOpen(!pal.classList.contains('open'))}
    if(e.key==='Escape'){palOpen(false);lbClose()}
    if(e.key==='Enter'&&pal.classList.contains('open')){const sel=$('#palette-list a.sel');if(sel){palOpen(false);location.hash=sel.getAttribute('href')}}
  });
  palIn.addEventListener('input',()=>palFilter(palIn.value));
  pal.addEventListener('click',e=>{if(e.target===pal)palOpen(false)});
  $$('#palette-list a').forEach(a=>a.addEventListener('click',()=>palOpen(false)));
  $$('[data-palette]').forEach(b=>b.addEventListener('click',()=>palOpen(true)));
}

/* lightbox */
const lb=$('#lightbox'),lbImg=$('#lightbox-img');
function lbClose(){lb&&lb.classList.remove('open')}
$$('.gal figure').forEach(f=>f.addEventListener('click',()=>{
  const img=f.querySelector('img');lbImg.src=img.src;lbImg.alt=img.alt;lb.classList.add('open');
}));
if(lb){lb.addEventListener('click',e=>{if(e.target===lb||e.target.classList.contains('lb-close'))lbClose()})}
