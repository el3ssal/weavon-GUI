
const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)];
const lang=document.documentElement.lang.startsWith('ar')?'ar':'en';
function shots(){const t=document.documentElement.dataset.theme;$$('img[data-shot]').forEach(i=>{const s=`assets/shots/${i.dataset.shot}-${lang}-${t}.svg?v=17`;if(!i.src.endsWith(s))i.src=s})}
shots();
$('.theme-btn').addEventListener('click',()=>{const n=document.documentElement.dataset.theme==='dark'?'light':'dark';
 const apply=()=>{document.documentElement.dataset.theme=n;try{localStorage.setItem('wg-theme',n)}catch(e){}shots()};
 document.startViewTransition?document.startViewTransition(apply):apply()});
$('.nav-btn').addEventListener('click',e=>{const n=$('nav.main');n.classList.toggle('open');e.currentTarget.setAttribute('aria-expanded',n.classList.contains('open'))});
addEventListener('scroll',()=>{const h=document.documentElement;$('#progress').style.width=(h.scrollTop/(h.scrollHeight-h.clientHeight)*100)+'%'},{passive:true});
const io=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){e.target.classList.add('in');
 e.target.querySelectorAll?.('[data-count]').forEach(el=>{const end=+el.dataset.count,t0=performance.now();
  const tick=t=>{const p=Math.min(1,(t-t0)/1300);el.textContent=Math.round(end*(1-Math.pow(1-p,3))).toLocaleString(lang);if(p<1)requestAnimationFrame(tick)};requestAnimationFrame(tick)});
 e.target.querySelectorAll?.('.bar-fill').forEach(b=>b.style.width=b.dataset.w+'%');io.unobserve(e.target)}}),{threshold:.18});
$$('.rv,.stats,.bars').forEach(el=>io.observe(el));
const spy=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){$$('.side a').forEach(a=>a.classList.toggle('on',a.hash==='#'+e.target.id))}}),{rootMargin:'-35% 0px -55% 0px'});
$$('.ws-sec').forEach(s=>spy.observe(s));
$$('.seg').forEach(seg=>seg.addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;
 seg.querySelectorAll('button').forEach(x=>x.setAttribute('aria-selected',x===b));
 const p=document.getElementById(seg.dataset.target);if(p)p.textContent=b.dataset.text}));
const pal=$('.palette'),pin=pal.querySelector('input'),plinks=$$('.pal-box a');
function openPal(o){pal.classList.toggle('open',o);if(o){pin.value='';filter('');pin.focus()}}
function filter(q){let first=true;plinks.forEach(a=>{const show=a.textContent.toLowerCase().includes(q.toLowerCase());a.style.display=show?'flex':'none';a.classList.toggle('sel',show&&first);if(show)first=false})}
pin.addEventListener('input',()=>filter(pin.value));
pin.addEventListener('keydown',e=>{if(e.key==='Enter'){const s=$('.pal-box a.sel');if(s)location.href=s.href}});
pal.addEventListener('click',e=>{if(e.target===pal)openPal(false)});
$$('[data-palette]').forEach(b=>b.addEventListener('click',()=>openPal(true)));
addEventListener('keydown',e=>{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k'){e.preventDefault();openPal(!pal.classList.contains('open'))}
 if(e.key==='Escape')openPal(false)});
const ta=$('#demo-in'),out=$('#demo-out');
if(ta){const esc=s=>s.replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
 const render=()=>{out.innerHTML=ta.value.split(/\n{2,}/).map(b=>{b=b.trim();if(!b)return'';
  const inl=s=>esc(s).replace(/\*\*(.+?)\*\*/g,'<strong>$1</strong>').replace(/\*(.+?)\*/g,'<em>$1</em>').replace(/`(.+?)`/g,'<code>$1</code>').replace(/\[(.+?)\]\((.+?)\)/g,(m,t,u)=>{const h=u.trim();return/^(?:https?:|mailto:|#)/i.test(h)?'<a href="'+h+'">'+t+'</a>':t});
  if(b.startsWith('# '))return'<h1>'+inl(b.slice(2))+'</h1>';
  if(b.startsWith('## '))return'<h3>'+inl(b.slice(3))+'</h3>';
  if(b.split('\n').every(l=>l.startsWith('- ')))return'<ul>'+b.split('\n').map(l=>'<li>'+inl(l.slice(2))+'</li>').join('')+'</ul>';
  return'<p>'+inl(b).replace(/\n/g,'<br>')+'</p>'}).join('')};
 ta.addEventListener('input',render);render()}

$$('.step code').forEach(c=>{const b=document.createElement('button');b.className='copy-btn';b.type='button';
 b.textContent=lang==='ar'?'نسخ':'Copy';b.setAttribute('aria-label',(lang==='ar'?'نسخ: ':'Copy: ')+c.textContent);
 b.addEventListener('click',async()=>{try{await navigator.clipboard.writeText(c.textContent);
  b.textContent=lang==='ar'?'اتنسخ ✓':'Copied ✓';setTimeout(()=>b.textContent=lang==='ar'?'نسخ':'Copy',1600)}catch(e){}});
 c.after(b)});

// v15: preload workspace shots before they are reached; reveal instantly on anchor jumps
const preloadShot=img=>{if(img&&!img.complete){const i=new Image();i.src=img.currentSrc||img.src}};
const nearIO=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){preloadShot(e.target.querySelector('img[data-shot]'));nearIO.unobserve(e.target)}}),{rootMargin:'1400px 0px'});
$$('.ws-sec').forEach(s=>nearIO.observe(s));
const jumpReveal=hash=>{const sec=document.querySelector(hash);if(!sec)return;preloadShot(sec.querySelector('img[data-shot]'));sec.querySelectorAll('.rv').forEach(el=>el.classList.add('no-anim','in'))};
$$('.side a').forEach(a=>{const go=()=>jumpReveal(a.hash);a.addEventListener('pointerenter',go);a.addEventListener('focus',go);a.addEventListener('click',go)});
if(location.hash)jumpReveal(location.hash);
