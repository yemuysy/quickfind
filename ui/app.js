'use strict';
const strings={
 open:['打开','Open'],copyName:['复制名称','Copy Name'],copyPath:['复制完整路径','Copy Full Path'],
 properties:['属性','Properties'],actions:['结果操作','Result actions'],parent:['打开所在目录','Open Parent'],
 copied:['已复制','Copied'],clipboard:['复制失败，请检查剪贴板权限。','Couldn’t copy. Check clipboard permissions.'],
 changed:['结果已变化，请重新选择。','Results changed. Select an item again.'],
 shellError:['系统未能完成操作，请检查关联程序或快捷方式。','Check the default app or shortcut and try again.'],
 settings:['设置…','Settings…'],settingsTitle:['QuickFind 设置','QuickFind Settings'],done:['完成','Done'],
 saveFailed:['无法保存，已保留原设置。请重试。','Couldn’t save. Your previous setting was kept. Try again.'],
 configError:['后台设置文件无法读取，原文件已保留。请检查文件后重启。','Background preferences couldn’t be read. The file was kept. Check it and restart.'],
 shortcuts:['快捷键','Shortcut'],
 shortcut:['启用 Ctrl + Alt + 空格','Enable Ctrl + Alt + Space'],
 rememberKey:['下次启动时继续启用','Keep enabled on next launch'],
 explain:['运行时按快捷键即可搜索。默认仅本次有效，完全退出后释放。','Press the shortcut to search while QuickFind is running. It lasts for this session unless remembered.'],
 backgroundTitle:['后台与登录','Background and login'],
 background:['关闭窗口后留在托盘','Keep running in the tray on close'],
 login:['登录时启动','Start at login'],
 backgroundHint:['常驻会保留索引并监听所选目录，占用内存。可从托盘暂停更新或完全退出。登录启动需先开启常驻，只恢复已保存的索引。','Background mode keeps the index in memory and watches selected folders. Pause updates or quit from the tray. Login requires background mode and restores only a saved index.'],
 pause:['暂停更新','Pause'],resume:['恢复更新','Resume'],paused:['更新已暂停，结果可能过期','Updates paused. Results may be outdated.'],
 trayFailed:['无法创建托盘图标。关闭窗口将退出，请重试。','Tray unavailable. Closing the window will quit. Try again.'],
 needTray:['请先开启关闭窗口后留在托盘。','Enable background mode first.'],
 disableLogin:['请先关闭登录时启动，再关闭常驻。','Turn off Start at login before disabling background mode.'],
 loginBlocked:['Windows 已禁用此启动项。可在系统设置中更改。','Windows disabled this startup item. Review Startup Apps in Windows Settings.'],
 loginConflict:['启动项指向其他位置，请先核对原安装。','The startup entry points elsewhere. Review the previous installation first.'],
 loginError:['无法读取或更改登录启动项。请检查系统权限后重试。','Unable to read or change login startup. Check system permissions and try again.'],
 backgroundOn:['关闭窗口会保留索引。请从托盘完全退出。','Closing keeps the index active. Quit from the tray to stop.'],
 backgroundOff:['下次关闭窗口时将完全退出。','Closing the window will now quit QuickFind.'],
 removeScope:['移除搜索范围？','Remove Search Scope?'],removeHint:['停止实时更新并清除本机保存的索引。原始文件会保留。下次搜索需要重新建立索引。','Live updates will stop and the saved index will be deleted. Your files will be kept. Build a new index to search again.'],
 removeNow:['移除','Remove'],
 conflict:['快捷键已被占用或系统拒绝注册。','Shortcut unavailable. Another app may be using it.'],on:['Ctrl + Alt + 空格已启用','Ctrl + Alt + Space is on.'],off:['全局快捷键已关闭','Global shortcut is off'],
 drives:['选择磁盘','Choose Drives'],folder:['文件夹','Folders'],dir:['目录','Folder'],
 driveHint:['只索引所选本机固定磁盘上的文件和文件夹名称。跳过隐藏、系统、脱机、链接和无权访问的项目。','Index file and folder names on selected local fixed drives. Hidden, system, offline, linked and inaccessible items are skipped.'],
 cache:['在本机保存索引，下次打开时重新核对','Save the index locally and recheck it on launch'],
 cacheHint:['保存的索引含路径和文件名。移除范围并删除已保存的索引会删除索引。未勾选时，退出即清空。','The index contains paths and filenames. Removing the search scope deletes it. Leave unchecked to discard it on exit.'],
 begin:['建立索引','Build Index'],noDrives:['未找到可用的固定磁盘，请选择文件夹。','No fixed drives available. Choose a folder instead.'],
 rebuild:['旧版索引可能遗漏文件。请重新选择文件夹建立索引。','This older index may omit files. Choose the folder again to rebuild it.'],
 folderIntro:['选择文件夹开始搜索。只索引名称和路径，不读取文件内容。','Choose a folder to search. QuickFind indexes names and paths without reading file contents.'],
 folderScope:['范围不可用。请选择普通文件夹，不支持根目录和符号链接。','Choose a regular folder. Root directories and symbolic links are unsupported.'],
 folderIndex:['索引未完成。请刷新或选择较小的文件夹。','Indexing could not finish. Refresh or choose a smaller folder.'],
 folderRemove:['移除范围并清除本机保存的索引。原文件会保留。下次搜索需要重新建立索引。','Remove the scope and its saved index. Your files will be kept. Build a new index to search again.'],
 manual:['手动刷新索引','Refresh manually'],
 folderKeys:['Enter 打开，Ctrl + Enter 打开所在目录','Enter to open, Ctrl + Enter for parent folder'],
 remove:['清除已保存的索引','Delete Saved Index'],storage:['无法读取或保存索引。可清除已保存的索引并重新选择。','Could not read or save the index. Delete the saved index and choose again.'],
 checking:['正在核对索引','Rechecking index'],saved:['已保存','Saved'],live:['实时更新','Live updates'],watch:['实时更新已暂停，请刷新','Live updates paused. Refresh to retry.'],
 folders:['{n} 个文件夹','{n} folders'],progress:['已读取 {n} 项','{n} items scanned'],limit:['索引已达上限，请缩小范围。','Index limit reached. Choose a smaller scope.'],
 type:['文件类型','File type'],all:['所有类型','All types'],document:['文档','Documents'],picture:['图片','Images'],audio:['音频','Audio'],video:['视频','Video'],archive:['压缩包','Archives'],code:['代码','Code'],app:['程序与快捷方式','Apps & links'],other:['其他','Other'],
 language:['语言','Language'],auto:['跟随系统','System'],choose:['选择文件夹','Choose Folder'],replace:['选文件夹','Folder'],refresh:['刷新索引','Refresh index'],clear:['移除范围并删除已保存的索引','Remove scope and delete the saved index'],stop:['取消','Cancel'],
 intro:['查找文件和文件夹','Find files and folders'],introHint:['选择磁盘或文件夹开始搜索。只读取名称和路径，不读取文件内容。','Choose drives or a folder to search. QuickFind indexes names and paths without reading file contents.'],
  prompt:['搜索名称，或输入 ext:pdf…','Search names or try ext:pdf…'],ext:['扩展名','Extension'],mode:['搜索方式','Search mode'],literal:['文件名','Filename'],pinyin:['全拼','Pinyin'],initials:['首字母','Initials'],
 results:['搜索结果','Search results'],previous:['上一页','Previous page'],next:['下一页','Next page'],show:['在文件夹中显示','Show in Folder'],
 ready:['输入名称开始搜索','Type a name to start'],readyHint:['空格组合关键词。试试 项目 ext:pdf !旧版、type:folder 或 path:工作。','Combine terms with spaces. Try report ext:pdf !draft, type:folder or path:Work.'],
  indexing:['正在读取文件名…','Reading filenames…'],searching:['正在查找…','Searching…'],none:['没有匹配的项目','No matches'],again:['检查拼写、搜索方式和扩展名，或刷新索引。','Check the spelling, mode and extension, or refresh the index.'],
 snapshot:['已索引 {n} 个文件','{n} files indexed'],skipped:['跳过 {n} 项','{n} skipped'],limited:['达到上限，请缩小范围','Limit reached. Choose a smaller folder.'],aliases:['{n} 项读音组合有截断','Reading variants capped for {n} items'],match:['{n} 个结果','{n} matches'],
 tips:['Ctrl + O 选择文件夹','Ctrl + O to choose a folder'],keys:['Enter 打开，Ctrl + Enter 定位','Enter to open, Ctrl + Enter to locate'],empty:['没有可检索的项目','No searchable items'],
 fail:['无法完成操作','Couldn’t complete this action'],scope:['范围不可用，请重新选择本机磁盘或普通文件夹。','This scope is unavailable. Choose a local drive or a regular folder.'],access:['文件夹不可访问，请检查权限或重新选择。','Check folder access or choose another folder.'],
 index:['索引未完成。请选择较小的文件夹，检查是否有仅大小写不同的路径。','Indexing failed. Choose a smaller folder and check for paths differing only by case.'],
 term:['请缩短查询，使用单行输入。','Shorten the query and keep it on one line.'],
 queryEdit:['请检查搜索条件','Check your search'],
 queryQuote:['请补上结束引号，例如 "会议 记录"。','Close the quotation marks, for example "Meeting Notes".'],
 querySyntax:['请填写搜索词，每次最多 32 个条件。排除词要写在 ! 后。','Use up to 32 terms. Put a word after ! to exclude it.'],
 queryType:['请输入类型，例如 type:folder、type:document 或 type:image。','Enter a type such as type:folder, type:document or type:image.'],
 queryExt:['请填写扩展名，例如 ext:pdf 或 ext:pdf;docx。','Enter an extension such as ext:pdf or ext:pdf;docx.'],
 queryPath:['请指定一个已索引的目录，路径含空格时加引号。','Use one indexed folder. Quote paths containing spaces.'],
 queryConflict:['搜索条件与筛选冲突。请修改条件，或按 Esc 清空。','The filters conflict. Edit the query or press Esc to clear.'],gone:['目标已移走或更改，请刷新索引。','This result is unavailable. Refresh the index.'],error:['请重试或选择其他文件夹。','Try again or choose another folder.'],
};
const $=id=>document.getElementById(id),invoke=(name,args)=>window.__TAURI__.core.invoke(name,args);
let lang,scope=null,seq=0,mode='literal',start=0,items=[],total=0,selected=-1,timer,loading=false,pageRequest=0;
let ids=[],folders=[],pending=null,syncTimer,failed=false;
const tr=(k,n)=>strings[k][lang].replace('{n}',n?.toLocaleString(lang?'en':'zh-CN')??'');
for(const k of ['all','folder','document','picture','video','audio','archive','code','app','other']){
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
let currentView;
function view(state,detail){
 if(state==='fail'&&detail?.startsWith('query'))state='queryEdit';
 currentView=[state,detail];
 const show=!loading&&!!scope, has=state==='matches';
 for(const id of ['scope','replace','clear','refresh','tools'])$(id).hidden=!show;
 $('changeDrive').hidden=!show||!isWindows;
 for(const id of ['results','show','open'])$(id).hidden=!has;
 $('text').setAttribute('aria-expanded',String(has));
 $('pages').hidden=!has||total<=40;
 $('empty').hidden=has;
 $('choices').hidden=$('saveBox').hidden=show||loading;
 $('forget').hidden=!failed||loading||show;
 $('stop').hidden=!loading;
 $('count').textContent=state==='none'?tr('match',0):show?tr('snapshot',scope.stats.files):'';
 if(!show){$('folder').textContent='';$('folder').removeAttribute('title');}
 if(show){
   $('folder').textContent=scope.folder.split(isWindows?/[\\/]/:'/').pop()||scope.folder;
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
 $('pause').hidden=!show||!isWindows||scope.checking||(!scope.watching&&!scope.paused);
 $('pause').textContent=tr(scope?.paused?'resume':'pause');
 if(!show){status(loading?'':tr('tips'));return;}
 const s=scope.stats;
 status([scope.checking?tr('checking'):scope.paused?tr('paused'):scope.watching?tr('live'):tr('watch'),scope.saved?tr('saved'):'',s.limited?tr('limited'):'',s.skipped?tr('skipped',s.skipped):'',s.aliases?tr('aliases',s.aliases):'',has?tr('keys'):tr('folders',s.folders||0)].filter(Boolean).join(' · '));
}
function reset(){
 closeMenu(true);$('parent').hidden=true;$('text').removeAttribute('aria-activedescendant');ids=[];folders=[];pageRequest=0;clearTimeout(timer);items=[];total=0;selected=-1;$('results').replaceChildren();$('results').removeAttribute('aria-activedescendant');
}
async function load(pick,options={}){
 clearTimeout(syncTimer);syncTimer=null;
 if(loading)return;
 const n=++seq;loading=true;pending=null;failed=false;reset();view('indexing');
 try{
   const data=await invoke('load',{request:n,pick,remember:scope?.saved??$('saveFolder').checked,...options});
   if(n!==seq)return;
   scope=pending?.generation===n?pending:data;
   if(scope?.lost)throw 'scope';
 }catch(e){
   if(n!==seq)return;
   if(e!=='cancel'){failed=true;scope=null;loading=false;view('fail',strings[e]?e:'error');return;}
 }finally{if(n===seq)loading=false;}
 if(n!==seq)return;
 render();if(scope&&!document.querySelector('dialog[open]'))$('text').focus();
}
window.quickProgress=(gen,files,dirs)=>{
 if(loading&&seq===gen||scope?.generation===gen&&scope.checking){
  const msg=tr('progress',files+dirs);
  if(loading)$('hint').textContent=msg;else status(msg);
 }
};
window.quickLost=gen=>{
 if(loading&&seq===gen){pending={generation:gen,lost:true};return;}
 if(scope?.generation!==gen)return;
 clearTimeout(syncTimer);seq++;scope=null;failed=true;reset();view('fail','scope');
};
window.quickUpdate=data=>{
 if(loading){if(data.generation===seq)pending=data;return;}
 if(data.generation!==scope?.generation)return;
 scope=data;
 // Keep selection and scroll during a live refresh. Never interrupt an in-flight keystroke.
 if(!syncTimer)syncTimer=setTimeout(()=>{
   syncTimer=null;
   // compositionend will search the committed text with the latest scope.
   if(!loading&&!composing&&scope?.generation===data.generation)render(start,true);
 },125);
};
function closeScope(cancel=false){
 failed=cancel;clearTimeout(syncTimer);syncTimer=null;
 const request=++seq;loading=false;scope=null;reset();$('text').value='';$('ext').value='';$('kind').value='all';view('intro','introHint');
 invoke('clear',{request,forget:true,cancel}).catch(()=>{if(seq===request){failed=true;view('fail','storage');}});
 $('choose').focus();
}
const menu=$('actions');
let menuOrigin,menuScroll,actionPending=false,composing=false;
function closeMenu(restore=false){
 if(menu.hidden)return;
 menu.hidden=true;
 if(restore)menuOrigin?.focus({preventScroll:true});
 menuOrigin=null;
}
function actionState(){
 const disabled=selected<0||!ids[selected]||pageRequest!==seq||actionPending;
 $('open').disabled=$('show').disabled=disabled;
}
function selectionTarget(current, delta, length){
 if(length<=0)return -1;
 if(current<0)return delta<0?length-1:0;
 return Math.max(0,Math.min(length-1,current+delta));
}
function select(i){
 if(!items.length)return;
 selected=selectionTarget(selected,i-selected,items.length);
 $('parent').hidden=true;
 const el=$('results');
 [...el.children].forEach((node,k)=>node.setAttribute('aria-selected',k===selected));
 const target='row'+selected;
 el.setAttribute('aria-activedescendant',target);
 $('text').setAttribute('aria-activedescendant',target);
 el.children[selected].scrollIntoView({block:'nearest'});
 actionState();
}
async function perform(action){
 closeMenu(true);
 if(actionPending||composing||selected<0||!ids[selected]||pageRequest!==seq||loading||!scope)return;
 const request=seq,id=ids[selected],generation=scope.generation;
 actionPending=true;actionState();
 $('parent').hidden=true;
 try{
  const value=await invoke('result_action',{request,generation,id,action});
  if(seq!==request||id!==ids[selected])return;
  if(action==='copyPath'||action==='copyName'){
   try{await navigator.clipboard.writeText(value);}
   catch{throw 'clipboard';}
   if(seq===request)status(tr('copied'));
  }
 }catch(e){
  if(request!==seq||id!==ids[selected])return;
  status(tr(strings[e]?e:'shellError'));
  $('parent').hidden=action==='parent'||e==='clipboard';
 }finally{actionPending=false;actionState();}
}
function showMenu(x,y){
 if(selected<0||pageRequest!==seq||actionPending||!ids[selected])return;
 const r=$('results').children[selected].getBoundingClientRect();
 menuOrigin=document.activeElement;menuScroll=$('results').scrollTop;menu.hidden=false;
 menu.style.left=Math.max(6,Math.min(x??(r.left+50),innerWidth-menu.offsetWidth-6))+'px';
 menu.style.top=Math.max(6,Math.min(y??r.bottom,innerHeight-menu.offsetHeight-6))+'px';
 menu.querySelector('button').focus({preventScroll:true});
}
menu.addEventListener('click',e=>{
 const b=e.target.closest('[data-action]');if(b)perform(b.dataset.action);
});
menu.onkeydown=e=>{
 const list=[...menu.querySelectorAll('button')],i=list.indexOf(document.activeElement);
 if(e.key==='Tab'){closeMenu(true);return;}
 if(e.key==='Escape'){e.preventDefault();e.stopPropagation();closeMenu(true);return;}
 const index={Home:0,End:list.length-1,ArrowDown:(i+1)%list.length,ArrowUp:(i+list.length-1)%list.length}[e.key];
 if(index!=null){e.preventDefault();list[index].focus();}
};
document.addEventListener('pointerdown',e=>{if(!menu.contains(e.target))closeMenu();});
window.addEventListener('resize',()=>closeMenu(true));
window.addEventListener('blur',()=>closeMenu());
// PageUp/PageDown can leave a scroll event queued when Shift+F10 opens the menu.
$('results').addEventListener('scroll',e=>{
 if(!menu.hidden&&e.currentTarget.scrollTop!==menuScroll)closeMenu(true);
});
function paint(keep){
 const frag=document.createDocumentFragment();
 items.forEach((path,i)=>{
   const parts=path.split('/'),name=parts.pop(),row=document.createElement('div');
   row.setAttribute('role','option');row.id='row'+i;row.title=path;
   const type=document.createElement('span');type.className='type';type.setAttribute('aria-hidden','true');
   type.textContent=folders[i]?tr('dir'):name.includes('.')?name.split('.').pop().slice(0,5).toUpperCase():'—';
   const wrap=document.createElement('div');
   const location=parts.join(' › ')||$('folder').textContent;
   row.setAttribute('aria-label',[name,folders[i]?tr('dir'):type.textContent,location].join(', '));
   for(const [cls,str] of [['name',name],['dir',location]]){
    const el=document.createElement('div');el.className=cls;el.dir='auto';el.textContent=str;wrap.append(el);
   }
   row.append(type,wrap);
   const pick=()=>{select(i);$('results').focus({preventScroll:true});};
   row.onclick=pick;
   row.ondblclick=e=>{if(e.button===0&&i===selected&&row.isConnected){e.preventDefault();perform('open');}};
   row.oncontextmenu=e=>{e.preventDefault();pick();showMenu(e.clientX,e.clientY);};
   frag.append(row);
 });
 $('results').replaceChildren(frag);
 view('matches');
 const i=keep==null?0:ids.indexOf(keep);
 if(i>=0)select(i);
 else{actionState();status(tr('changed'));}
}

// Compare bounded result pages without serializing paths into temporary JSON
// strings on every live-index refresh. Avoiding those copies keeps resident
// refreshes cheap while preserving exact row and folder comparisons.
function sameList(a,b){
 if(a===b)return true;
 if(!Array.isArray(a)||!Array.isArray(b)||a.length!==b.length)return false;
 for(let i=0;i<a.length;i++)if(a[i]!==b[i])return false;
 return true;
}
function samePage(r){
 return items.length>0&&sameList(ids,r.ids)&&sameList(items,r.rows)&&sameList(folders,r.folders);
}

function render(offset=0,live=false,fromNative=false){
 // A page refresh can finish after compositionstart. Leave the list alone
 // until compositionend requests page one with the newly committed text.
 // 翻页刷新可能在选词中返回。保留当前结果，完成选词后再按新内容查第一页。
 if(composing)return;
 if(!live){clearTimeout(syncTimer);syncTimer=null;}
 if(loading){view('indexing');return;}
 if(!scope){view('intro','introHint');return;}
 const keep=live&&items.length?(ids[selected]??-1):null;
 if(!live)reset();
 const n=++seq;start=offset;actionState();
 const text=$('text').value.trim(),extension=$('ext').value.trim().replace(/^\./,'');
 if(!text&&!extension&&$('kind').value==='all'){invoke('clear',{request:n,forget:false}).catch(()=>{});view(scope.stats.files||scope.stats.folders?'ready':'empty','readyHint');return;}
 if(!live)view('searching');
 const run=async()=>{
   if(n!==seq||composing)return;
   try{
     const r=await invoke('search',{request:n,generation:scope.generation,text,filter:[extension,$("kind").value],start,mode});
     if(n!==seq||composing)return;
     if(!r.rows.length&&offset>0&&live){render();return;}
     if(live&&samePage(r)){
       total=r.total;pageRequest=n;view('matches');actionState();return;
     }
     reset();ids=r.ids;items=r.rows;folders=r.folders;total=r.total;pageRequest=n;
     if(items.length)paint(keep);else view('none','again');
   }catch(e){if(n===seq&&!composing){reset();view('fail',strings[e]?e:'error');}}
 };
 // A native handoff already contains the committed text. Keep regular typing debounced.
 if(live||fromNative)run();else timer=setTimeout(run,18);
}
let preference='auto',returnFocus=null;
try{
 const saved=localStorage.getItem('language');
 if(['auto','en','zh-CN'].includes(saved))preference=saved;
}catch{ /* System language stays available when storage is blocked. */ }
$('language').value=preference;
function notice(k){
 $('prefStatus').dataset.message=k;
 $('prefStatus').textContent=k?tr(k):'';
}
$('language').onchange=()=>{
 const choice=$('language').value;
 try{localStorage.setItem('language',choice);}
 catch{$('language').value=preference;notice('saveFailed');return;}
 preference=choice;language();notice('');if(isWindows)readPreferences();
 const scroll=$('results').scrollTop;
 if(items.length){
  const keep=ids[selected]??-1;
  paint(keep);$('results').scrollTop=scroll;
 }else if(currentView)view(...currentView);
};
window.addEventListener('languagechange',()=>{if(preference==='auto')$('language').onchange();});
function openSettings(){
 if(document.querySelector('dialog[open]'))return;
 closeMenu(true);
 returnFocus=document.activeElement;
 notice('');$('settings').showModal();$('preferenceList').scrollTop=0;if(isWindows)readPreferences();
}
$('settingsButton').onclick=openSettings;
$('settings').onclose=()=>{
 if(returnFocus?.isConnected&&returnFocus.offsetWidth)returnFocus.focus({preventScroll:true});
 else window.focusQuery();
 returnFocus=null;
};
const isWindows=navigator.userAgent.includes('Windows');
let options=null,updating=false,readId=0;
$('winPrefs').hidden=!isWindows;
if(!isWindows){
 $('drive').hidden=true;$('choose').classList.add('primary');
 menu.querySelectorAll('[data-windows-only]').forEach(node=>node.remove());
 // Folder-only hosts open the parent. They cannot select the file in Explorer.
 for(const [key,local] of Object.entries({introHint:'folderIntro',scope:'folderScope',index:'folderIndex',removeHint:'folderRemove',show:'parent',keys:'folderKeys',watch:'manual'}))
   strings[key]=strings[local];
}
const actions={keys:'shortcut',rememberKey:'remember',background:'background',login:'login'};
function displayOptions(){
 const config=options??{};
 for(const [id,action] of Object.entries(actions)){
   const field=$(id);
   field.checked=!!config[action];
   field.disabled=!options||updating;
 }
 $('rememberKey').disabled||=!config.remember&&!config.shortcut;
 $('login').disabled||=!!config.loginError||(!config.login&&(!config.background||config.blocked));
 const reason=config.loginError||(config.blocked?'loginBlocked':config.login?'disableLogin':null);
 $('loginNote').textContent=reason?tr(reason):'';
 if(config.error||config.remember&&!config.shortcut&&!$('prefStatus').textContent)notice(config.error||'conflict');
}
const behavior=(action,on=false)=>invoke('behavior',{action,on,zh:!lang});
async function readPreferences(){
 if(updating||!window.__TAURI__)return;
 const id=++readId;
 try{
  const current=await behavior('read');
  if(id!==readId)return;
  options=current;displayOptions();
 }catch{if(id===readId){options=null;displayOptions();notice('error');}}
}
for(const [id,action] of Object.entries(actions)){
 $(id).onchange=async()=>{
  if(updating||!options){displayOptions();return;}
  const on=$(id).checked;
  ++readId;updating=true;notice('');
  displayOptions();
  try{
   options=await behavior(action,on);
   if(action==='shortcut')notice(on?'on':'off');
   if(action==='background')notice(on?'backgroundOn':'backgroundOff');
  }catch(e){
   try{options=await behavior('read');}catch{/* Keep the last confirmed values. */}
   notice(Object.hasOwn(strings,e)?e:'saveFailed');
  }
  finally{
   updating=false;displayOptions();
   if($('settings').open)$(id).focus();
   else if($('prefStatus').textContent)status($('prefStatus').textContent);
  }
 };
}
$('pause').onclick=async()=>{
 if(scope?.paused){await load(false);return;}
 try{await behavior('pause');}catch{status(tr('error'));}
};
function confirmRemoval(){
 if(document.querySelector('dialog[open]'))return;
 $('removeScope').returnValue='';$('removeScope').showModal();
}
$('removeScope').onclose=()=>{if($('removeScope').returnValue==='remove')closeScope();};

$('choose').onclick=()=>load(true);
$('replace').onclick=()=>load(true,{remember:scope?.saved??false});
$('forget').onclick=confirmRemoval;
const selectedDrives=()=>[...$('options').querySelectorAll(':checked')].map(c=>c.value);
$('options').onchange=()=>{$('begin').disabled=!selectedDrives().length;};
$('drive').onclick=$('changeDrive').onclick=async()=>{
 const n=seq;
 try{
  const all=await invoke('volumes');
  if(loading||n!==seq||$('driveSheet').open)return;
  $('options').replaceChildren();
  for(const path of all){
   const label=document.createElement('label'),input=document.createElement('input');
   input.type='checkbox';input.value=path;input.checked=!!scope?.folder.split(' · ').includes(path);
   label.append(input,document.createTextNode(path));$('options').append(label);
  }
  $('noDrives').hidden=!!all.length;
  $('options').onchange();
  $('remember').checked=scope?.saved??$('saveFolder').checked;
  $('driveSheet').returnValue='';$('driveSheet').showModal();
 }catch{status(tr('error'));}
};
$('driveSheet').onclose=()=>{
 if($('driveSheet').returnValue==='index'&&selectedDrives().length)
  load(false,{disks:selectedDrives(),remember:$('remember').checked});
};
$('refresh').onclick=()=>load(false);
$('stop').onclick=()=>closeScope(true);
$('clear').onclick=confirmRemoval;
$('open').onclick=()=>perform('open');
$('show').onclick=()=>perform('reveal');
$('parent').onclick=()=>perform('parent');
$('previous').onclick=()=>render(Math.max(0,start-40));
$('next').onclick=()=>render(start+40);
for(const b of document.querySelectorAll('[data-mode]'))b.onclick=()=>{
 mode=b.dataset.mode;
 for(const e of b.parentNode.children)e.setAttribute('aria-pressed',e===b);
 render();$('text').focus();
};
for(const el of [$('text'),$('ext')]){
 el.oninput=e=>{if(!composing&&!e.isComposing)render();};
 el.addEventListener('compositionstart',()=>{composing=true;closeMenu();});
 el.addEventListener('compositionend',()=>{composing=false;render();});
}
document.addEventListener('keydown',e=>{
 if(e.isComposing||composing||e.keyCode===229||e.metaKey||document.querySelector('dialog[open]')||!menu.hidden)return;
 if(e.ctrlKey&&!e.altKey&&!e.shiftKey&&e.key===','){e.preventDefault();openSettings();return;}
 if(e.ctrlKey&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==='o'){e.preventDefault();if(!e.repeat)load(true);return;}
 if(!scope||loading)return;
 if(e.ctrlKey&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==='f'){e.preventDefault();$('text').focus();$('text').select();return;}
 if(!['results','text','ext'].includes(e.target.id))return;
 if(e.key==='Escape'&&!e.ctrlKey&&!e.altKey&&!e.shiftKey){
  e.preventDefault();
  if($('text').value||$('ext').value||$('kind').value!=='all'){
   $('text').value='';$('ext').value='';$('kind').value='all';render();$('text').focus();
  }else if(!e.repeat)invoke('close_search').catch(()=>status(tr('error')));
  return;
 }
 if(!items.length||e.target.id==='ext')return;
 if(e.key==='Enter'){
  if(e.altKey&&!isWindows)return;
  e.preventDefault();if(!e.repeat&&!e.shiftKey&&!(e.ctrlKey&&e.altKey))perform(e.ctrlKey?'reveal':e.altKey?'properties':'open');
  return;
 }
 if(e.altKey)return;
 if(e.ctrlKey&&e.shiftKey&&e.key.toLowerCase()==='c'){e.preventDefault();if(!e.repeat)perform('copyPath');return;}
 if(e.ctrlKey)return;
 if(e.key==='ContextMenu'||(e.shiftKey&&e.key==='F10')){e.preventDefault();showMenu();return;}
 if(e.shiftKey)return;
 const step=Math.max(1,Math.floor($('results').clientHeight/$('results').firstElementChild.offsetHeight)-1);
 const d={ArrowDown:1,ArrowUp:-1,PageDown:step,PageUp:-step}[e.key];
 if(d!=null){e.preventDefault();select(selectionTarget(selected,d,items.length));}
});

window.focusQuery=()=>{
 if(document.querySelector('dialog[open]'))return;
 if(scope&&!loading){$('text').focus();$('text').select();}
 else if(!loading)$('choose').focus();
};
window.wakeSearch=(settings,resume,edit)=>{
 if(resume&&scope?.paused)load(false);
 if(edit&&scope&&!loading&&!document.querySelector('dialog[open]')){
   const search=$('text');
   if(search.value!==edit.text){search.value=edit.text;render(0,false,true);}
   search.focus();search.setSelectionRange(edit.start,edit.end);
   if(settings)openSettings();
 }else if(settings)openSettings();else window.focusQuery();
};
window.saveForTray=()=>{
 closeMenu(false);
 const input=$('text');
 const draft={
  text:input.value,kind:$('kind').value,ext:$('ext').value,mode,
  start:input.selectionStart??0,end:input.selectionEnd??input.value.length,
 };
 invoke('preserve',{draft}).catch(()=>{});
};
async function initialize(){
 language();displayOptions();
 if(!window.__TAURI__){render();return;}
 if(!isWindows){await load(false,{restore:true});return;}
 try{
  const data=await invoke('attach',{zh:!lang});
  options=data.options;displayOptions();
  scope=data.scope;seq=data.seq;
  if(scope&&data.last){
    const d=data.last;
    $('text').value=d.text;$('ext').value=d.ext;$('kind').value=d.kind;
    const units=d.text.length;
    const start=Math.max(0,Math.min(Number.isInteger(d.start)?d.start:0,units));
    const end=Math.max(start,Math.min(Number.isInteger(d.end)?d.end:units,units));
    $('text').setSelectionRange(start,end);
    for(const b of document.querySelectorAll('[data-mode]')){
      b.setAttribute('aria-pressed',b.dataset.mode===d.mode);
      if(b.dataset.mode===d.mode)mode=d.mode;
    }
  }
  if(data.first&&!scope)await load(false,{restore:true});else render();
  if(options.error)status(tr(options.error));
 }catch{
  view('fail','error');
 }finally{
  await invoke('ready').catch(()=>{});
 }
}
initialize();
