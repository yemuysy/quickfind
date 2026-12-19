const fs=require('node:fs'),assert=require('node:assert/strict'),vm=require('node:vm');
const js=fs.readFileSync('ui/app.js','utf8'),html=fs.readFileSync('ui/index.html','utf8');
const dict=JSON.parse(vm.runInNewContext(js.slice(0,js.indexOf('const $='))+'JSON.stringify(strings);'));
for(const [key,pair] of Object.entries(dict)){
 assert.equal(pair.length,2,key);
 assert.ok(pair.every(v=>v.trim()),key);
 const vars=v=>(v.match(/\{[a-z]+\}/gi)||[]).sort();
 assert.deepEqual(vars(pair[0]),vars(pair[1]),key);
}
for(const [,key] of (html+js).matchAll(/(?:data-(?:t|label)="|tr\(')(\w+)/g))assert.ok(Object.hasOwn(dict,key),key);
console.log(Object.keys(dict).length,'双语文案 / bilingual messages');
