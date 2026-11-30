(() => {
  const $ = id => document.getElementById(id);
  let items = [], settings = {}, busy = false, drag = null, revision = 0, pendingRefresh = false;
  let opener = null, selectedId = null;
  const previewTimers = new Map();
  function fail(message) { $('singleError').textContent = message; $('singleError').hidden = !message; }
  function node(tag, text, className) { const el = document.createElement(tag); if (text != null) el.textContent = text; if (className) el.className = className; return el; }
  function button(text, action, className) { const el = node('button',text,className); el.type='button';el.addEventListener('click',action);return el; }
  function announce(text) { $('singleStatus').textContent = text; }
  function render(focusId) {
    const list=$('singleList'); list.replaceChildren();
    $('singleCount').textContent = `${items.length} 条`;
    $('singleCollapse').textContent=`全部收起 · ${settings.collapseMinutes || 10} 分钟`;
    if (!items.length) { list.append(node('p','当前没有需要处理的提醒')); return; }
    for (const item of items) {
      const row=node('article');row.dataset.id=item.id;row.setAttribute('role','listitem');
      const grip=button('⠿',()=>{},'grip');grip.setAttribute('aria-label',`移动提醒：${item.title}；Alt 加上下方向键排序`);grip.title='拖动排序，或 Alt＋↑ / ↓';
      grip.addEventListener('pointerdown',event=>beginDrag(event,item.id));
      grip.addEventListener('keydown',event=>{if(event.altKey && ['ArrowUp','ArrowDown'].includes(event.key)){event.preventDefault();const from=items.findIndex(value=>value.id===item.id);saveOrder(from,Math.max(0,Math.min(items.length-1,from+(event.key==='ArrowUp'?-1:1))));}});
      row.append(grip);const body=node('div');
      const level={urgent:'紧急',medium:'中等',normal:'一般'}[item.priority];
      if(level && settings.priorityEnabled!==false)body.append(node('span',level,`priority ${item.priority}`));
      body.append(node('h2',item.title));
      const time=node('time',new Date(item.dueAt).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'}));time.dateTime=item.dueAt;body.append(time);
      if(item.note)body.append(node('p',item.note,'note'));
      if(/^data:image\/(png|jpeg|webp);base64,/.test(item.imageData||'')){
        const image=button('',()=>{opener=document.activeElement;$('largeImage').src=item.imageData;$('imageDialog').showModal();},'image-button');image.setAttribute('aria-label','查看提醒图片大图');const img=node('img');img.src=item.imageData;img.alt='提醒附图';image.append(img);body.append(image);
      }
      const actions=node('div',null,'row-actions');
      actions.append(button('✓ 完成',()=>run(()=>window.jishi.completeReminder(item.id)),'primary'),button('推迟',()=>openDetail(item.id,'snooze')),button('修改',()=>openDetail(item.id,'edit')));
      if(item.id.startsWith('__preview__')){
        actions.querySelectorAll('button').forEach(el=>el.disabled=true);
        body.append(node('p','外观预览，将自动关闭','hint'));
        if(!previewTimers.has(item.id))previewTimers.set(item.id,setTimeout(()=>window.jishi.removePreview(item.id).catch(()=>fail('预览未能关闭，请重试。')),(settings.previewSeconds||5)*1000));
      }
      body.append(actions);row.append(body);list.append(row);
    }
    if(focusId){const row=[...list.children].find(el=>el.dataset.id===focusId);row?.querySelector('.grip')?.focus({preventScroll:true});row?.scrollIntoView({block:'nearest'});}
  }
  async function refresh() {
    if(busy || drag){pendingRefresh=true;return;}
    const current=++revision;
    try{
      const [next,state]=await Promise.all([window.jishi.getSingleReminders(),window.jishi.loadState()]);
      if(current!==revision)return;
      items=next;settings=state.settings;
      const fonts={system:'var(--md-font)',yahei:'"Microsoft YaHei",sans-serif',pingfang:'"PingFang SC","Microsoft YaHei",sans-serif',simsun:'SimSun,serif'};
      document.body.style.fontFamily=fonts[settings.popupFont]||fonts.system;
      document.documentElement.style.setProperty('--single-text-scale',String([.85,.93,1,1.12,1.25][Math.max(0,Math.min(4,(settings.textSize||3)-1))]));
      const focusId=document.activeElement?.closest('article')?.dataset.id;
      render(focusId);
      if(selectedId && !items.some(item=>item.id===selectedId))closeDetail();
    }catch(_){fail('读取提醒失败，请点击重试。');$('singleStatus').replaceChildren(button('重试',refresh));}
  }
  async function run(action) {
    if(busy || drag)return;busy=true;fail('');
    const controls=[...document.querySelectorAll('#singleMain button')].map(el=>[el,el.disabled]);
    controls.forEach(([el])=>el.disabled=true);
    try{await action();}catch(_){fail('操作未保存，请重试。');}
    finally{controls.forEach(([el,disabled])=>{if(el.isConnected)el.disabled=disabled;});busy=false;pendingRefresh=false;await refresh();}
  }
  async function saveOrder(from,to){
    if(from===to || from<0 || to<0)return;
    const id=items[from].id,ids=items.map(item=>item.id);ids.splice(to,0,ids.splice(from,1)[0]);
    await run(async()=>{await window.jishi.reorderSingle(ids);announce(`已移到第 ${to+1} 项`);});
    render(id);
  }
  function openDetail(id,panel){
    if(busy || drag)return;opener=document.activeElement;selectedId=id;
    $('detailFrame').src=`popup.html?item=${encodeURIComponent(id)}&panel=${panel}`;
    $('singleMain').inert=true;$('singleMain').hidden=true;$('detail').hidden=false;$('detailBack').focus();
  }
  function closeDetail(){selectedId=null;$('detail').hidden=true;$('detailFrame').removeAttribute('src');$('singleMain').hidden=false;$('singleMain').inert=false;if(opener?.isConnected)opener.focus();else $('singleList').focus();}
  $('detailBack').addEventListener('click',closeDetail);
  window.addEventListener('message',event=>{if(event.origin===location.origin && event.source===$('detailFrame').contentWindow && event.data?.type==='jishi-detail-close')closeDetail();});
  $('singleClose').addEventListener('click',()=>run(()=>window.jishi.closePopup()));
  $('singleCollapse').addEventListener('click',()=>run(()=>window.jishi.collapseAllPopups()));
  $('imageClose').addEventListener('click',()=>$('imageDialog').close());
  $('imageDialog').addEventListener('close',()=>{ $('largeImage').removeAttribute('src');if(opener?.isConnected)opener.focus(); });
  document.addEventListener('keydown',event=>{if(event.key==='Escape' && selectedId){event.preventDefault();closeDetail();}});
  function beginDrag(event,id){
    if(busy || event.button!==0 || items.length<2)return;
    event.preventDefault();const handle=event.currentTarget,list=$('singleList');
    drag={id,from:items.findIndex(item=>item.id===id),to:0,y:event.clientY,frame:0};drag.to=drag.from;
    handle.setPointerCapture(event.pointerId);handle.closest('article').classList.add('dragging');
    function update(){
      if(!drag)return;
      const rows=[...list.querySelectorAll('article')].filter(el=>el.dataset.id!==id);
      rows.forEach(el=>el.classList.remove('insert-before','insert-after'));
      const before=rows.find(el=>{const r=el.getBoundingClientRect();return drag.y<r.top+r.height/2;});
      drag.to=before?rows.indexOf(before):rows.length;
      (before || rows.at(-1))?.classList.add(before?'insert-before':'insert-after');
    }
    const move=next=>{drag.y=next.clientY;update();};
    function tick(){if(!drag)return;const rect=list.getBoundingClientRect();if(drag.y<rect.top+40)list.scrollTop-=10;else if(drag.y>rect.bottom-40)list.scrollTop+=10;update();drag.frame=requestAnimationFrame(tick);}
    function finish(next){if(!drag)return;const saved=drag;drag=null;cancelAnimationFrame(saved.frame);handle.removeEventListener('pointermove',move);handle.removeEventListener('pointerup',finish);handle.removeEventListener('pointercancel',cancel);handle.removeEventListener('lostpointercapture',cancel);if(handle.hasPointerCapture(event.pointerId))handle.releasePointerCapture(event.pointerId);render(id);if(next?.type!=='pointercancel')saveOrder(saved.from,saved.to);if(pendingRefresh){pendingRefresh=false;refresh();}}
    const cancel=()=>finish({type:'pointercancel'});
    handle.addEventListener('pointermove',move);handle.addEventListener('pointerup',finish);handle.addEventListener('pointercancel',cancel);handle.addEventListener('lostpointercapture',cancel);drag.frame=requestAnimationFrame(tick);update();
  }
  (async()=>{
    const results=await Promise.allSettled([window.jishi.onSingleChanged(refresh),window.jishi.onStateChanged(refresh)]);
    if(results.some(item=>item.status==='rejected'))fail('提醒更新监听失败，请重新打开集中提醒窗口。');
    await refresh();
  })();
})();
