// Offline Chromium regression. Tauri and the clipboard are replaced before
// loading the frontend. Nothing can invoke the native app or a shell action.
const {chromium}=require(process.env.QUICKFIND_PLAYWRIGHT||'playwright')
const path=require('node:path'),assert=require('node:assert/strict'),{pathToFileURL}=require('node:url')
const url=pathToFileURL(path.join(__dirname,'../ui/index.html')).href
const sets={}
for(const [text,total,folder] of [
 ['type:document ext:pdf;docx !旧版',30000,false],['"Meeting Notes" !旧版 ext:pdf',2143,false],
 ['xmjh ext:pdf !旧版',2143,false],['path:current type:folder',666,true]
]){
 const rows=Array.from({length:40},(_,i)=>'D:/Lab/'+(folder?'Folder ':'项目计划 ')+i+(folder?'':'.pdf'))
 sets[text]={total,rows,folders:rows.map(()=>folder),ids:rows.map((_,i)=>i+1)}
}
function mock(data){
 window.queries=[]
 window.audit={actions:[],writes:[],pickers:0,closed:0}
 Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>audit.writes.push(text)}})
 Object.defineProperty(navigator,'userAgent',{value:'Windows QuickFind test'})
 window.__TAURI__={core:{invoke:async(op,args)=>{
  if(op==='attach')return {scope:{folder:'D:/Lab',watching:false,generation:1,stats:{files:99000,folders:1000}},seq:1,options:{},first:false,last:null}
  if(op==='ready'||op==='clear')return
  if(op==='behavior'&&args.action==='read')return {}
  if(op==='close_search'){audit.closed++;return}
  if(op==='load'&&args.pick){audit.pickers++;throw 'cancel'}
  if(op==='result_action'){
   audit.actions.push({action:args.action,id:args.id})
   return 'D:/Lab/项目计划 '+(args.id-1)+'.pdf'
  }
  if(op!=='search')throw Error(op+' was not allowed')
  queries.push(args)
  if(args.text==='"Meeting Notes'){await new Promise(r=>setTimeout(r,90));throw 'queryQuote'}
  if(args.text==='type:unknown')throw 'queryType'
  if(args.text==='folder: ext:pdf')throw 'queryConflict'
  if(args.text==='ext:')throw 'queryExt'
  if(args.text==='path:..')throw 'queryPath'
  if(args.text==='!')throw 'querySyntax'
  return data[args.text]||{rows:[],folders:[],ids:[],total:0}
 }}}
}
async function test(){
 const results=[]
 const browser=await chromium.launch({executablePath:process.env.QUICKFIND_CHROMIUM,headless:true,args:['--disable-background-networking','--disable-sync']})
 try{
 for(const locale of ['zh-CN','en'])for(const [width,height,colorScheme] of [[570,410,'light'],[1000,720,'dark']]){
  const ctx=await browser.newContext({locale,colorScheme,reducedMotion:'reduce',offline:true,viewport:{width,height}})
  const p=await ctx.newPage()
  p.setDefaultTimeout(3000)
  await p.route(/^https?:/,r=>r.abort())
  const errors=[]
  p.on('pageerror',e=>errors.push(String(e)))
  await p.addInitScript(mock,sets)
  await p.goto(url)
  await p.waitForSelector('#text')
  const field=p.locator('#text')
  const press=key=>p.keyboard.press(key)
  const audit=()=>p.evaluate(()=>window.audit)
  await p.waitForFunction(()=>currentView?.[0]==='ready')
  const bounds=async()=>assert.deepEqual(await p.evaluate(()=>Array.from(document.querySelectorAll('body,header,#tools,#bar,footer,#empty,#hint')).filter(x=>x.clientWidth&&x.scrollWidth>x.clientWidth+1).map(x=>x.id||x.tagName)),[])
  await bounds()
  const prompt=await p.locator('#hint').innerText()
  assert(prompt.includes('ext:pdf'))
  for(const [text,key]of [['type:unknown','queryType'],['ext:','queryExt'],['"Meeting Notes','queryQuote'],['folder: ext:pdf','queryConflict'],['path:..','queryPath'],['!','querySyntax']]){
    await field.fill(text)
    await p.waitForFunction(k=>currentView[1]===k,key)
    assert.equal(await field.inputValue(),text)
    assert.equal(await p.evaluate(()=>document.activeElement.id),'text')
    assert.equal(await p.evaluate(()=>document.documentElement.lang),locale)
    await bounds()
  }
  await press('Control+Enter')
  assert.deepEqual((await audit()).actions,[])
  await field.fill('"Meeting Notes')
  await p.waitForFunction(()=>queries.at(-1).text==='"Meeting Notes')
  await field.fill('"Meeting Notes" !旧版 ext:pdf')
  await p.waitForFunction(()=>items.length===40&&total===2143)
  await p.waitForTimeout(105)
  assert.equal(await p.evaluate(()=>currentView[0]),'matches')
  await bounds()
  await press('ArrowDown')
  assert.equal(await p.evaluate(()=>selected),1)
  await press('Control+ArrowDown')
  assert.equal(await p.evaluate(()=>selected),1)
  // Holding a key must not launch more actions or open another picker.
  await p.evaluate(()=>{
   for(const init of [{key:'Enter'},{key:'Enter',ctrlKey:true},{key:'o',ctrlKey:true},{key:'c',ctrlKey:true,shiftKey:true}])
    $('text').dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,repeat:true,...init}))
  })
  assert.equal((await audit()).pickers,0)
  assert.deepEqual((await audit()).actions,[])
  await press('Control+Enter')
  await press('Alt+Enter')
  await press('Enter')
  await press('Control+Shift+C')
  assert.deepEqual((await audit()).actions,['reveal','properties','open','copyPath'].map(action=>({action,id:2})))
  assert.deepEqual((await audit()).writes,['D:/Lab/项目计划 1.pdf'])
  await press('PageDown')
  assert.ok(await p.evaluate(()=>selected>1))
  await press('PageUp')
  assert.equal(await p.evaluate(()=>selected),1)
  await press('Shift+F10')
  // A queued scroll event from the selection must not dismiss a menu
  // opened at that same viewport. A real change must still dismiss it.
  assert.ok(await p.evaluate(()=>{
   $('results').dispatchEvent(new Event('scroll'))
   return !menu.hidden
  }))
  await p.waitForSelector('#actions')
  await press('Escape')
  await p.waitForSelector('#actions',{state:'hidden'})
  await press('Shift+F10')
  await p.waitForSelector('#actions')
  await p.evaluate(()=>{$('results').scrollTop+=50})
  await p.waitForFunction(()=>menu.hidden&&document.activeElement.id==='text')
  await press('Control+,')
  await p.waitForSelector('#settings[open]')
  await press('Escape')
  await p.waitForFunction(()=>document.activeElement.id==='text'&&selected===1)
  await p.locator('#ext').focus()
  await press('Control+f')
  assert.ok(await field.evaluate(el=>el===document.activeElement&&el.selectionStart===0&&el.selectionEnd===el.value.length))
  await field.fill('absent')
  await press('Enter')
  await p.waitForFunction(()=>currentView[0]==='none')
  assert.ok(await p.evaluate(()=>!items.length&&!ids.length&&!folders.length&&selected===-1&&$('open').hidden&&$('show').hidden&&$('count').textContent===tr('match',0)))
  for(const key of ['Enter','Control+Enter','Alt+Enter','Control+Shift+C'])await press(key)
  assert.equal((await audit()).actions.length,4)
  await p.locator('#ext').fill('pdf')
  await press('Escape')
  assert.equal(await p.locator('#ext').inputValue(),'')
  assert.equal(await field.inputValue(),'')
  await press('Control+o')
  await p.waitForFunction(()=>window.audit.pickers===1&&currentView[0]==='ready')
  await p.evaluate(()=>{
    const t=document.getElementById('text')
    t.dispatchEvent(new CompositionEvent('compositionstart'))
    t.value='项目'
    t.dispatchEvent(new InputEvent('input',{isComposing:true}))
  })
  await press('Control+Enter')
  assert.equal((await audit()).actions.length,4)
  const calls=await p.evaluate(()=>queries.length)
  await p.waitForTimeout(45)
  assert.equal(await p.evaluate(()=>queries.length),calls)
  await p.evaluate(()=>{
   const t=document.getElementById('text')
   t.value='type:document ext:pdf;docx !旧版'
   t.dispatchEvent(new CompositionEvent('compositionend'))
  })
  await p.waitForFunction(()=>items.length===40&&total===30000)
  await p.locator('[data-mode=initials]').click()
  await field.fill('xmjh ext:pdf !旧版')
  await p.waitForFunction(()=>total===2143&&queries.at(-1).mode==='initials')
  await field.fill('path:current type:folder')
  await p.waitForFunction(()=>total===666&&folders.every(Boolean))
  await bounds()
  await p.keyboard.press('Escape')
  await p.waitForFunction(()=>currentView[0]==='ready')
  await press('Escape')
  await p.waitForFunction(()=>window.audit.closed===1)
  await press('Control+,')
  const alternate=locale==='zh-CN'?'en':'zh-CN'
  await p.locator('#language').selectOption(alternate)
  await p.reload()
  await p.waitForFunction(l=>document.documentElement.lang===l&&currentView?.[0]==='ready',alternate)
  await bounds()
  assert.deepEqual(errors,[])
  results.push({locale,width,height,colorScheme,hint:prompt,syntaxErrorCases:6,pageErrors:errors.length,retainedInput:true,lateResponseIgnored:true,simulatedIME:true,correctFolders:true,overflow:false,emptyActionsBlocked:true,queuedScrollIgnored:true,shortcuts:true,languagePersisted:true})
  await ctx.close()
 }
 console.log(JSON.stringify({chromium:browser.version(),results},null,2))
 }finally{await browser.close()}
}
test().catch(e=>{console.error(e);process.exitCode=1})
