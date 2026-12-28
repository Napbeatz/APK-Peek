/* APK Peek — interface */
'use strict';
const APP_VERSION='1.2.0';
const EMAIL='napbeatz@outlook.com',REPO='https://github.com/Napbeatz/APK-Peek';
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)],byId=(id)=>document.getElementById(id);
const esc=(s)=>String(s??'').replace(/[&<>"']/g,(c)=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const ic=(n)=>`<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${GLYPHS[n]||''}</svg>`;
const fillIcons=(r=document)=>$$('[data-ic]',r).forEach((el)=>{el.outerHTML=ic(el.dataset.ic)});
const TAURI=window.__TAURI__,DESKTOP=!!(TAURI&&TAURI.core&&TAURI.core.invoke);
const invoke=(cmd,args)=>TAURI.core.invoke(cmd,args).catch((e)=>{logErr(cmd,e);throw e});
const store={get(k,d){try{const v=localStorage.getItem('ap.'+k);return v==null?d:JSON.parse(v)}catch(e){return d}},set(k,v){try{localStorage.setItem('ap.'+k,JSON.stringify(v))}catch(e){}}};
/* The error log never holds names of files or folders: only the command and the error code. */
const LOG_SKIP=/^(exists|missing|notfound)$/;
const logRead=()=>{const a=store.get('log',[]);return Array.isArray(a)?a:[]};
function logAdd(text){const a=logRead(),line=`${new Date().toISOString().slice(0,19).replace('T',' ')}  v${APP_VERSION}  ${String(text).slice(0,200)}`;if(a.length&&a[a.length-1].slice(19)===line.slice(19))return;a.push(line);store.set('log',a.slice(-60))}
function logErr(where,e){const s=String(e&&e.message||e);if(!LOG_SKIP.test(s))logAdd(`${where}: ${/^[a-zA-Z]+(:\d+)?$/.test(s)?s:`failed ${(s.match(/os error \d+|0x[0-9a-f]{4,8}|status \d+|timed? ?out|dns/gi)||[]).join(', ')}`}`)}
const logJs=(e,file,line)=>logAdd(`${e&&e.name||'Error'}: ${e&&e.name?String(e.message).replace(/["'`«].*?["'`»]/g,'…').replace(/[^\x20-\x7e]+/g,'…'):''} @${String(file||(e&&e.stack||'').match(/js\/\w+\.js:\d+/)||'').split('/').pop()}${line?':'+line:''}`);
addEventListener('error',(e)=>{if(e.message&&!/ResizeObserver/.test(e.message))logJs(e.error,e.filename,e.lineno)});
addEventListener('unhandledrejection',(e)=>{if(e.reason instanceof Error)logJs(e.reason)});
/* Each part of a path stands alone: neighbouring Arabic names would otherwise show in reverse order. */
const pathHtml=(p)=>String(p).split(/([\\/]+)/).map((x,i)=>i%2?esc(x):`<bdi>${esc(x)}</bdi>`).join('');
/* أ إ آ ا are one letter when searching; so are ة/ه, ى/ي/ئ and و/ؤ. ٢٠٢٦ finds 2026. */
const fold=(s)=>s.toLowerCase().replace(/[\u064B-\u0652\u0640ء]/g,'').replace(/[أإآ]/g,'ا').replace(/ة/g,'ه').replace(/[ىئ]/g,'ي').replace(/ؤ/g,'و').replace(/[٠-٩]/g,(c)=>c.charCodeAt(0)-1632).replace(/[۰-۹]/g,(c)=>c.charCodeAt(0)-1776);
const isPkg=(p)=>/\.(apk|xapk|apks|apkm)$/i.test(p);
const baseName=(p)=>String(p).replace(/[\\/]+$/,'').split(/[\\/]/).pop()||p;

/* ================= language ================= */
const langPref=()=>store.get('lang','auto');
const LANG=(()=>{const l=langPref();return l==='auto'?(/^ar\b/i.test(navigator.language||'')?'ar':'en'):l})();
const AR=LANG==='ar';
const t=(k,v)=>{let s=(TEXT[LANG]&&TEXT[LANG][k])??TEXT.en[k]??k;if(v&&typeof s==='string')s=s.replace(/\{(\w+)\}/g,(m,x)=>v[x]??m);return s};
function applyTexts(r=document){
  $$('[data-t]',r).forEach((el)=>{el.textContent=t(el.dataset.t)});
  $$('[data-tp]',r).forEach((el)=>{el.placeholder=t(el.dataset.tp)});
  $$('[data-tt]',r).forEach((el)=>{el.title=t(el.dataset.tt);el.setAttribute('aria-label',t(el.dataset.tt))});
}
/* Counted nouns: Arabic has singular, dual, few (3–10) and many forms. */
const COUNT={files:{ar:['ملف واحد','ملفان','ملفات','ملفًا'],en:['file','files']},apps:{ar:['تطبيق واحد','تطبيقان','تطبيقات','تطبيقًا'],en:['app','apps']},
  folders:{ar:['مجلد واحد','مجلدان','مجلدات','مجلدًا'],en:['folder','folders']},
  icons:{ar:['أيقونة واحدة','أيقونتان','أيقونات','أيقونة'],en:['icon','icons']}};
function count(n,what){const f=COUNT[what][LANG]||COUNT[what].en;
  if(LANG==='ar'){const m=n%100;return n===1?f[0]:n===2?f[1]:(m>=3&&m<=10)?`${n} ${f[2]}`:`${n} ${f[3]}`}
  return `${n} ${n===1?f[0]:f[1]}`}

const E_KEYS={inuse:'eInuse',denied:'eDenied',notfound:'eNotfound',full:'eFull',exists:'eExists',noicon:'eNoicon',unreadable:'eUnread'};
/* Every error shown to the user passes here. */
const errText=(e)=>{const s=String(e&&e.message||e),c=s.match(/^failed:(\d+)$/);return c?t('eOther',{c:c[1]}):t(E_KEYS[s]||'eUnknown')};

/* ================= look ================= */
const look={theme:store.get('look','auto'),motion:store.get('motion','auto')};
const mqDark=matchMedia('(prefers-color-scheme: dark)'),mqCalm=matchMedia('(prefers-reduced-motion: reduce)');
const isDark=()=>look.theme==='auto'?mqDark.matches:look.theme==='dark';
let lookReady=false;
function applyLook(){const r=document.documentElement;r.dataset.theme=isDark()?'dark':'light';
  r.classList.toggle('calm',look.motion==='auto'?mqCalm.matches:look.motion==='calm');
  if(DESKTOP&&lookReady)invoke('window_theme',{dark:isDark()}).catch(()=>{})}
[mqDark,mqCalm].forEach((m)=>m.addEventListener('change',applyLook));
applyLook();

/* ================= helpers ================= */
const ui={
  toast(msg,type='info',ms=4500,action){const el=document.createElement('div');el.className='toast '+type;
    el.innerHTML=ic(type==='success'?'check':type==='error'?'circle-alert':'info')+`<span class="t">${esc(msg)}</span>`;
    if(action){const b=document.createElement('button');b.textContent=action.text;b.onclick=()=>{action.fn();el.remove()};el.appendChild(b)}
    byId('toasts').appendChild(el);setTimeout(()=>el.remove(),ms)},
  _busy:null,
  /* With `stop`, the running loop looks at `ui.stopped`. */
  stopped:false,
  busy(text,frac,stop){if(!this._busy){this.stopped=false;this._busy=document.createElement('div');this._busy.className='busy';this._busy.innerHTML='<div><b></b><span class="pbar"><i></i></span></div>';
      if(stop){const b=document.createElement('button');b.className='btn sm';b.textContent=t('stop');b.onclick=()=>{this.stopped=true;b.disabled=true;b.textContent=t('stopping')};this._busy.firstChild.appendChild(b)}document.body.appendChild(this._busy)}
    $('b',this._busy).textContent=text;$('.pbar',this._busy).hidden=frac==null;if(frac!=null)$('i',this._busy).style.width=Math.round(frac*100)+'%'},
  idle(){if(this._busy){this._busy.remove();this._busy=null}},
  close:null,
  modal({title,body,html,buttons,wide,onOpen}){if(this.close)this.close(false);return new Promise((res)=>{const m=byId('modal'),back=document.activeElement;$('.modal-card',m).classList.toggle('wide',!!wide);byId('mTitle').textContent=title;const b=byId('mBody');if(html)b.innerHTML=html;else b.textContent=body||'';
    $('.modal-card',m).scrollTop=0;byId('mX').onclick=()=>done(false);
    const bb=byId('mBtns');bb.innerHTML='';const done=(v)=>{if(this.close!==done)return;this.close=null;if(back&&back.isConnected)back.focus({preventScroll:true});m.hidden=true;document.removeEventListener('keydown',key,true);res(v)};
    this.close=done;const key=(e)=>{if(e.key==='Escape'){e.stopPropagation();done(false)}
      else if(e.key==='Enter'&&!e.isComposing&&e.target.matches('.inp')){const p=$('.primary',bb);if(p&&!p.disabled){e.preventDefault();p.click()}}
      else if(e.key==='Tab'){const f=$$('button,input,select,summary,a[tabindex]',$('.modal-card',m)).filter((x)=>!x.disabled&&x.offsetParent);if(!f.length)return;const a=f[0],z=f[f.length-1],on=document.activeElement;if(e.shiftKey&&(on===a||!m.contains(on))){e.preventDefault();z.focus()}else if(!e.shiftKey&&(on===z||!m.contains(on))){e.preventDefault();a.focus()}}};document.addEventListener('keydown',key,true);
    (buttons||[{text:t('ok'),cls:'primary',value:true}]).forEach((x)=>{const btn=document.createElement('button');btn.className='btn '+(x.cls||'');btn.innerHTML=(x.icon?ic(x.icon):'')+esc(x.text);btn.onclick=()=>x.fn?x.fn(done):done(x.value);if(x.id)btn.id=x.id;bb.appendChild(btn)});
    bb.hidden=!bb.children.length;
    m.onmousedown=(e)=>{if(e.target===m)done(false)};m.hidden=false;fillIcons(b);if(onOpen)onOpen(done);if(!m.contains(document.activeElement))($('.primary',bb)||byId('mX')).focus({preventScroll:true})})},
  alert(title,body){return this.modal({title,body})},
};
const typing=(el)=>!!el&&((el.tagName==='INPUT'&&!['checkbox','radio','button'].includes(el.type))||el.tagName==='TEXTAREA'||el.tagName==='SELECT'||el.isContentEditable);
function fmtSize(b){if(!b)return '—';const u=[t('kb'),t('mb'),t('gb')];let v=b/1024,i=0;while(v>=1024&&i<2){v/=1024;i++}return `${v<10?v.toFixed(1):Math.round(v)} ${u[i]}`}
function fmtDate(ms){if(!ms)return '—';try{return new Date(ms).toLocaleDateString(AR?'ar-SA-u-nu-latn-ca-gregory':'en-GB',{year:'numeric',month:'short',day:'numeric'})}catch(e){return new Date(ms).toISOString().slice(0,10)}}
const androidName=(api)=>ANDROID[api]||(api>37?String(api-20):'?');
const androidLabel=(api)=>api?`${t('androidV',{v:androidName(api)})} · API ${api}`:'—';
async function copyText(s){try{await navigator.clipboard.writeText(s);ui.toast(t('copied'),'success',1800)}catch(e){}}
// Latin text (versions, packages) inside Arabic sentences keeps its own direction.
const ltr=(s)=>`<bdi dir="ltr">${esc(s)}</bdi>`;

/* ================= state ================= */
const FALLBACK='img/apk-file.png';
const st={items:[],byId:new Map(),src:null,deep:store.get('deep',false),filter:'all',sort:store.get('sort','name'),view:store.get('view','grid'),
  q:'',sel:new Set(),anchor:null,open:null,token:Date.now(),scanning:false};
let nextId=1;
const nameOf=(it)=>(AR&&it.labelAr)||it.labelEn||it.label||it.file;
const otherName=(it)=>{const n=nameOf(it);const o=AR?(it.labelEn||it.label):(it.labelAr||'');return o&&o!==n?o:''};
const verText=(it)=>it.versionName||(it.versionCode?String(it.versionCode):'');
const kindText=(k)=>(k||'apk').toUpperCase();

/* Copies of the same app: duplicates (same version, same CPU), older versions, other signers.
   Builds of one version for different CPUs are not duplicates. */
const cpuKey=(i)=>(i.abis||[]).slice().sort().join();
const covers=(a,b)=>!(a.abis||[]).length||((b.abis||[]).length>0&&b.abis.every((x)=>a.abis.includes(x)));
const signerOf=(i)=>i.signer&&i.signer.sha256||'';
function analyze(){const groups=new Map();
  for(const it of st.items){it.dup=it.older=it.signerDiff=it.otherCpu=false;it.better=null;if(it.state!=='ok'||!it.package)continue;
    const g=groups.get(it.package)||[];g.push(it);groups.set(it.package,g)}
  for(const g of groups.values()){if(g.length<2)continue;
    const newest=g.reduce((a,b)=>(b.versionCode>a.versionCode||(b.versionCode===a.versionCode&&b.modified>a.modified))?b:a);
    const ref=signerOf(newest);
    for(const it of g){
      it.older=g.some((x)=>x.versionCode>it.versionCode&&covers(x,it));
      it.dup=g.some((x)=>x!==it&&x.versionCode===it.versionCode&&cpuKey(x)===cpuKey(it));
      it.otherCpu=!it.older&&!it.dup&&g.some((x)=>x.versionCode===it.versionCode&&cpuKey(x)!==cpuKey(it));
      if(ref&&signerOf(it)&&signerOf(it)!==ref)it.signerDiff=newest.signerDiff=true;
      // The copy that makes this file unnecessary: only from the same signer, in the same format.
      const same=g.filter((x)=>x!==it&&x.kind===it.kind&&signerOf(it)&&signerOf(x)===signerOf(it)&&covers(x,it));
      it.better=same.filter((x)=>x.versionCode>it.versionCode).sort((a,b)=>b.versionCode-a.versionCode)[0]
        ||same.find((x)=>x.versionCode===it.versionCode&&cpuKey(x)===cpuKey(it)&&(x.modified>it.modified||(x.modified===it.modified&&x.id<it.id)))||null}
    // Name the copy that really stays, not one that goes too.
    for(const it of g)while(it.better&&it.better.better)it.better=it.better.better}
  st.groups=groups}

const FILTERS=[['all','fAll',()=>true],['dups','fDups',(i)=>i.dup],['older','fOlder',(i)=>i.older],['signer','fSigner',(i)=>i.signerDiff],['broken','fBroken',(i)=>i.state==='bad']];
function visible(){const f=(FILTERS.find((x)=>x[0]===st.filter)||FILTERS[0])[2];const q=fold(st.q).split(/\s+/).filter(Boolean);
  // The words may come in any order.
  const hay=(it)=>it.hay??(it.hay=fold([it.label,it.labelAr,it.labelEn,it.package,it.file,it.versionName].filter(Boolean).join(' ')));
  let list=st.items.filter((it)=>f(it)&&q.every((w)=>hay(it).includes(w)));
  const cmpName=(a,b)=>nameOf(a).localeCompare(nameOf(b),LANG,{sensitivity:'base'})||(b.versionCode-a.versionCode);
  const by={name:cmpName,version:(a,b)=>(a.package||'').localeCompare(b.package||'')||(b.versionCode-a.versionCode),size:(a,b)=>b.fileSize-a.fileSize||cmpName(a,b),date:(a,b)=>b.modified-a.modified||cmpName(a,b)}[st.sort]||cmpName;
  return list.sort((a,b)=>(a.state==='loading')-(b.state==='loading')||by(a,b))}

/* ================= opening files ================= */
const WORKERS=Math.max(4,Math.min(8,navigator.hardwareConcurrency||4));
const remember=()=>store.get('last','on')==='on';
let onFound=null; // takes the files a running scan reports before it ends
let addFiles=null; // adds files to the list on screen
/* Folders start a new list; files join the one already open. */
async function openPaths(paths,opts={}){
  if(!DESKTOP){ui.alert('APK Peek',t('webNote'));return}
  if(!paths||!paths.length)return;
  if(st.src&&addFiles&&!opts.again&&paths.every(isPkg)){addFiles(paths);return}
  const token=++st.token;
  const dirs=paths.filter((p)=>!isPkg(p)),folder=dirs.length===1?dirs[0]:null;
  st.src={paths,dirs,folder};
  st.items=[];st.byId.clear();st.sel.clear();st.anchor=null;st.open=null;st.scanning=true;
  if(!opts.again)st.filter='all';
  showMain();render();
  const seen=new Map(),queue=[];let running=0,timer=0;
  // Drawing waits longer when it costs more, so a big folder never blocks the window.
  let gap=60;
  const draw=()=>{if(timer)return;timer=setTimeout(()=>{timer=0;if(token!==st.token)return;const t0=performance.now();analyze();render();gap=Math.max(60,(performance.now()-t0)*3)},gap)};
  const work=async()=>{while(queue.length&&token===st.token){const it=queue.shift();if(!st.byId.has(it.id))continue;let r;
    try{r=await invoke('inspect',{path:it.path})}catch(e){r={error:'unreadable'}}
    if(token!==st.token)return;
    Object.assign(it,r||{});it.hay=null;it.state=it.error?'bad':'ok';draw()}
    running--};
  const add=(files)=>{for(const p of files){const k=p.toLowerCase(),had=seen.get(k);if(had&&st.byId.has(had.id)&&had.path.toLowerCase()===k)continue;
      const it={id:nextId++,path:p,file:baseName(p),state:'loading',fileSize:0,versionCode:0,modified:0,permissions:[],abis:[],splits:[]};
      seen.set(k,it);st.items.push(it);st.byId.set(it.id,it);queue.push(it)}
    while(running<WORKERS&&queue.length){running++;work()}};
  const at=(p)=>st.items.find((i)=>i.path.toLowerCase()===p.toLowerCase());
  addFiles=(files)=>{st.src.paths=[...new Set([...st.src.paths,...files])];add(files.filter((p)=>!at(p)));st.filter='all';st.q='';byId('q').value='';
    const its=files.map(at).filter(Boolean);st.sel=new Set(its.map((i)=>i.id));st.anchor=its[0].id;analyze();openDetails(its[0].id)};
  onFound=(m)=>{if(m&&m.scan===token&&token===st.token){add(m.files||[]);draw()}};
  let files;try{files=await invoke('list_packages',{paths,deep:!!(dirs.length&&st.deep),scan:token})}
  catch(e){if(token!==st.token)return;clearAll();if(!opts.restore)ui.toast(t('folderGone'),'error');return}
  if(token!==st.token)return;
  st.scanning=false;add(files||[]);
  if(folder&&remember())store.set('lastFolder',folder);
  if(opts.show){const it=st.items.find((i)=>i.path===opts.show);if(it)st.open=it.id}
  else if(!dirs.length&&st.items.length)st.open=st.items[0].id;
  render();
}
const srcName=()=>{const {folder,dirs}=st.src;return folder?baseName(folder):dirs.length?count(dirs.length,'folders'):count(st.items.length,'files')};
/* Reads the same folders again: new files appear, deleted ones go. */
function refreshList(){if(!st.src||st.scanning)return;const it=st.byId.get(st.open);openPaths(st.src.paths,{again:true,show:it?it.path:'-'})}
async function pickFiles(){if(!DESKTOP)return ui.alert('APK Peek',t('webNote'));const p=await invoke('pick_files',{title:t('chooseFiles')}).catch(()=>[]);if(p&&p.length)openPaths(p)}
async function pickFolder(){if(!DESKTOP)return ui.alert('APK Peek',t('webNote'));const p=await invoke('pick_folder',{title:t('chooseFolder'),start:(st.src&&st.src.folder)||store.get('lastFolder',null)}).catch(()=>null);if(p)openPaths([p])}
function clearAll(){st.token++;if(st.scanning){st.scanning=false;invoke('list_packages',{paths:[],deep:false,scan:st.token}).catch(()=>{})}
  st.items=[];st.byId.clear();st.src=addFiles=null;st.sel.clear();st.open=null;st.q='';byId('q').value='';showMain();render()}

/* ================= rendering ================= */
function showMain(){const has=!!st.src;byId('home').hidden=has;byId('gallery').hidden=!has;byId('bar').hidden=!has}
function badges(it){const b=[];
  if(it.state==='bad')b.push(['bad',t('bBroken')]);
  if(it.kind&&it.kind!=='apk')b.push(['kind',kindText(it.kind)]);
  if(it.older)b.push(['older',t('bOlder')]);else if(it.dup)b.push(['dup',t('bDup')]);else if(it.otherCpu)b.push(['kind',t('bCpu')]);
  if(it.signerDiff)b.push(['signer',t('bSigner')]);
  if(it.signer&&it.signer.debug)b.push(['debug',t('bDebug')]);
  return b.map(([c,s])=>`<i class="bd ${c}">${esc(s)}</i>`).join('')}
function iconImg(it,cls=''){return it.state==='loading'?`<span class="sk ${cls}"></span>`:`<img class="${cls}" alt="" draggable="false">`}
function card(it){const on=st.sel.has(it.id)?' on':'',op=st.open===it.id?' open':'';
  if(st.view==='list')return `<div class="row-it${on}${op}" data-id="${it.id}" tabindex="-1">${iconImg(it,'ri')}<div class="rn"><b>${esc(it.state==='loading'?it.file:nameOf(it))}</b><small>${esc(it.file)}</small></div>
    <span class="rp">${esc(it.package||'')}</span><span class="rv">${esc(verText(it))}</span><span class="ra">${it.minSdk?esc(androidName(it.minSdk)):''}</span><span class="rs">${fmtSize(it.fileSize)}</span><span class="rb">${badges(it)}</span></div>`;
  return `<div class="tile${on}${op}${it.state==='bad'?' bad':''}" data-id="${it.id}" tabindex="-1">${iconImg(it,'ti')}<b>${esc(it.state==='loading'?it.file:nameOf(it))}</b>
    <small>${it.state==='ok'?`${ltr(verText(it))} · ${fmtSize(it.fileSize)}`:it.state==='bad'?esc(it.file):'&nbsp;'}</small><span class="bds">${badges(it)}</span></div>`}
// Keeps the cards that did not change: rebuilding hundreds of them for every file read froze the window.
function paint(grid,head,list){
  const tpl=document.createElement('template'),make=(html)=>{tpl.innerHTML=html;return tpl.content.firstElementChild};
  const want=head?[make(head)]:[];
  for(const it of list){const html=card(it);
    if(!it.node||it.html!==html){it.node=make(html);it.html=html;const img=$('img',it.node);if(img)img.src=it.icon||FALLBACK}
    want.push(it.node)}
  const keep=new Set(want);[...grid.children].forEach((el)=>{if(!keep.has(el))el.remove()});
  let cur=grid.firstElementChild;for(const el of want){if(el===cur)cur=cur.nextElementSibling;else grid.insertBefore(el,cur)}}
function render(){
  if(!st.src){renderPanel();return}
  const list=visible();
  // What a search or a filter hides is no longer selected: actions only touch what is on screen.
  if(st.sel.size){const on=new Set(list.map((i)=>i.id));for(const id of [...st.sel])if(!on.has(id))st.sel.delete(id)}
  const grid=byId('grid');grid.className=st.view==='list'?'list':'grid';
  paint(grid,st.view==='list'&&list.length?`<div class="row-h"><span></span><span>${t('colName')}</span><span>${t('colPackage')}</span><span>${t('colVersion')}</span><span>${t('colAndroid')}</span><span>${t('colSize')}</span><span></span></div>`:'',list);
  const none=byId('none'),blank=!st.items.length,searching=st.scanning&&blank;byId('scan').hidden=!searching;none.hidden=!!list.length||searching;
  $('p',none).textContent=t(blank?'emptyFolder':'noMatch');byId('noneDeep').hidden=!(blank&&st.src.dirs.length&&!st.deep);
  // toolbar
  byId('srcName').textContent=srcName();
  byId('srcCount').textContent=st.src.dirs.length&&!searching?`· ${count(st.items.length,'files')}`:'';
  byId('deepWrap').hidden=!st.src.dirs.length;byId('deep').checked=st.deep;
  const counts=Object.fromEntries(FILTERS.map(([id,,f])=>[id,st.items.filter(f).length]));
  byId('filters').innerHTML=searching?'':FILTERS.filter(([id])=>id==='all'||counts[id]).map(([id,k])=>`<button class="fchip${st.filter===id?' on':''} f-${id}" data-f="${id}">${t(k)}<i>${counts[id]}</i></button>`).join('');
  $$('#viewSeg button').forEach((b)=>b.classList.toggle('on',b.dataset.view===st.view));
  const n=targets().length,some=st.sel.size>0;
  for(const [id,one,all] of [['btnRename','rename','renameAll'],['btnExport','exportIcons','exportAll']]){const b=byId(id),x=some?`${t(one)} (${n})`:t(all);$('span:last-child',b).textContent=x;b.title=x;b.setAttribute('aria-label',x);b.disabled=!n;b.dataset.n=some?n:t('fAll')}
  const junk=st.items.filter((i)=>i.better).length,cb=byId('btnClean');cb.hidden=!junk||st.scanning;$('i',cb).textContent=junk;
  const pr=byId('progress'),total=st.items.length,done=st.items.filter((i)=>i.state!=='loading').length;pr.hidden=searching||(!st.scanning&&done===total);
  if(!pr.hidden){$('i',pr).style.width=total&&!st.scanning?Math.round(done/total*100)+'%':'0';$('span',pr).textContent=st.scanning?t('scanFound',{n:total}):t('reading',{d:done,n:total})}
  renderPanel();
}

/* ================= details panel ================= */
function fact(k,v,raw){return v?`<div class="fact"><span>${t(k)}</span><b>${raw?v:esc(v)}</b></div>`:''}
function permRows(it){const sens=[],mid=[],low=[],own=[];
  for(const p of it.permissions||[]){const short=p.replace(/^android\.permission\./,'').replace(/^com\.android\.[\w.]*permission\./,'');
    const d=p.startsWith('android.permission.')||p.startsWith('com.android.')?PERMS[short]:null;
    const row={p,short,text:d?(AR?d[1]:d[2]):short.replace(/_/g,' ').toLowerCase()};
    if(!d&&!p.startsWith('android.permission.')&&!p.startsWith('com.android.')){own.push(row);continue}
    (d&&d[0]===3?sens:d&&d[0]===2?mid:low).push(row)}
  return {sens,mid,low,own}}
function renderPerms(it){const {sens,mid,low,own}=permRows(it);const all=sens.length+mid.length+low.length;
  if(!all&&!own.length)return `<p class="muted small">${t('noPerms')}</p>`;
  const li=(r,c)=>`<li class="${c}" title="${esc(r.p)}"><i></i><span>${esc(r.text)}</span></li>`;
  const main=[...sens.map((r)=>li(r,'s3')),...mid.map((r)=>li(r,'s2'))],rest=[...low.map((r)=>li(r,'s1'))];
  const more=main.length>0&&rest.length>0;
  return `<ul class="perms">${main.join('')}${more?'':rest.join('')}</ul>${more?`<details class="more"><summary>${t('showAll',{n:all})}</summary><ul class="perms">${rest.join('')}</ul></details>`:''}
    ${own.length?`<details class="more"><summary>${t('otherPerms')} (${own.length})</summary><ul class="perms raw">${own.map((r)=>`<li title="${esc(r.p)}"><span dir="ltr">${esc(r.p)}</span></li>`).join('')}</ul></details>`:''}`}
function signerBlock(it){const s=it.signer;
  if(!s)return `<p class="warn">${ic('shield-alert')}${t('notSigned')}</p>`;
  if(!s.sha256)return `<p class="warn">${ic('shield-alert')}${t('signerUnread')}</p><div class="facts">${fact('schemes',(s.schemes||[]).join(' · '))}</div>`;
  const g=st.groups&&st.groups.get(it.package);
  const rel=g&&g.length>1?(it.signerDiff?`<p class="warn">${ic('shield-alert')}${t('signerDiff')}</p>`:`<p class="ok">${ic('shield-check')}${t('signerSame')}</p>`):'';
  const who=s.commonName||s.organization||s.subject||'—';
  return `${rel}${s.debug?`<p class="warn">${ic('flask-conical')}${t('debugWarn')}</p>`:''}
    <div class="facts">${fact('signedBy',`<bdi>${esc(who)}</bdi>${s.organization&&s.organization!==who?` <small>(${esc(s.organization)})</small>`:''}`,true)}
    ${fact('schemes',(s.schemes||[]).join(' · '))}${fact('validTo',s.validTo)}</div>
    <div class="fp"><span>${t('fingerprint')}</span><code dir="ltr">${esc(s.sha256)}</code><button class="mini" data-copy="${esc(s.sha256)}" title="${t('copy')}">${ic('copy')}</button></div>
    <p class="muted small">${t('signerNote')}</p>`}
function renderPanel(){const p=byId('panel');const it=st.open&&st.byId.get(st.open);
  document.body.classList.toggle('has-panel',!!it);p.hidden=!it;if(!it){p.innerHTML='';p.dataset.id='';return}
  if(p.dataset.id===String(it.id)&&p.dataset.state===it.state)return;
  p.dataset.id=it.id;p.dataset.state=it.state;
  if(it.state==='loading'){p.innerHTML=`<div class="p-head"><span class="sk big"></span></div>`;return}
  const head=`<div class="p-top"><button class="m-x" id="pClose" title="${t('close')}">${ic('x')}</button></div>
    <div class="p-head"><img id="pIcon" src="${it.icon||FALLBACK}" alt=""><div><h2>${esc(nameOf(it))}</h2>${otherName(it)?`<small>${esc(otherName(it))}</small>`:''}
    <div class="bds">${badges(it)}</div></div></div>`;
  if(it.state==='bad'){p.innerHTML=head+`<div class="p-sec"><p class="warn">${ic('file-x')}<span><b>${t('unreadTitle')}</b><br>${t(it.error==='invalid'?'invalid':'unreadable')}</span></p>
    <div class="facts">${fact('file',it.file)}${fact('size',fmtSize(it.fileSize))}</div></div>
    <div class="p-actions"><button class="btn sm" data-act="folder">${ic('folder-search')}${t('showFolder')}</button></div>`;return}
  const cpu=(it.abis&&it.abis.length)?it.abis.join(' · '):t('anyCpu');
  const target=it.targetSdk?`${t('androidT',{v:androidName(it.targetSdk)})} · API ${it.targetSdk}`:'';
  const {sens}=permRows(it);
  p.innerHTML=head+`<div class="p-actions">
      <button class="btn sm primary" data-act="saveIcon">${ic('image-down')}${t('saveIcon')}</button>
      <button class="btn sm" data-act="rename">${ic('text-cursor-input')}${t('rename')}</button>
      <button class="icon-btn sm" data-act="folder" title="${t('showFolder')}">${ic('folder-search')}</button>
      <button class="icon-btn sm" data-act="copy" title="${t('copyInfo')}">${ic('clipboard-copy')}</button></div>
    <div class="p-sec"><div class="facts">
      ${fact('package',`<code dir="ltr">${esc(it.package)}</code><button class="mini" data-copy="${esc(it.package)}" title="${t('copy')}">${ic('copy')}</button>`,true)}
      ${fact('version',ltr(it.versionName||'—'),true)}${fact('versionCode',String(it.versionCode||'—'))}
      ${fact('runsOn',androidLabel(it.minSdk))}${fact('targets',target)}
      ${fact('format',kindText(it.kind)+(it.splits&&it.splits.length?` · ${t('splitsN',{n:it.splits.length+1})}`:''))}
      ${fact('cpu',`<bdi dir="ltr">${esc(cpu)}</bdi>`,true)}${fact('size',fmtSize(it.fileSize))}${fact('modified',fmtDate(it.modified))}
      ${fact('file',`<bdi>${esc(it.file)}</bdi>`,true)}</div></div>
    <div class="p-sec"><h4>${ic('shield')}${t('perms')}${sens.length?`<i class="bd sens">${t('permsSens',{n:sens.length})}</i>`:''}</h4>${renderPerms(it)}</div>
    <div class="p-sec"><h4>${ic('signature')}${t('signature')}</h4>${signerBlock(it)}</div>`;
  if(DESKTOP)invoke('icon',{path:it.path,size:256}).then((u)=>{const img=byId('pIcon');if(img&&byId('panel').dataset.id===String(it.id))img.src=u}).catch(()=>{});
}
function openDetails(id){st.open=id;byId('panel').dataset.id='';render();
  const el=$(`[data-id="${id}"]`,byId('grid'));if(el)el.scrollIntoView({block:'nearest'})}
function closeDetails(){st.open=null;render()}
function infoText(it){const s=it.signer;return [nameOf(it)+(otherName(it)?` (${otherName(it)})`:''),
  `${t('package')}: ${it.package}`,`${t('version')}: ${it.versionName} (${it.versionCode})`,`${t('runsOn')}: ${androidLabel(it.minSdk)}`,
  `${t('size')}: ${fmtSize(it.fileSize)}`,`${t('file')}: ${it.path}`,s&&s.sha256?`${t('fingerprint')}: ${s.sha256}`:''].filter(Boolean).join('\n')}
byId('panel').addEventListener('click',(e)=>{const c=e.target.closest('[data-copy]');if(c){copyText(c.dataset.copy);return}
  if(e.target.closest('#pClose')){closeDetails();return}
  const a=e.target.closest('[data-act]');if(!a)return;const it=st.byId.get(st.open);if(!it)return;
  ({saveIcon:()=>exportDialog([it]),rename:()=>renameDialog([it]),folder:()=>showInFolder(it),copy:()=>copyText(infoText(it))})[a.dataset.act]?.()});
function showInFolder(it){if(DESKTOP)invoke('show_in_folder',{path:it.path}).catch(()=>{})}

/* ================= selection and keyboard ================= */
function clickItem(e,id){
  const list=visible().map((i)=>i.id);
  if(e.shiftKey&&st.anchor!=null){const a=list.indexOf(st.anchor),b=list.indexOf(id);if(a>=0&&b>=0){if(!(e.ctrlKey||e.metaKey))st.sel.clear();for(let i=Math.min(a,b);i<=Math.max(a,b);i++)st.sel.add(list[i])}}
  else if(e.ctrlKey||e.metaKey){st.sel.has(id)?st.sel.delete(id):st.sel.add(id);st.anchor=id}
  else{st.sel.clear();st.sel.add(id);st.anchor=id}
  if(!(e.ctrlKey||e.metaKey)||st.sel.has(id))st.open=id;
  byId('panel').dataset.id='';render()}
byId('grid').addEventListener('click',(e)=>{const el=e.target.closest('[data-id]');if(!el)return;clickItem(e,+el.dataset.id)});
byId('grid').addEventListener('dblclick',(e)=>{const el=e.target.closest('[data-id]');if(el)showInFolder(st.byId.get(+el.dataset.id))});
// Toolbar actions work on the selection; on every app shown only when nothing is selected.
const targets=()=>visible().filter((i)=>i.state==='ok'&&(!st.sel.size||st.sel.has(i.id)));
function moveFocus(d){const list=visible();if(!list.length)return;let i=list.findIndex((x)=>x.id===st.open);
  const cols=st.view==='grid'?Math.max(1,Math.round(byId('grid').clientWidth/($('.tile',byId('grid'))?.offsetWidth+10||150))):1;
  const step={ArrowDown:cols,ArrowUp:-cols,ArrowRight:AR?-1:1,ArrowLeft:AR?1:-1}[d]||0;
  i=i<0?0:Math.max(0,Math.min(list.length-1,i+step));st.sel.clear();st.sel.add(list[i].id);st.anchor=list[i].id;openDetails(list[i].id)}

/* ================= context menu ================= */
function openCtx(x,y,title,items){const c=byId('ctx');
  c.innerHTML=(title?`<div class="ctx-h">${esc(title)}</div>`:'')+items.map((it,i)=>it==='-'?'<hr>':`<button data-i="${i}" class="${it.cls||''}" role="menuitem">${ic(it.icon)}<span>${esc(it.text)}</span></button>`).join('');
  c.hidden=false;const r=c.getBoundingClientRect();
  c.style.left=Math.max(6,Math.min(x-(AR?r.width:0),innerWidth-r.width-6))+'px';c.style.top=Math.max(6,Math.min(y,innerHeight-r.height-6))+'px';
  c.onclick=(e)=>{const b=e.target.closest('button[data-i]');if(!b)return;closeCtx();items[+b.dataset.i].fn()};
  const f=$('button',c);if(f)f.focus({preventScroll:true})}
function closeCtx(){byId('ctx').hidden=true}
document.addEventListener('contextmenu',(e)=>{const el=e.target.closest('#grid [data-id]');
  if(el){e.preventDefault();const id=+el.dataset.id;if(!st.sel.has(id)){st.sel.clear();st.sel.add(id);st.anchor=id;render()}
    const it=st.byId.get(id),many=st.sel.size>1,sel=visible().filter((i)=>st.sel.has(i.id)&&i.state==='ok');
    const items=[];
    if(!many)items.push({icon:'panel-right-open',text:t('details'),fn:()=>openDetails(id)});
    if(it.state==='ok')items.push({icon:'image-down',text:many?`${t('exportIcons')} (${sel.length})`:t('saveIcon'),fn:()=>exportDialog(many?sel:[it])},
      {icon:'text-cursor-input',text:many?`${t('rename')} (${sel.length})`:t('rename'),fn:()=>renameDialog(many?sel:[it])});
    if(!many&&it.package)items.push({icon:'copy',text:t('copyPackage'),fn:()=>copyText(it.package)});
    if(!many)items.push({icon:'folder-search',text:t('showFolder'),fn:()=>showInFolder(it)});
    items.push('-',{icon:'list-x',text:t('removeItem'),fn:removeSelected});
    openCtx(e.clientX,e.clientY,many?t('selected',{n:st.sel.size}):nameOf(it),items);return}
  closeCtx();if(DESKTOP&&!typing(e.target))e.preventDefault()});
['pointerdown','scroll','resize','blur'].forEach((ev)=>window.addEventListener(ev,(e)=>{if(ev==='blur'&&e.target!==window)return;
  if(e.target&&e.target.closest&&e.target.closest('#ctx'))return;closeCtx()},true));
byId('ctx').addEventListener('keydown',(e)=>{const bs=$$('#ctx button'),i=bs.indexOf(document.activeElement);
  if(e.key==='Escape'){e.preventDefault();e.stopPropagation();closeCtx()}
  else if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();const n=bs[(i+(e.key==='ArrowDown'?1:-1)+bs.length)%bs.length];if(n)n.focus()}});
function dropItems(ids){const at=st.items.map((it,i)=>[i,it]).filter(([,it])=>ids.has(it.id));st.items=st.items.filter((i)=>!ids.has(i.id));ids.forEach((id)=>st.byId.delete(id));
  if(ids.has(st.open))st.open=null;ids.forEach((id)=>st.sel.delete(id));analyze();render();return at}
function removeSelected(){const token=st.token,at=dropItems(new Set(st.sel));
  ui.toast(t('removed',{n:count(at.length,'files')}),'info',7000,{text:t('undo'),fn:()=>{if(token!==st.token)return;for(const [i,it] of at){st.items.splice(i,0,it);st.byId.set(it.id,it)}analyze();render()}})}

/* ================= clean up ================= */
/* Old and duplicate files that a better copy makes unnecessary. The copy that stays is never in the list. */
async function cleanDialog(){const list=st.items.filter((i)=>i.better);if(!list.length)return;const off=new Set();
  const row=(it)=>{const b=it.better,why=b.versionCode>it.versionCode?t('cleanOld',{v:verText(b)}):t('cleanDup',{f:b.file});
    return `<li><label><input type="checkbox" data-id="${it.id}" checked><img src="${it.icon||FALLBACK}" alt=""><span><b>${esc(nameOf(it))} ${ltr(verText(it))}</b><small><bdi>${esc(it.file)}</bdi> · ${esc(why)}</small></span><i>${fmtSize(it.fileSize)}</i></label></li>`};
  const go=await ui.modal({title:t('cleanTitle'),wide:true,html:`<div class="form"><p class="muted" style="margin:0 0 6px">${t('cleanIntro')}</p><ul class="clean" id="cleanList">${list.map(row).join('')}</ul><b id="cleanSum"></b></div>`,
    buttons:[{text:t('cleanGo'),cls:'primary',icon:'trash-2',id:'cleanGo',value:true},{text:t('cancel'),cls:'ghost',value:false}],
    onOpen:()=>{const sync=()=>{const on=list.filter((i)=>!off.has(i.id));byId('cleanSum').textContent=t('cleanSum',{n:count(on.length,'files'),s:fmtSize(on.reduce((a,i)=>a+i.fileSize,0))});byId('cleanGo').disabled=!on.length};
      byId('cleanList').onchange=(e)=>{const id=+e.target.dataset.id;e.target.checked?off.delete(id):off.add(id);sync()};sync()}});
  if(!go)return;const todo=list.filter((i)=>!off.has(i.id)),token=st.token,gone=new Set();let left=0;
  for(const [i,it] of todo.entries()){ui.busy(t('cleanGo'),i/todo.length,true);if(ui.stopped)break;
    try{await invoke('recycle',{path:it.path,keep:it.better.path})?gone.add(it.id):left++}catch(e){left++}}
  ui.idle();if(token===st.token&&gone.size)dropItems(gone);
  if(gone.size)ui.toast(t('cleanDone',{n:count(gone.size,'files')}),'success',6000);if(left)ui.alert(t('cleanGo'),t('cleanFailed',{n:count(left,'files')}))}

/* ================= rename ================= */
const TOKENS=[['{name}','tName'],['{version}','tVersion'],['{code}','tCode'],['{package}','tPackage']];
function fileNameFor(it,pattern,useAr){const name=(useAr&&it.labelAr)||it.labelEn||it.label||it.file.replace(/\.[^.]+$/,'');
  return pattern.replace(/\{name\}/g,name).replace(/\{version\}/g,it.versionName||String(it.versionCode||'')).replace(/\{code\}/g,String(it.versionCode||'')).replace(/\{package\}/g,it.package||'')
    .replace(/[\\/:*?"<>|\u0000-\u001f]/g,'-').replace(/\s+/g,' ').trim().replace(/[. ]+$/,'')||'app'}
const extOf=(f)=>(f.match(/\.[^.]+$/)||['.apk'])[0];
function renameDialog(list){list=(list||targets()).filter((i)=>i.state==='ok');if(!list.length)return;
  let pattern=store.get('pattern','{name}_v{version}'),useAr=store.get('nameAr',AR);
  const preview=()=>{const rows=list.slice(0,8).map((it)=>{const n=fileNameFor(it,pattern,useAr)+extOf(it.file);
      return `<li><bdi>${esc(it.file)}</bdi><span>${ic(AR?'arrow-left':'arrow-right')}</span><bdi class="${n===it.file?'same':''}">${esc(n)}</bdi></li>`}).join('');
    byId('renPv').innerHTML=rows+(list.length>8?`<li class="muted">${t('renMore',{n:list.length-8})}</li>`:'')};
  ui.modal({title:t('renTitle'),wide:true,html:`<div class="form">
    <label class="lbl">${t('renPattern')}</label><input id="renPat" class="inp" dir="auto" value="${esc(pattern)}" spellcheck="false">
    <div class="chips tok"><span class="muted">${t('renTokens')}</span>${TOKENS.map(([k,l])=>`<button class="chip" data-tok="${k}">${t(l)}</button>`).join('')}</div>
    <label class="lbl">${t('renLang')}</label><div class="segx" id="renLang"><button data-ar="1" class="${useAr?'on':''}">${t('renAr')}</button><button data-ar="0" class="${useAr?'':'on'}">${t('renEn')}</button></div>
    <label class="lbl">${t('renPreview')} <span class="muted">· ${t('renScope',{n:count(list.length,'files')})}</span></label><ul class="pv" id="renPv"></ul></div>`,
    buttons:[{text:t('renApply'),cls:'primary',icon:'text-cursor-input',fn:(done)=>{done(true);doRename(list,pattern,useAr)}},{text:t('cancel'),cls:'ghost',value:false}],
    onOpen:()=>{const inp=byId('renPat');preview();const typed=()=>{pattern=inp.value;store.set('pattern',pattern.trim()?pattern:'{name}_v{version}');$('#mBtns .primary').disabled=!pattern.trim();preview()};inp.addEventListener('input',typed);
      $$('[data-tok]').forEach((b)=>b.onclick=()=>{const s=inp.selectionStart??inp.value.length;inp.value=inp.value.slice(0,s)+b.dataset.tok+inp.value.slice(inp.selectionEnd??s);inp.focus();typed()});
      $$('#renLang button').forEach((b)=>b.onclick=()=>{useAr=b.dataset.ar==='1';$$('#renLang button').forEach((x)=>x.classList.toggle('on',x===b));preview()});
      inp.focus();inp.select()}})}
async function doRename(list,pattern,useAr){store.set('pattern',pattern);store.set('nameAr',useAr);
  let ok=0,same=0;const errors=[],done1=[];renamed=[];ui.busy(t('rename'),0,true);
  for(let i=0;i<list.length;i++){const it=list[i];const name=fileNameFor(it,pattern,useAr);ui.busy(t('rename'),i/list.length);if(ui.stopped)break;
    if(name+extOf(it.file)===it.file){same++;continue}
    let n=name,tries=1,done=false;
    while(!done&&tries<200){if(n+extOf(it.file)===it.file){same++;break}
      try{const old=it.path,np=await invoke('rename_file',{path:old,name:n});done1.push([it,old]);setPath(it,np);ok++;done=true}
      catch(e){if(String(e)==='exists'){tries++;n=`${name} (${tries})`}else{errors.push([it.file,errText(e)]);done=true}}}}
  ui.idle();byId('panel').dataset.id='';render();
  renamed=done1;
  ui.toast([t('renDone',{n:count(ok,'files')}),same?t('renSame',{n:count(same,'files')}):''].filter(Boolean).join(' · '),ok?'success':'info',ok?12000:4500,ok?{text:t('undo'),fn:()=>{if(renamed===done1)undoRename()}}:null);
  if(errors.length)ui.alert(t('renTitle'),errors.map(([f,why])=>t('renFailed',{f,why})).join('\n'))}
/* The last renaming, until the next one: the toast's button or Ctrl+Z. */
let renamed=[];
const setPath=(it,p)=>{if(st.src)st.src.paths=st.src.paths.map((x)=>x===it.path?p:x);it.path=p;it.file=baseName(p);it.hay=null};
async function undoRename(){const list=renamed.reverse();renamed=[];if(!list.length)return;let bad=0;const old1=list.some(([it])=>st.byId.get(it.id)!==it);ui.busy(t('undo'),0);
  for(const [i,[it,old]] of list.entries()){ui.busy(t('undo'),i/list.length);try{await invoke('rename_back',{path:it.path,old});setPath(it,old)}catch(e){bad++}}
  ui.idle();byId('panel').dataset.id='';$$('.toast').forEach((x)=>x.remove());render();if(old1)refreshList();if(bad)ui.alert(t('undo'),t('renUndoFailed',{n:count(bad,'files')}));else ui.toast(t('undone'),'success')}

/* ================= export icons ================= */
const SIZES=[48,72,96,128,192,256,512,1024];
function exportDialog(list){list=(list||targets()).filter((i)=>i.state==='ok');if(!list.length)return;
  const one=list.length===1;let size=store.get('expSize',512),fmt=store.get('expFmt','png');
  const sync=()=>{$$('#expSize .chip').forEach((b)=>b.classList.toggle('on',+b.dataset.s===size));$$('#expFmt button').forEach((b)=>b.classList.toggle('on',b.dataset.f===fmt));
    byId('expSizeWrap').hidden=fmt==='ico';byId('icoNote').hidden=fmt!=='ico'};
  ui.modal({title:one?t('saveTitle'):`${t('expTitle')} · ${count(list.length,'icons')}`,html:`<div class="form">
    ${one?`<div class="exp-pv"><img src="${list[0].icon||FALLBACK}" alt=""><b>${esc(nameOf(list[0]))}</b></div>`:`<div class="exp-strip">${list.slice(0,12).map((i)=>`<img src="${i.icon||FALLBACK}" alt="">`).join('')}</div>`}
    <label class="lbl">${t('expFormat')}</label><div class="segx" id="expFmt"><button data-f="png">PNG</button><button data-f="ico">ICO</button></div>
    <div id="expSizeWrap"><label class="lbl">${t('expSize')}</label><div class="chips" id="expSize">${SIZES.map((s)=>`<button class="chip" data-s="${s}">${s}</button>`).join('')}</div></div>
    <p class="muted small" id="icoNote">${t('icoNote')}</p></div>`,
    buttons:[{text:one?t('saveGo'):t('expGo'),cls:'primary',icon:'download',fn:(done)=>{done(true);store.set('expSize',size);store.set('expFmt',fmt);doExport(list,size,fmt)}},{text:t('cancel'),cls:'ghost',value:false}],
    onOpen:()=>{sync();$$('#expSize .chip').forEach((b)=>b.onclick=()=>{size=+b.dataset.s;sync()});$$('#expFmt button').forEach((b)=>b.onclick=()=>{fmt=b.dataset.f;sync()})}})}
async function doExport(list,size,fmt){if(!DESKTOP)return;const pattern=store.get('pattern','{name}_v{version}'),useAr=store.get('nameAr',AR);
  if(list.length===1){const it=list[0];try{const p=await invoke('save_icon',{path:it.path,size,format:fmt,name:fileNameFor(it,pattern,useAr),title:t('saveTitle')});
    if(p)ui.toast(t('saved'),'success',5000,{text:t('showFolder'),fn:()=>invoke('show_in_folder',{path:p})})}catch(e){ui.toast(`${t('expFailed',{n:count(1,'icons')})}: ${errText(e)}`,'error',7000)}return}
  const folder=await invoke('pick_folder',{title:t('chooseFolder'),start:null}).catch(()=>null);if(!folder)return;let ok=0,bad=0,why='';
  for(const [i,it] of list.entries()){ui.busy(`${t('expTitle')} · ${i} / ${list.length}`,i/list.length,true);if(ui.stopped)break;
    try{await invoke('export_icon',{path:it.path,folder,name:fileNameFor(it,pattern,useAr),size,format:fmt});ok++}catch(e){bad++;why=errText(e);if(['denied','full'].includes(String(e)))break}}
  const stopped=ui.stopped;ui.idle();
  ui.toast([stopped?t('stopped'):'',t('expDone',{n:count(ok,'icons')}),bad?`${t('expFailed',{n:count(bad,'icons')})}: ${why}`:''].filter(Boolean).join(' · '),bad||stopped?'info':'success',bad?10000:6000,
    ok?{text:t('openFolderBtn'),fn:()=>invoke('show_in_folder',{path:folder}).catch(()=>{})}:null)}

/* ================= toolbar ================= */
byId('filters').addEventListener('click',(e)=>{const b=e.target.closest('[data-f]');if(!b)return;st.filter=b.dataset.f;render()});
const sortSel=byId('sort');
function fillSort(){sortSel.innerHTML=[['name','sName'],['version','sVersion'],['size','sSize'],['date','sDate']].map(([v,k])=>`<option value="${v}"${st.sort===v?' selected':''}>${t(k)}</option>`).join('')}
sortSel.onchange=()=>{st.sort=sortSel.value;store.set('sort',st.sort);render()};
$$('#viewSeg button').forEach((b)=>b.onclick=()=>{st.view=b.dataset.view;store.set('view',st.view);render()});
byId('deep').onchange=()=>{st.deep=byId('deep').checked;store.set('deep',st.deep);refreshList()};
byId('noneDeep').onclick=()=>{byId('deep').checked=true;byId('deep').onchange()};
byId('btnRename').onclick=()=>renameDialog();
byId('btnExport').onclick=()=>exportDialog();
byId('btnClear').onclick=clearAll;byId('btnRefresh').onclick=refreshList;byId('btnClean').onclick=cleanDialog;
byId('btnFiles').onclick=pickFiles;byId('btnFolder').onclick=pickFolder;byId('homeFiles').onclick=pickFiles;byId('homeFolder').onclick=pickFolder;
byId('q').addEventListener('input',(e)=>{st.q=e.target.value;render()});

/* ================= keyboard ================= */
// Keys are matched by position (e.code), so shortcuts work with an Arabic keyboard too.
const BROWSER_KEYS=new Set(['F5','KeyR+c','KeyP+c','KeyU+c','KeyJ+c','KeyH+c','KeyG+c','F3','KeyN+c','ArrowLeft+a','ArrowRight+a','BrowserBack','BrowserForward','BrowserRefresh','F7','F12']);
document.addEventListener('keydown',(e)=>{if(!DESKTOP)return;const id=e.code+((e.ctrlKey||e.metaKey)?'+c':e.altKey?'+a':'');
  if(BROWSER_KEYS.has(id)||(BROWSER_KEYS.has(e.code)&&!e.ctrlKey&&!e.altKey))e.preventDefault()},true);
const KEYS=[['Ctrl','O','k1'],['Ctrl+Shift','O','k2'],['Ctrl','F','k3'],['Ctrl','A','k4'],['Ctrl','C','k5'],['F2','','k6'],['Ctrl','Z','k12'],['F5','','k11'],['Ctrl','E','k7'],['Ctrl',',','k8'],['Esc','','k9'],['← ↑ → ↓','','k10']];
document.addEventListener('keydown',(e)=>{
  if(ui._busy||!byId('modal').hidden||!byId('ctx').hidden)return;
  const k=e.code,ctrl=(e.ctrlKey||e.metaKey)&&!e.altKey,q=byId('q'),inText=typing(document.activeElement);
  if(ctrl&&k==='KeyO'){e.preventDefault();e.shiftKey?pickFolder():pickFiles();return}
  if(ctrl&&k==='Comma'){e.preventDefault();openSettings();return}
  if(ctrl&&k==='KeyF'||(!inText&&!ctrl&&(e.key==='/'||k==='Slash'))){e.preventDefault();q.focus();q.select();return}
  if(k==='Escape'){if(document.activeElement===q&&q.value){e.preventDefault();q.value='';st.q='';render();return}
    if(st.open){e.preventDefault();closeDetails();return}if(st.sel.size){st.sel.clear();render()}q.blur();return}
  if(inText||!st.src)return;
  if(ctrl&&k==='KeyA'){e.preventDefault();visible().forEach((i)=>st.sel.add(i.id));render();return}
  if(ctrl&&k==='KeyC'){const it=st.byId.get(st.open);if(it&&it.package){e.preventDefault();copyText(it.package)}return}
  if(ctrl&&k==='KeyE'){e.preventDefault();exportDialog();return}
  if(k==='F2'){e.preventDefault();renameDialog();return}
  if(k==='F5'){refreshList();return}
  if(ctrl&&k==='KeyZ'&&renamed.length){e.preventDefault();undoRename();return}
  if(k==='Delete'&&st.sel.size){e.preventDefault();removeSelected();return}
  if(['ArrowDown','ArrowUp','ArrowLeft','ArrowRight'].includes(k)&&!ctrl){e.preventDefault();moveFocus(k)}
});

/* ================= settings and about ================= */
const OPTS={lang:[['auto','langAuto','monitor'],['ar','العربية',null],['en','English',null]],look:[['auto','auto','monitor'],['dark','dark','moon'],['light','light','sun']],motion:[['auto','auto','monitor'],['calm','calm','zap'],['full','full','sparkles']],last:[['on','on',null],['off','off',null]],upd:[['on','on',null],['off','off',null]]};
const curOpt=(key)=>key==='lang'?langPref():key==='look'?look.theme:key==='last'?store.get('last','on'):key==='upd'?store.get('autoUpd','on'):look.motion;
const segx=(key)=>`<div class="segx">${OPTS[key].map(([v,label,icon])=>`<button class="${curOpt(key)===v?'on':''}" data-opt="${key}" data-v="${v}">${icon?ic(icon):''}${TEXT.en[label]?t(label):label}</button>`).join('')}</div>`;
const kbd=(a,b)=>(a.includes('+')?a.split('+').map((x)=>`<kbd>${x}</kbd>`).join(' + '):`<kbd>${a}</kbd>`)+(b?` + <kbd>${b}</kbd>`:'');
const helpSec=(n)=>`<details${n===1?' open':''}><summary>${t(`h${n}t`)}</summary><ul>${t(`h${n}`).map((x)=>`<li>${esc(x)}</li>`).join('')}</ul></details>`;
function openSettings(){return ui.modal({title:t('settings'),wide:true,buttons:[],html:`<div class="sets">
  <section class="set-sec"><h4>${ic('palette')}${t('appearance')}</h4>
    <div class="set-line"><span><b>${t('language')}</b><small>${t('languageHint')}</small></span>${segx('lang')}</div>
    <div class="set-line"><span><b>${t('colors')}</b><small>${t('colorsHint')}</small></span>${segx('look')}</div>
    <div class="set-line"><span><b>${t('motion')}</b><small>${t('motionHint')}</small></span>${segx('motion')}</div>
  </section>
  <section class="set-sec"><h4>${ic('folder-open')}${t('startup')}</h4>
    <div class="set-line"><span><b>${t('lastFolder')}</b><small>${t('lastFolderHint')}</small><small id="lastPath"></small></span>${segx('last')}</div>
  </section>
  <section class="set-sec"><h4>${ic('folder-tree')}${t('explorer')}</h4>
    <p class="set-p">${t('explorerText')}</p><p class="set-note">${t('explorerTip')}</p>
    ${DESKTOP?`<div class="row"><button class="btn sm" id="setRefresh">${ic('refresh-cw')}${t('refresh')}</button></div>`:''}
  </section>
  <section class="set-sec"><h4>${ic('keyboard')}${t('keys')}</h4>
    <div class="keys2">${KEYS.map(([a,b,k])=>`<div><span>${t(k)}</span><span>${kbd(a,b)}</span></div>`).join('')}</div>
  </section>
  <section class="set-sec"><h4>${ic('circle-help')}${t('help')}</h4>${[1,2,3,4].map(helpSec).join('')}</section>
  <section class="set-sec"><h4>${ic('info')}${t('about')}</h4>
    <div class="about"><img src="img/logo.png" alt=""><div><b>APK Peek</b><small>${t('versionN',{v:APP_VERSION})}</small></div>
      ${DESKTOP?`<button class="btn sm" id="setUpd">${ic('refresh-cw')}${t('checkUpd')}</button>`:''}</div>
    <div class="set-line"><span><b>${t('updAuto')}</b><small>${t('updAutoHint')}</small></span>${segx('upd')}</div>
    <div class="set-line"><span><b>${t('log')}</b><small>${t('logHint')}</small></span><button class="btn sm" id="setLog">${ic('clipboard-copy')}${t('logCopy')}</button></div>
    <div class="links"><a data-link="mailto:${EMAIL}">${ic('mail')}<span>${t('contact')}: <bdi dir="ltr">${EMAIL}</bdi></span></a>
      <a data-link="${REPO}">${ic('code-xml')}<span>${t('source')}</span></a></div>
    <p class="set-note">${t('license')} ${t('credits')}</p>
  </section></div>`,onOpen:showLastPath})}
const showLastPath=()=>{const p=store.get('lastFolder',null);byId('lastPath').innerHTML=p?`<bdi dir="ltr">${pathHtml(p)}</bdi>`:''};
byId('mBody').addEventListener('click',(e)=>{
  const o=e.target.closest('[data-opt]');
  if(o){const key=o.dataset.opt,v=o.dataset.v;$$(`#mBody [data-opt="${key}"]`).forEach((x)=>x.classList.toggle('on',x===o));
    if(key==='lang'){store.set('lang',v);location.reload();return}
    if(key==='last'){store.set('last',v);store.set('lastFolder',v==='on'&&st.src&&st.src.folder||null);showLastPath();return}
    if(key==='upd'){store.set('autoUpd',v);return}
    if(key==='look')look.theme=v;else look.motion=v;store.set(key,v);applyLook();return}
  if(e.target.closest('#setUpd')){updCheck(true);return}
  if(e.target.closest('#setLog')){const l=logRead();l.length?copyText(l.join('\n')):ui.toast(t('logEmpty'),'success');return}
  if(e.target.closest('#setRefresh')){invoke('refresh_explorer').then(()=>ui.toast(t('refreshed'),'success'));return}
  const l=e.target.closest('[data-link]');if(l){if(DESKTOP)invoke('open_link',{url:l.dataset.link}).catch(()=>{});else window.open(l.dataset.link,'_blank','noopener')}});
byId('btnSettings').onclick=openSettings;

/* ================= updates ================= */
const upd={info:null};
/* The changelog of the new version, written in Markdown. */
function notesHtml(n){const x=esc(String(n).split(/\n---\n/)[0].replace(/^\s*#\s.*\n+/,'').trim()).replace(/\*\*(.+?)\*\*/g,'<b>$1</b>').replace(/`(.+?)`/g,'$1');let h='',ul=false;
  for(const l of x.split('\n')){const li=l.match(/^\s*[-*]\s+(.*)/);if(li){h+=(ul?'':'<ul>')+`<li>${li[1]}</li>`;ul=true;continue}if(ul){h+='</ul>';ul=false}
    if(/^#+\s/.test(l))h+=`<h4>${l.replace(/^#+\s/,'')}</h4>`;else if(l.trim()&&!/^-+$/.test(l.trim()))h+=`<p>${l}</p>`}return `<div class="md" dir="auto">${h}${ul?'</ul>':''}</div>`}
async function updShow(){const u=upd.info;if(!u)return;if(await ui.modal({title:t('updAvail',{v:u.version}),wide:true,html:`<div class="form"><p class="muted" style="margin:0 0 6px">${t('updHave',{v:APP_VERSION})}</p>${u.notes?notesHtml(u.notes):''}</div>`,buttons:[{text:t('updNow'),cls:'primary',value:true},{text:t('updLater'),cls:'ghost',value:false}]}))updInstall()}
/* Asked for: a window always gives the result. By itself: only a bar, and only when there is something new. */
async function updCheck(manual){if(!DESKTOP||(!manual&&store.get('autoUpd','on')!=='on'))return;let u=null;if(manual){if(ui.close)ui.close(false);ui.busy(t('updChecking'))}
  try{u=await invoke('check_update',{auto:!manual})}catch(e){if(manual){ui.idle();ui.alert(t('updFail'),t('updFailBody'))}return}finally{if(manual)ui.idle()}
  if(!u){if(manual)ui.alert(t('updLatest'),t('updLatestBody',{v:APP_VERSION}));return}
  upd.info=u;byId('updTitle').textContent=t('updAvail',{v:u.version});byId('updBar').hidden=false;if(manual)updShow()}
async function updInstall(){if(!upd.info||ui._busy)return;byId('updBar').hidden=true;let un=null;ui.busy(t('updDownloading'),0);
  try{un=await TAURI.event.listen('update-progress',(e)=>{const [d,n]=e.payload||[0,0];ui.busy(n?`${t('updDownloading')} ${Math.round(d/n*100)}%`:t('updDownloading'),n?d/n:null)})}catch(e){}
  try{await invoke('install_update');ui.busy(t('updInstalling'))}catch(e){ui.idle();ui.alert(t('updInstallFail'),t('updFailBody'));byId('updBar').hidden=false}finally{if(un)try{un()}catch(e){}}}
byId('updLater').onclick=()=>{byId('updBar').hidden=true};byId('updNews').onclick=updShow;byId('updNow').onclick=updInstall;

/* ================= window ================= */
const WIN_MAX='<svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9" rx="1"/></svg>',
  WIN_RESTORE='<svg viewBox="0 0 10 10"><path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1"/><rect x=".5" y="2.5" width="7" height="7" rx="1"/></svg>';
function initTitleBar(){const W=TAURI.window&&TAURI.window.getCurrentWindow&&TAURI.window.getCurrentWindow();if(!W)return;
  const mx=$('#winctl [data-w=max]');
  const sync=async()=>{const m=await W.isMaximized().catch(()=>false);mx.innerHTML=m?WIN_RESTORE:WIN_MAX;mx.title=t(m?'winRestore':'winMax');mx.setAttribute('aria-label',mx.title)};
  $('#winctl [data-w=min]').onclick=()=>W.minimize();mx.onclick=()=>W.toggleMaximize();$('#winctl [data-w=close]').onclick=()=>W.close();
  W.onResized(sync).catch(()=>{});sync();
  $('.top').addEventListener('mousedown',(e)=>{if(e.button!==0||e.target.closest('button,input,label,select,a'))return;
    e.preventDefault();if(e.detail===2)W.toggleMaximize();else W.startDragging()})}
/* Explorer starts the app once per file: the ones that come together are opened together. */
let takeT=0;
function takeItems(){clearTimeout(takeT);takeT=setTimeout(async()=>{const p=await invoke('launch_items').catch(()=>[]);if(!p||!p.length)return;
  const dirs=p.filter((x)=>!isPkg(x));if(dirs.length)await openPaths(dirs);const files=p.filter(isPkg);if(files.length)openPaths(files)},120)}
async function deskInit(){document.body.classList.add('desktop');
  try{initTitleBar()}catch(e){}
  try{await TAURI.event.listen('scan-found',(e)=>onFound&&onFound(e.payload));
    await TAURI.event.listen('open-items',takeItems);
    await TAURI.event.listen('tauri://drag-enter',()=>document.body.classList.add('dragging'));
    await TAURI.event.listen('tauri://drag-leave',()=>document.body.classList.remove('dragging'));
    await TAURI.event.listen('tauri://drag-drop',(e)=>{document.body.classList.remove('dragging');const p=(e.payload&&e.payload.paths)||[];if(p.length)openPaths(p)})}catch(e){}
  try{const items=await invoke('launch_items'),last=remember()&&store.get('lastFolder',null);
    if(items&&items.length)openPaths(items);else if(last)openPaths([last],{restore:true})}catch(e){}
  invoke('app_ready',{dark:isDark()}).catch(()=>{});lookReady=true;
  setTimeout(()=>updCheck(false),3000)}
function init(){document.title='APK Peek';applyTexts();fillIcons();fillSort();showMain();
  byId('foot').innerHTML=`<span>APK Peek · ${t('versionN',{v:APP_VERSION})}</span><span class="grow"></span>${DESKTOP?`<a id="footUpd">${ic('refresh-cw')}${t('checkUpd')}</a>`:''}`;
  if(DESKTOP)byId('footUpd').onclick=()=>updCheck(true);
  if(DESKTOP)deskInit();else byId('webNote').hidden=false}
init();
