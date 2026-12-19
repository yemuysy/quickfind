'use strict';
const strings={
 shortcut:['全局快捷键','Global shortcut'],enable:['本次启用','Enable for this session'],
 explain:['启用 Ctrl + Alt + 空格后，最小化时也能唤醒搜索栏。窗口和索引会继续占用内存。再次点击键盘按钮可关闭快捷键，关闭窗口会完全退出。不会设置登录自启。','Use Ctrl + Alt + Space to focus search even while minimized. The window and index stay in memory. Click the keyboard again to turn it off. Closing the window quits QuickFind. Start at login stays off.'],
 conflict:['快捷键已被占用或系统拒绝注册。','Shortcut unavailable. Another app may be using it.'],on:['Ctrl + Alt + 空格已启用，点击关闭','Ctrl + Alt + Space is on. Click to disable.'],off:['全局快捷键已关闭','Global shortcut is off'],
 type:['文件类型','File type'],all:['所有类型','All types'],document:['文档','Documents'],picture:['图片','Images'],audio:['音频','Audio'],video:['视频','Video'],archive:['压缩包','Archives'],code:['代码','Code'],app:['程序与快捷方式','Apps & links'],other:['其他','Other'],
 language:['语言','Language'],auto:['跟随系统','System'],choose:['选择文件夹','Choose Folder'],replace:['更换文件夹','Change Folder'],refresh:['刷新索引','Refresh index'],clear:['移除搜索范围','Remove search folder'],stop:['取消','Cancel'],
 intro:['在文件夹中查找','Find files in a folder'],introHint:['只检索本地文件名和路径。文件内容不会被读取，索引会在退出时清除。','Search local filenames and paths. File contents stay unread. The index is discarded when you quit.'],
 prompt:['输入文件名…','Search filenames…'],ext:['扩展名','Extension'],mode:['搜索方式','Search mode'],literal:['文件名','Filename'],pinyin:['全拼','Pinyin'],initials:['首字母','Initials'],
 results:['搜索结果','Search results'],previous:['上一页','Previous page'],next:['下一页','Next page'],show:['在文件夹中显示','Show in Folder'],
 ready:['输入名称开始搜索','Type a name to start'],readyHint:['可用全拼或首字母查找中文文件名。文件变化后，请刷新索引。','Use Pinyin or initials for Chinese names. Refresh the index after files change.'],
 indexing:['正在读取文件名…','Reading filenames…'],searching:['正在查找…','Searching…'],none:['没有匹配的文件','No matching files'],again:['检查拼写、搜索方式和扩展名，或刷新索引。','Check the spelling, mode and extension, or refresh the index.'],
 snapshot:['已索引 {n} 个文件','{n} files indexed'],skipped:['跳过 {n} 项','{n} skipped'],limited:['达到上限，请缩小范围','Limit reached. Choose a smaller folder.'],aliases:['{n} 项读音组合有截断','Reading variants capped for {n} items'],match:['{n} 个结果','{n} matches'],
 tips:['Ctrl + O 选择文件夹','Ctrl + O to choose a folder'],keys:['↑ ↓ 选择，Enter 定位','↑ ↓ to select, Enter to locate'],empty:['文件夹里没有可检索的文件','No searchable files in this folder'],
 fail:['无法完成操作','Couldn’t complete this action'],scope:['请选择本机磁盘中的普通文件夹，避开磁盘根目录、隐藏目录和链接。','Choose a regular local folder. Drive roots, hidden folders and links are excluded.'],access:['文件夹不可访问，请检查权限或重新选择。','Check folder access or choose another folder.'],
 index:['索引未完成。请选择较小的文件夹，检查是否有仅大小写不同的路径。','Indexing failed. Choose a smaller folder and check for paths differing only by case.'],
 term:['请输入文件名片段，不含路径分隔符。','Enter part of a filename without path separators.'],gone:['无法定位此结果，请刷新索引。','This result is unavailable. Refresh the index.'],error:['请重试或选择其他文件夹。','Try again or choose another folder.'],
};
const $=id=>document.getElementById(id),invoke=(name,args)=>window.__TAURI__.core.invoke(name,args);
let lang,scope=null,seq=0,mode='literal',start=0,items=[],total=0,selected=-1,timer,loading=false,pageRequest=0;
const tr=(k,n)=>strings[k][lang].replace('{n}',n?.toLocaleString(lang?'en':'zh-CN')??'');
for(const k of ['all','document','picture','video','audio','archive','code','app','other']){
 const opt=document.createElement('option');opt.dataset.t=k;opt.value=k;$('kind').append(opt);
}
$('kind').onchange=()=>render();
function language(){
 const l=$('language').value;
 lang=(l==='auto'?navigator.language:l).toLowerCase().startsWith('zh')?0:1;
 document.documentElement.lang=lang?'en':'zh-CN';
 document.querySelectorAll('[data-t]').forEach(el=>el.textContent=tr(el.dataset.t));
 document.querySelectorAll('[data-label]').forEach(el=>{
   const t=tr(el.dataset.label);el.setAttribute('aria-label',t);el.title=t;if(el.matches('input'))el.placeholder=t;
 });
}
function status(s){$('status').textContent=s;$('status').title=s;}
function view(state,detail){
 const show=!loading&&!!scope, has=state==='matches';
 for(const id of ['scope','replace','clear','refresh','tools'])$(id).hidden=!show;
 for(const id of ['results','show'])$(id).hidden=!has;
 $('pages').hidden=!has||total<=40;
 $('empty').hidden=has;
 $('choose').hidden=show||loading;
 $('stop').hidden=!loading;
 $('count').textContent=show?tr('snapshot',scope.stats.files):'';
 if(!show){$('folder').textContent='';$('folder').removeAttribute('title');}
 if(show){
   $('folder').textContent=scope.folder.split(/[\\/]/).pop()||scope.folder;
   $('folder').title=scope.folder;
 }
 if(has){
  $('count').textContent=tr('match',total);
  $('previous').disabled=start===0;
  $('next').disabled=start+items.length>=total;
  $('range').textContent=(start+1)+'–'+(start+items.length);
 }else{
  $('headline').textContent=tr(state);
  $('hint').textContent=detail?tr(detail):'';
 }
 if(!show){status(loading?'':tr('tips'));return;}
 const s=scope.stats;
 status([s.limited?tr('limited'):'',s.skipped?tr('skipped',s.skipped):'',s.aliases?tr('aliases',s.aliases):'',has?tr('keys'):tr('snapshot',s.files)].filter(Boolean).join(' · '));
}
function reset(){
 clearTimeout(timer);items=[];total=0;selected=-1;$('results').replaceChildren();$('results').removeAttribute('aria-activedescendant');
}
async function load(pick){
 if(loading)return;
 const n=++seq;loading=true;reset();view('indexing');
 try{
   const data=await invoke('load',{request:n,pick});
   if(n!==seq)return;
   scope=data;
 }catch(e){
   if(n!==seq)return;
   if(e!=='cancel'){scope=null;loading=false;view('fail',strings[e]?e:'error');return;}
 }finally{if(n===seq)loading=false;}
 if(n!==seq)return;
 render();if(scope)$('text').focus();
}
function closeScope(){
 const request=++seq;loading=false;scope=null;reset();$('text').value='';$('ext').value='';$('kind').value='all';view('intro','introHint');
 invoke('clear',{request,forget:true}).catch(()=>{if(seq===request)status(tr('error'));});
 $('choose').focus();
}
function select(i){
 if(!items.length)return;
 selected=Math.max(0,Math.min(items.length-1,i));
 const el=$('results');
 [...el.children].forEach((node,k)=>node.setAttribute('aria-selected',k===selected));
 el.setAttribute('aria-activedescendant','row'+selected);
 el.children[selected].scrollIntoView({block:'nearest'});
}
async function reveal(){
 if(selected<0||pageRequest!==seq)return;
 const request=seq;
 try{await invoke('reveal',{request,slot:selected});}catch{if(request===seq)status(tr('gone'));}
}
function paint(){
 const frag=document.createDocumentFragment();
 items.forEach((path,i)=>{
   const parts=path.split('/'),name=parts.pop(),row=document.createElement('div');
   row.setAttribute('role','option');row.id='row'+i;row.title=path;
   const type=document.createElement('span');type.className='type';type.setAttribute('aria-hidden','true');
   type.textContent=name.includes('.')?name.split('.').pop().slice(0,5).toUpperCase():'—';
   const wrap=document.createElement('div');
   for(const [cls,str] of [['name',name],['dir',parts.join(' › ')||$('folder').textContent]]){
    const el=document.createElement('div');el.className=cls;el.dir='auto';el.textContent=str;wrap.append(el);
   }
   row.append(type,wrap);
   row.onclick=()=>{select(i);$('results').focus({preventScroll:true});};
   row.ondblclick=reveal;frag.append(row);
 });
 $('results').replaceChildren(frag);
 view('matches');select(0);
}
function render(offset=0){
 if(loading){view('indexing');return;}
 if(!scope){view('intro','introHint');return;}
 reset();const n=++seq;start=offset;
 const text=$('text').value.trim(),extension=$('ext').value.trim().replace(/^\./,'');
 if(!text&&!extension&&$('kind').value==='all'){invoke('clear',{request:n,forget:false}).catch(()=>{});view(scope.stats.files?'ready':'empty','readyHint');return;}
 view('searching');
 timer=setTimeout(async()=>{
   try{
     const r=await invoke('search',{request:n,generation:scope.generation,text,filter:[extension,$("kind").value],start,mode});
     if(n!==seq)return;
     items=r.rows;total=r.total;pageRequest=n;
     if(items.length)paint();else view('none','again');
   }catch(e){if(n===seq)view('fail',strings[e]?e:'error');}
 },18);
}
$('language').value=localStorage.getItem('language')||'auto';
$('language').onchange=()=>{localStorage.setItem('language',$('language').value);language();render(start);};
$('choose').onclick=$('replace').onclick=()=>load(true);
$('refresh').onclick=()=>load(false);
$('stop').onclick=$('clear').onclick=closeScope;
$('show').onclick=reveal;
$('previous').onclick=()=>render(Math.max(0,start-40));
$('next').onclick=()=>render(start+40);
for(const b of document.querySelectorAll('[data-mode]'))b.onclick=()=>{
 mode=b.dataset.mode;
 for(const e of b.parentNode.children)e.setAttribute('aria-pressed',e===b);
 render();$('text').focus();
};
for(const el of [$('text'),$('ext')]){
 el.oninput=e=>{if(!e.isComposing)render();};
 el.addEventListener('compositionend',()=>render());
}
document.addEventListener('keydown',e=>{
 if(e.isComposing||e.altKey||e.metaKey||$('keySheet').open)return;
 if(e.ctrlKey&&e.key.toLowerCase()==='o'){e.preventDefault();load(true);return;}
 if(!scope||loading)return;
 if(e.ctrlKey&&e.key.toLowerCase()==='f'){e.preventDefault();$('text').select();return;}
 if(!['results','ext','text'].includes(e.target.id))return;
 if(e.key==='Escape'){e.preventDefault();$('text').value='';render();$('text').focus();return;}
 if(!items.length)return;
 if(e.key==='Enter'){e.preventDefault();reveal();}
 if(['ArrowDown','ArrowUp'].includes(e.key)){e.preventDefault();select(selected+(e.key==='ArrowDown'?1:-1));}
});
window.focusQuery=()=>{
 if($('keySheet').open)return;
 if(scope&&!loading){$('text').focus();$('text').select();}
 else if(!loading)$('choose').focus();
};
let keyEnabled=false;
async function toggle(on){
 $('keys').disabled=true;
 try{
  keyEnabled=await invoke('shortcut',{on});
  $('keys').setAttribute('aria-pressed',String(keyEnabled));
  $('keys').dataset.label=keyEnabled?'on':'shortcut';
  $('keys').title=tr($('keys').dataset.label);$('keys').setAttribute('aria-label',$('keys').title);
  status(tr(keyEnabled?'on':'off'));
 }catch(e){status(tr(e==='conflict'?'conflict':'error'));}
 finally{$('keys').disabled=false;}
}
$('keys').hidden=!navigator.userAgent.includes('Windows');
$('keys').onclick=()=>{if(keyEnabled)toggle(false);else{$('keySheet').returnValue='';$('keySheet').showModal();}};
$('keySheet').onclose=()=>{if($('keySheet').returnValue==='agree')toggle(true);};
language();render();
