const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)];
const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
// theme toggle
$('#theme').addEventListener('click',()=>{const r=document.documentElement;
 const dark=r.dataset.theme?r.dataset.theme==='dark':matchMedia('(prefers-color-scheme: dark)').matches;
 r.dataset.theme=dark?'light':'dark';});
// header shadow on scroll
addEventListener('scroll',()=>{$('header').classList.toggle('scrolled',scrollY>12)},{passive:true});
// scroll reveals, staggered within each grid
const io=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){e.target.classList.add('in');io.unobserve(e.target)}}),{threshold:.12});
$$('section h2,section .lead,blockquote,details').forEach(el=>{el.classList.add('reveal');io.observe(el)});
$$('.grid,.gallery').forEach(g=>[...g.children].forEach((el,i)=>{el.classList.add('reveal');el.style.transitionDelay=(i%4*70)+'ms';io.observe(el)}));
// format ticker
const fmts=['Markdown','PDF','DOCX','HTML','EPUB','LaTeX','JSONL','llms.txt'];
const from=$('#fmt-from'),to=$('#fmt-to');
if(from&&to&&!reduced){let i=0;setInterval(()=>{i=(i+1)%fmts.length;
 from.textContent=fmts[i];to.textContent=fmts[(i+3)%fmts.length];
 [from,to].forEach(el=>el.animate([{opacity:.25,transform:'translateY(6px)'},{opacity:1,transform:'none'}],{duration:450,easing:'ease-out'}));
},2200);}
// hero screenshot gentle tilt
const shot=$('.hero .shot');
if(shot&&!reduced&&matchMedia('(pointer:fine)').matches){
 shot.addEventListener('pointermove',e=>{const r=shot.getBoundingClientRect();
  const x=(e.clientX-r.left)/r.width-.5,y=(e.clientY-r.top)/r.height-.5;
  shot.style.transform=`perspective(1100px) rotateY(${x*3.2}deg) rotateX(${-y*3.2}deg)`;});
 shot.addEventListener('pointerleave',()=>shot.style.transform='');
}
// lightbox
const lb=document.createElement('div');lb.className='lightbox';lb.setAttribute('role','dialog');
lb.setAttribute('aria-label','Screenshot preview');lb.innerHTML='<img alt="">';document.body.append(lb);
$$('.gallery figure img,.hero .shot img').forEach(img=>img.addEventListener('click',()=>{
 lb.querySelector('img').src=img.src;lb.querySelector('img').alt=img.alt;lb.classList.add('open');}));
lb.addEventListener('click',()=>lb.classList.remove('open'));
addEventListener('keydown',e=>{if(e.key==='Escape')lb.classList.remove('open')});
