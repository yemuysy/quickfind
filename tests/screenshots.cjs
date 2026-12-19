// Render only synthetic result rows. No system integration or user index.
const {spawnSync}=require('node:child_process');
const fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {pathToFileURL}=require('node:url');
const browser=process.argv[2];
if(!browser)throw Error('请指定 Chrome 路径 / Supply the path to Chrome');
const root=fs.mkdtempSync(path.join(os.tmpdir(),'quickfind-screens-'));
const src=path.resolve('ui');
const out=path.resolve('docs/screenshots');
fs.mkdirSync(out,{recursive:true});
for(const language of ['zh-CN','en'])for(const settings of [false,true]){
 const id=(settings?'settings-':'')+language;
 const zh=language==='zh-CN';
 const dir=path.join(root,id);
 fs.cpSync(src,dir,{recursive:true});
 const file=path.join(dir,'index.html');
 const rows=zh?['品牌设计/春季发布会/发布会流程.pdf','产品/开发计划/发布前检查表.xlsx','产品/设计文稿/发布说明.md','设计/图标/发布样式指南.pdf','摄影/发布会/发布会分镜.docx','运营/春季/新品发布日历.xlsx','运营/春季/新品发布海报文案.docx']:['Brand/Studio/Launch brief.pdf','Community/Launch checklist.md','Design/Launch day signage.pdf','Design/Presentations/Launch deck.pptx','Marketing/Spring/Launch schedule.xlsx','Product/Launch notes.md','Studio/Launch storyboard.pdf'];
 const data={rows,language,query:zh?'发布':'launch',folder:zh?'工作资料':'Workspace'};
 const script='const demo='+JSON.stringify(data)+';\n'+
  "options={};displayOptions();$('language').value=demo.language;language();scope={folder:demo.folder,watching:true,saved:true,stats:{files:1000,folders:120}};"+
  "$('kind').value='document';$('text').value=demo.query;items=demo.rows;ids=items.map((_,i)=>i+1);total=items.length;paint();"+(settings?'openSettings();':'');
 fs.writeFileSync(path.join(dir,'example.js'),script);
 fs.writeFileSync(file,fs.readFileSync(file,'utf8').replace('</head>','<script defer src="example.js"></script></head>'));
 const dst=path.join(out,id+'.png');
 const args=['--headless=new','--disable-gpu','--disable-background-networking','--disable-extensions','--no-first-run','--disable-sync','--hide-scrollbars','--user-data-dir='+path.join(root,'profile-'+id),'--window-size=870,675','--force-device-scale-factor=1','--virtual-time-budget=900','--screenshot='+dst];
 if(!zh)args.push('--force-dark-mode');
 const child=spawnSync(browser,[...args,pathToFileURL(file).href],{windowsHide:true,timeout:20000});
 if(child.status!==0||!fs.existsSync(dst))throw Error(language);
 console.log(id,fs.statSync(dst).size);
}
