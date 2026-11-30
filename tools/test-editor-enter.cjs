const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '../frontend/renderer.js'), 'utf8');
const handlers = {};
const nodes = {};
let valid = true;
let writes = 0;
let releaseSave;
const form = {
  addEventListener(type, handler) { handlers[type] = handler; },
  reportValidity() { return valid; },
  requestSubmit() { return handlers.submit({ preventDefault() {} }); }
};
const ctx = {
  editingId: 'existing', editorComposing: false, saveBusy: false, imageBusy: false,
  editorImageData: '', editorDraftKey: 'draft', currentView: 'done',
  state: { reminders: [{ id: 'existing', title: '旧标题', status: 'pending' }] },
  $: selector => selector === '#reminderForm' ? form : (nodes[selector] ||= { value: '' }),
  persist: () => { writes++; ctx.saveBusy = true; return new Promise(resolve => { releaseSave = () => { ctx.saveBusy = false; resolve(true); }; }); },
  closeDialog: () => { ctx.closed++; }, closed: 0,
  localStorage: { removeItem() {} },
  setTimeout: fn => fn(), Date
};
nodes['#titleInput'] = { value: '新标题' };
nodes['#noteInput'] = { value: '第一行\n第二行' };
nodes['#dueInput'] = { value: '2099-01-01T12:00' };
nodes['#priorityInput'] = { value: '' };
vm.createContext(ctx);
vm.runInContext(source.slice(source.indexOf('function shouldSubmitEditorOnEnter'), source.indexOf('$("#deleteButton").addEventListener')), ctx);

function key(target, options = {}) {
  let prevented = false;
  handlers.keydown({ key: 'Enter', target, shiftKey: false, isComposing: false, keyCode: 13,
    preventDefault() { prevented = true; }, ...options });
  return prevented;
}
const title = { closest: () => null };
const note = nodes['#noteInput']; note.closest = () => null;

(async () => {
  assert.equal(key(note, { shiftKey: true }), false, 'Shift+Enter keeps textarea newline behavior');
  assert.equal(writes, 0);
  handlers.compositionstart();
  assert.equal(key(title), false, 'IME keeps control of candidate confirmation');
  await form.requestSubmit();
  assert.equal(writes, 0, 'IME candidate Enter does not save');
  handlers.compositionend();
  assert.equal(key(title, { isComposing: true }), false);
  assert.equal(key(title, { keyCode: 229 }), false);
  assert.equal(writes, 0);
  valid = false;
  assert.equal(key(title), true);
  assert.equal(writes, 0, 'failed validation keeps editing');
  assert.equal(ctx.closed, 0);
  valid = true;
  assert.equal(key(title), true);
  assert.equal(writes, 1, 'ordinary Enter saves once');
  key(title);
  assert.equal(writes, 1, 'repeated Enter during save is ignored');
  releaseSave();
  await new Promise(setImmediate);
  assert.equal(ctx.closed, 1);
  assert.equal(ctx.state.reminders[0].title, '新标题');
  console.log('PASS editor Enter, Shift+Enter, IME, validation, repeated Enter');
})().catch(error => { console.error(error); process.exitCode = 1; });
