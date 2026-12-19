(async()=>{
 const sleep=ms=>new Promise(r=>setTimeout(r,ms));
 const wait=async f=>{for(let i=0;i<300;i++){if(f())return;await sleep(12);}throw Error('timeout');};
 let checks=0;
 const check=(test,m)=>{if(!test)throw Error(m);checks++};
 const enter=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new Event('input'));};
 const chooseMode=m=>document.querySelector('[data-mode="'+m+'"]').click();
 const assertView=()=>{
    check(document.documentElement.scrollWidth<=innerWidth,'layout');
    check($('tools').scrollWidth<=$('tools').clientWidth,'toolbar');
    check(document.querySelector('footer').scrollWidth<=innerWidth,'footer');
    check(document.querySelector('header').scrollWidth<=innerWidth,'header');
 };
 try{
  await wait(()=>!loading);
  check($('choose').offsetWidth>0,'empty');
  const latencies=[];
  for(const l of ['zh-CN','en']){
   $('language').value=l;$('language').onchange();
   check(localStorage.getItem('language')===l&&document.documentElement.lang===l,'language');
   $('drive').click();await wait(()=>$('driveSheet').open);
   check($('begin').disabled&&selectedDrives().length===0,'drives require consent');
   check($('driveSheet').scrollWidth<=$('driveSheet').clientWidth,'drive dialog');
   const choices=$('options').querySelectorAll('input');
   if(choices.length){choices[0].click();check(!$('begin').disabled,'drive selection');}
   $('driveSheet').close('cancel');await sleep(35);
   check(!scope&&!loading,'cancel drive');
   $('saveFolder').checked=l==='en';
   $('choose').click();await wait(()=>scope&&!loading);
   check(scope.stats.files===1000,'count');
   check(scope.watching&&scope.saved===(l==='en'),'monitor and storage');
   if(scope.saved){
     await load(false,{restore:true});
     await wait(()=>scope&&!scope.checking&&!loading);
     check(scope.watching&&scope.stats.files===1000,'restored');
   }
   $('kind').value='folder';$('kind').onchange();await wait(()=>items.length);
   check(total===scope.stats.folders&&folders.every(Boolean),'folders');
   assertView();
   $('keys').click();check($('keySheet').open,'confirm before hotkey');$('keySheet').close('cancel');
   check($('keys').getAttribute('aria-pressed')==='false','shortcut disabled');
   $('text').value='';$('kind').value='document';$('kind').onchange();await wait(()=>items.length);
   check(total>=3,'type only');assertView();
   $('kind').value='picture';$('kind').onchange();enter('text','项目计划');
   await wait(()=>$('headline').textContent===tr('none'));
   $('kind').value='all';$('kind').onchange();
   for(const [m,q] of [['literal','项目计划'],['pinyin','xiangmujihua'],['initials','xmjh']]){
      chooseMode(m);enter('text',q);
      await wait(()=>items.length);
      check(items.length===1&&items[0].endsWith('/工作/项目计划.pdf'),'matching '+m);
      assertView();
   }
   chooseMode('literal');$('text').value='Meeting Notes';
   $('text').dispatchEvent(new CompositionEvent('compositionend'));
   await wait(()=>items.length===3);
   enter('ext','.txt');await wait(()=>items.length===2);
   $('text').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
   check(selected===1,'keyboard');
   enter('ext','');enter('text','0');await wait(()=>items.length===40);
   $('next').click();await wait(()=>items.length>0&&start===40);
   assertView();
   $('previous').click();await wait(()=>items.length>0&&start===0);
   for(let k=0;k<30;k++)enter('text','file-'+k);
   enter('text','项目计划');await wait(()=>items.length);check(items[0].endsWith('/工作/项目计划.pdf'),'stale');
   enter('text','a/b');await wait(()=>$('hint').textContent===tr('term'));
   enter('text','absent948732');await wait(()=>$('headline').textContent===tr('none'));
   if(l==='en'){
    chooseMode('literal');
    for(let count=0;count<100;count++){
     const t0=performance.now();
     enter('text',count%2?'Meeting Notes':'项目计划');
     while(!items.length)await sleep(2);
     check(total===(count%2?3:1),'latency');
     const h=$('results').firstElementChild.getBoundingClientRect().height;
     check(h>0,'layout height');
     latencies.push(performance.now()-t0);
    }
   }
   $('kind').value='all';chooseMode('literal');enter('text','qf-live-');
   await wait(()=>$('headline').textContent===tr('none'));
   for(const [step,name] of [[0,'qf-live-test.txt'],[1,'qf-live-new.md'],[2,null]]){
     await invoke('mutate',{step});
     await wait(()=>name?items.length===1&&items[0].endsWith('/'+name):!items.length&&$('headline').textContent===tr('none'));
     check(scope.stats.files===(name?1001:1000),'live count '+step);
   }
   $('refresh').click();await wait(()=>scope&&!loading);check(scope.stats.files===1000,'reload');
   $('clear').click();await wait(()=>!scope);check(!items.length&&$('results').hidden,'forget');check(!$('folder').title&&!$('folder').textContent,'forget path');
   await sleep(55);await load(false,{restore:true});check(!scope&&!failed,'cache removed');
  }
  await invoke('complete',{report:{ok:true,latencies,width:innerWidth,height:innerHeight,checks,dark:matchMedia('(prefers-color-scheme: dark)').matches}});
 }catch(e){await invoke('complete',{report:{ok:false,checks,error:String(e)+String(e.stack)+String(loading)+String(scope?.watching)+String(scope?.stats?.files)+String(total),height:innerHeight,width:innerWidth}});}
})();
