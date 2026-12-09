const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)];
const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
const ar=document.documentElement.lang==='ar';
/* state-change motion only: view transitions where supported, plain otherwise */
const vt=fn=>{if(!reduced&&document.startViewTransition)return document.startViewTransition(fn);fn();return null};

/* theme: persisted choice, else prefers-color-scheme (set pre-paint in head) */
function setTheme(t){document.documentElement.dataset.theme=t;try{localStorage.setItem('wg-theme',t)}catch(e){}
  $$('.theme-btn').forEach(b=>{b.setAttribute('aria-pressed',t==='light'?'true':'false');
    b.setAttribute('aria-label',ar?(t==='dark'?'الثيم الفاتح':'الثيم الغامق'):(t==='dark'?'Light theme':'Dark theme'))})}
function toggleTheme(){vt(()=>setTheme(document.documentElement.dataset.theme==='dark'?'light':'dark'))}
setTheme(document.documentElement.dataset.theme||'dark');
document.addEventListener('click',e=>{if(e.target.closest('.theme-btn'))toggleTheme()});

/* scroll progress */
const prog=$('#progress');
function progUpdate(){const h=document.documentElement;
  const p=h.scrollTop/Math.max(1,h.scrollHeight-h.clientHeight);
  if(prog)prog.style.width=(p*100)+'%'}
addEventListener('scroll',progUpdate,{passive:true});
addEventListener('resize',progUpdate);progUpdate();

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
  const cur=()=>btns.find(b=>b.getAttribute('aria-selected')==='true')||btns[0];
  requestAnimationFrame(()=>move(cur()));
  addEventListener('resize',()=>move(cur()));
  if(document.fonts&&document.fonts.ready)document.fonts.ready.then(()=>move(cur()));
}
$$('.seg').forEach(seg=>segInit(seg,b=>{
  if(seg.dataset.seg==='fan')fanPick(+b.dataset.i,true);
  if(seg.dataset.seg==='dl')dlPick(b.dataset.pane);
}));

/* hero fan */
const docs=$$('.doc'),cap=$('#fan-cap');
function fanPick(active,animate){
  if(animate){vt(()=>fanPick(active));return}
  docs.forEach((d,i)=>{
    const off=i-active;
    d.style.transform=`rotate(${off*3}deg) translateX(${off*19}px) translateY(${Math.abs(off)*6}px) scale(${i===active?1:.95})`;
    d.style.filter=i===active?'none':'brightness(.9)';
    d.style.zIndex=i===active?10:10-Math.abs(off);
    d.style.opacity=Math.abs(off)>2?0:1;
    d.classList.toggle('front',i===active);
    d.dataset.side=off<0?'l':off>0?'r':'c';
    d.style.pointerEvents=Math.abs(off)>2?'none':'auto';
  });
  if(cap&&docs[active]){cap.style.opacity=0;
    setTimeout(()=>{cap.textContent=docs[active].dataset.cap;cap.style.opacity=.82},reduced?0:150)}
}
docs.forEach((d,i)=>d.addEventListener('click',()=>{
  const seg=$('.seg[data-seg="fan"]');seg&&seg.querySelectorAll('button')[i].click();
}));
fanPick(2);

/* download panes */
function dlPick(pane){$$('.dl-pane-body').forEach(el=>el.style.display=el.dataset.pane===pane?'':'none')}

/* counters + bars */
const cio=new IntersectionObserver(es=>es.forEach(e=>{
  if(!e.isIntersecting)return;cio.unobserve(e.target);
  const el=e.target,target=+el.dataset.count,t0=performance.now(),dur=reduced?0:1000;
  const tick=t=>{const p=dur?Math.min(1,(t-t0)/dur):1;
    el.textContent=Math.round(target*(1-Math.pow(1-p,3))).toLocaleString('en-US');
    if(p<1)requestAnimationFrame(tick)};
  requestAnimationFrame(tick);
}),{threshold:.4});
$$('[data-count]').forEach(el=>cio.observe(el));
const bio=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){e.target.style.width=e.target.dataset.w+'%';bio.unobserve(e.target)}}),{threshold:.4});
$$('.bar-fill').forEach(el=>bio.observe(el));

/* sticky workspace rows */
const rows=$$('.ws-row'),wsImg=$('#ws-img'),wsCap=$('#ws-cap-l'),wsIdx=$('#ws-cap-r');
let wsToken=0;
function wsPick(row){
  rows.forEach(r=>r.classList.toggle('active',r===row));
  const apply=()=>{if(wsCap)wsCap.textContent=row.dataset.cap||'';
    if(wsIdx)wsIdx.textContent=row.dataset.idx||''};
  if(!wsImg||wsImg.getAttribute('src')===row.dataset.img){apply();return}
  const token=++wsToken,pre=new Image();
  pre.onload=()=>{if(token!==wsToken)return;wsImg.src=row.dataset.img;
    wsImg.alt=row.dataset.alt||'';apply();wsImg.style.opacity=1};
  pre.onerror=()=>{if(token===wsToken){apply();wsImg.style.opacity=1}};
  wsImg.style.opacity=0;pre.src=row.dataset.img;
}
rows.forEach(r=>r.addEventListener('click',()=>wsPick(r)));
const wio=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting)wsPick(e.target)}),{rootMargin:'-22% 0px -68% 0px'});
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

/* header scrollspy: active section highlighted in the fixed header nav.
   (v8: the floating dock was removed entirely — four rounds of
   hide-on-overlap logic still occluded content; a fixed header +
   progress bar can never cover the page. Structural fix, not another
   timing tweak.) */
const navLinks=$$('nav.main a');
if(navLinks.length){
  const sio=new IntersectionObserver(es=>es.forEach(e=>{
    if(e.isIntersecting)navLinks.forEach(l=>l.classList.toggle('active',l.getAttribute('href')==='#'+e.target.id));
  }),{rootMargin:'-40% 0px -55% 0px'});
  navLinks.forEach(l=>{const t=$(l.getAttribute('href'));t&&sio.observe(t)});
}

/* lightbox with caption + prev/next + keyboard */
const lb=$('#lightbox'),lbImg=$('#lightbox-img'),lbCap=$('#lb-cap');
const figs=$$('.gal figure');let lbI=0;
function lbShow(i){
  lbI=(i+figs.length)%figs.length;
  const img=figs[lbI].querySelector('img'),capEl=figs[lbI].querySelector('figcaption');
  lbImg.src=img.src;lbImg.alt=img.alt;
  if(lbCap){const label=capEl?[...capEl.querySelectorAll('span')].map(x=>x.textContent.trim()).filter(Boolean).join(', '):'';
    lbCap.textContent=label?label+' — ':'';
    const ctr=document.createElement('span');ctr.dir='ltr';ctr.textContent=(lbI+1)+' / '+figs.length;lbCap.appendChild(ctr)}
  lb.classList.add('open');
}
function lbClose(){if(lb&&lb.classList.contains('open')){lb.classList.remove('open');if(lastFocus&&lastFocus.focus)lastFocus.focus()}}
let lastFocus=null;
figs.forEach((f,i)=>f.addEventListener('click',()=>{
  lastFocus=document.activeElement;
  const img=f.querySelector('img');
  if(img&&lbImg&&!reduced&&document.startViewTransition){
    img.style.viewTransitionName='shot';lbImg.style.viewTransitionName='shot';
    const t=vt(()=>lbShow(i));
    const clear=()=>{img.style.viewTransitionName='';lbImg.style.viewTransitionName=''};
    if(t&&t.finished)t.finished.then(clear,clear);else clear();
  }else lbShow(i);
  const c=$('.lb-close');c&&c.focus();
}));
if(lb){
  lb.addEventListener('click',e=>{if(e.target===lb)lbClose()});
  $('.lb-close').addEventListener('click',lbClose);
  $('.lb-prev').addEventListener('click',e=>{e.stopPropagation();lbShow(lbI-1)});
  $('.lb-next').addEventListener('click',e=>{e.stopPropagation();lbShow(lbI+1)});
}

/* command palette: one selection index; mouse and keyboard share it.
   Hover has NO CSS background — only .sel highlights, so a double
   highlight is impossible. */
const pal=$('#palette'),palIn=$('#palette-input');
let palIdx=0;
const palLis=()=>$$('#palette-list li[data-item]');
const palVisible=()=>palLis().filter(li=>li.style.display!=='none');
const palEls=()=>palVisible().map(li=>li.querySelector('a,button'));
function palRender(){
  const els=palEls();
  palIdx=Math.max(0,Math.min(palIdx,els.length-1));
  $$('#palette-list .sel').forEach(x=>x.classList.remove('sel'));
  if(els[palIdx]){els[palIdx].classList.add('sel');els[palIdx].scrollIntoView({block:'nearest'})}
}
function palFilter(q){
  const needle=q.trim().toLowerCase();let any=false;
  palLis().forEach(li=>{
    const show=!needle||li.textContent.toLowerCase().includes(needle);
    li.style.display=show?'':'none';if(show)any=true;
  });
  const empty=$('#palette-empty');if(empty)empty.style.display=any?'none':'block';
  palIdx=0;palRender();
}
function palOpen(o){if(!pal)return;
  if(o&&!pal.classList.contains('open'))lastFocus=document.activeElement;
  pal.classList.toggle('open',o);
  if(o){palIn.value='';palFilter('');setTimeout(()=>palIn.focus(),30)}
  else if(lastFocus&&lastFocus.focus)lastFocus.focus()}
function palActivate(el){
  if(!el)return;palOpen(false);
  if(el.dataset.action==='theme'){toggleTheme();return}
  const href=el.getAttribute('href');
  if(href&&href.startsWith('#')){const t=$(href);if(t){t.scrollIntoView({behavior:reduced?'auto':'smooth'})}}
  else if(href)location.href=href;
}
if(pal){
  addEventListener('keydown',e=>{
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k'){e.preventDefault();palOpen(!pal.classList.contains('open'));return}
    if(e.key==='Escape'){palOpen(false);lbClose();return}
    if(lb&&lb.classList.contains('open')){
      if(e.key==='ArrowRight')lbShow(lbI+(ar?-1:1));
      if(e.key==='ArrowLeft')lbShow(lbI+(ar?1:-1));
      return;
    }
    if(!pal.classList.contains('open'))return;
    const els=palEls();if(!els.length)return;
    if(e.key==='ArrowDown'){e.preventDefault();palIdx=(palIdx+1)%els.length;palRender()}
    else if(e.key==='ArrowUp'){e.preventDefault();palIdx=(palIdx-1+els.length)%els.length;palRender()}
    else if(e.key==='Enter'){e.preventDefault();palActivate(els[palIdx])}
  });
  palIn.addEventListener('input',()=>palFilter(palIn.value));
  pal.addEventListener('click',e=>{if(e.target===pal)palOpen(false)});
  palLis().forEach(li=>{
    const el=li.querySelector('a,button');
    el.addEventListener('mouseenter',()=>{palIdx=palEls().indexOf(el);palRender()});
    el.addEventListener('click',e=>{e.preventDefault();palActivate(el)});
  });
  $$('[data-palette]').forEach(b=>b.addEventListener('click',()=>palOpen(true)));
}

/* mobile nav */
document.addEventListener('click',e=>{
  const btn=e.target.closest('.nav-btn'),nav=$('nav.main');
  if(btn&&nav){const open=nav.classList.toggle('open');btn.setAttribute('aria-expanded',open)}
  else if(nav&&e.target.closest('nav.main a'))nav.classList.remove('open');
});

/* browser demo: tiny safe Markdown subset. Escape first, then format;
   links only to http(s). This demonstrates the idea in-browser — the
   app itself converts with the Weavon engine locally. */
function renderMd(src){
  const esc=t=>t.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
  const inline=t=>esc(t)
    .replace(/`([^`]+)`/g,'<code>$1</code>')
    .replace(/\*\*([^*]+)\*\*/g,'<strong>$1</strong>')
    .replace(/\*([^*]+)\*/g,'<em>$1</em>')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g,'<a href="$2" rel="noopener noreferrer">$1</a>');
  const out=[];let list=false;
  const closeList=()=>{if(list){out.push('</ul>');list=false}};
  for(const raw of String(src).split(/\r?\n/)){
    const line=raw.trim();
    if(!line){closeList();continue}
    const h=line.match(/^(#{1,3})\s+(.*)$/);
    if(h){closeList();out.push(`<h${h[1].length}>${inline(h[2])}</h${h[1].length}>`);continue}
    if(line.startsWith('- ')||line.startsWith('* ')){
      if(!list){out.push('<ul>');list=true}
      out.push(`<li>${inline(line.slice(2))}</li>`);continue}
    closeList();
    if(line.startsWith('> ')){out.push(`<blockquote>${inline(line.slice(2))}</blockquote>`);continue}
    out.push(`<p>${inline(line)}</p>`);
  }
  closeList();
  return out.join('\n');
}
const demoIn=$('#demo-in'),demoOut=$('#demo-out');
if(demoIn&&demoOut){
  const render=()=>{demoOut.innerHTML=renderMd(demoIn.value)};
  demoIn.addEventListener('input',render);render();
}
