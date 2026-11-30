'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),crypto=require('node:crypto');
const root=path.resolve(__dirname,'..');let count=0;
function check(name,fn){return Promise.resolve().then(fn).then(()=>{count++;console.log('PASS '+name);});}
(async()=>{
 await check('embedded detail preserves ID, skips native resize, and closes only after successful action',async()=>{
  const calls=[],messages=[];let reject=false;const parent={postMessage:(...args)=>messages.push(args)};
  const location={search:'?item=fixture%2Fa&panel=snooze',origin:'http://tauri.localhost'};
  const window={parent,location,addEventListener(){},__TAURI__:{core:{invoke:(name,args)=>{calls.push([name,args]);return reject?Promise.reject(Error('disk failed')):Promise.resolve({ok:true});}},event:{listen:()=>Promise.resolve(()=>{})}}};
  parent.__TAURI__=window.__TAURI__;
  const ctx={window,location,URLSearchParams,Set};vm.runInNewContext(fs.readFileSync(path.join(root,'frontend/tauri-bridge.js'),'utf8'),ctx);
  await window.jishi.getPopupReminder();assert.equal(calls[0][1].id,'fixture/a');
  await window.jishi.resizePopup(999);assert.equal(calls.length,1);
  await window.jishi.closePopup();assert.equal(messages.length,1);assert.equal(calls.length,1);
  reject=true;await assert.rejects(()=>window.jishi.snoozeReminder('fixture/a','2099-01-01T00:00:00Z'));assert.equal(messages.length,1);
  reject=false;await window.jishi.completeReminder('fixture/a');assert.equal(messages.length,2);assert.equal(calls.at(-1)[0],'popup_complete');
 });
 await check('single actions restore header and preview disabled states after success and failure',async()=>{
  const source=fs.readFileSync(path.join(root,'frontend/single.js'),'utf8');const chunk=source.slice(source.indexOf('  async function run(action)'),source.indexOf('  async function saveOrder('));
  const controls=[{disabled:false,isConnected:true},{disabled:true,isConnected:true}],errors=[];
  const ctx={busy:false,drag:null,pendingRefresh:false,document:{querySelectorAll:()=>controls},fail:value=>errors.push(value),refresh:async()=>{assert.equal(controls[0].disabled,false);assert.equal(controls[1].disabled,true);}};
  vm.createContext(ctx);vm.runInContext(chunk,ctx);
  await ctx.run(async()=>{assert(controls.every(el=>el.disabled));});assert.equal(ctx.busy,false);
  await ctx.run(async()=>{throw Error('disk failed');});assert.equal(ctx.busy,false);assert(errors.includes('操作未保存，请重试。'));
 });
 await check('normal popup keeps original native close and resize IPC',async()=>{
  const calls=[];const window={location:{search:''},addEventListener(){},__TAURI__:{core:{invoke:(...args)=>{calls.push(args);return Promise.resolve();}},event:{listen:()=>Promise.resolve(()=>{})}}};window.parent=window;
  vm.runInNewContext(fs.readFileSync(path.join(root,'frontend/tauri-bridge.js'),'utf8'),{window,Set});
  await window.jishi.closePopup();await window.jishi.resizePopup(300);assert.equal(calls[0][0],'popup_close');assert.equal(calls[1][0],'popup_resize');
 });
 await check('BUG-013 measurement and native resize remain exactly unchanged from main baseline',()=>{
  const region=(text,start,end)=>text.slice(text.indexOf(start),text.indexOf(end,text.indexOf(start)));
  const hash=value=>crypto.createHash('sha256').update(value).digest('hex');
  // Baseline 93977a2: this feature must not change the BUG-013 measurement paths.
  const newJS=fs.readFileSync(path.join(root,'frontend/popup.js'),'utf8').replace(/\r\n/g,'\n');
  assert.equal(hash(region(newJS,'let fitFrame','function show(')),'b68691e69d9e11a1072dab0a8f3e57be2f932e82fee70482464f0702ec16dcb7');
  const newRust=fs.readFileSync(path.join(root,'src-tauri/src/lib.rs'),'utf8').replace(/\r\n/g,'\n');
  assert.equal(hash(region(newRust,'fn popup_resize(','#[tauri::command]\nfn popup_raise')),'2e6c4a6b5c88005e742bc3021a6682e31d04cc6436e7b42e65ed1a90441b77b9');
 });
 await check('single page assets exist, IDs unique, content uses text nodes and drag has cancellation',()=>{
  const html=fs.readFileSync(path.join(root,'frontend/single.html'),'utf8');const ids=[...html.matchAll(/\bid="([^"]+)"/g)].map(x=>x[1]);assert.equal(ids.length,new Set(ids).size);
  for(const match of html.matchAll(/(?:src|href)="([^"#]+\.(?:js|css))"/g))assert(fs.existsSync(path.join(root,'frontend',match[1])));
  const js=fs.readFileSync(path.join(root,'frontend/single.js'),'utf8');assert(!js.includes('innerHTML'));assert(js.includes('pointercancel'));assert(js.includes('lostpointercapture'));assert(js.includes('cancelAnimationFrame'));
  const cap=JSON.parse(fs.readFileSync(path.join(root,'src-tauri/capabilities/default.json'),'utf8'));assert(cap.windows.includes('single-reminders'));
 });
 console.log(count+' single-window checks passed; simulated IPC/static guards do not establish native drag or DPI correctness.');
})().catch(error=>{console.error(error);process.exitCode=1;});
