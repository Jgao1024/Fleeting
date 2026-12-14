import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const port = 9333;
const profile = mkdtempSync(join(tmpdir(), 'liuzhuan-chrome-'));
const chrome = spawn(CHROME, ['--headless=new','--disable-gpu','--no-sandbox','--hide-scrollbars',`--remote-debugging-port=${port}`,`--user-data-dir=${profile}`,'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
async function getPage() {
  for (let i=0;i<50;i++) {
    try { const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); const p = list.find(t=>t.type==='page'); if (p) return p; } catch {}
    await sleep(120);
  }
  throw new Error('no chrome page');
}
const page = await getPage();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise(r => ws.addEventListener('open', r));
let seq = 0; const pending = new Map(); const errors = [];
ws.addEventListener('message', e => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
  if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.text + ' ' + (m.params.exceptionDetails.exception?.description || ''));
});
const send = (method, params={}) => new Promise(res => { const i = ++seq; pending.set(i, res); ws.send(JSON.stringify({id:i, method, params})); });
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false });
const url = `file://${process.cwd()}/html/liuzhuan-prototype.html`;
await send('Page.navigate', { url });
await sleep(900);
async function ev(expression) {
  const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (r.result.exceptionDetails) throw new Error('eval failed: ' + JSON.stringify(r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text));
  return r.result.result.value;
}
const snap = () => ev(`JSON.stringify({
  tab: document.querySelector('.tab.active')?.dataset.tab,
  focus: document.querySelector('.focus-card .task-action')?.textContent,
  focusDeal: document.querySelector('.focus-card .task-deal')?.textContent,
  next: document.querySelector('.focus-card .task-next')?.textContent.replace(/\\s+/g,' ').trim(),
  chip: document.querySelector('.focus-card .time-chip')?.textContent.trim(),
  chipSub: document.querySelector('.focus-card .task-side .due-sub')?.textContent.trim(),
  rows: [...document.querySelectorAll('.row-card .task-action')].map(e=>e.textContent),
  rems: [...document.querySelectorAll('.reminder-row')].map(e=>e.textContent.replace(/\\s+/g,' ').trim()),
  toast: document.querySelector('#actionToast').classList.contains('show') ? document.querySelector('#toastTitle').textContent : null,
  toastSub: document.querySelector('#toastSub').textContent,
  todayCounts: document.querySelector('#todayCounts').textContent.replace(/\\s+/g,' ').trim(),
  brief: document.querySelector('#briefText')?.textContent,
  doneRows: document.querySelectorAll('.done-row').length
})`).then(JSON.parse);
const out = {};
out.initial = await snap();
await ev(`document.querySelector('.focus-card .check.big').click()`); await sleep(60);
out.afterClick = await snap();
await ev(`document.querySelector('#toastUndo').click()`); await sleep(60);
out.afterUndo = await snap();
// reminder click
await ev(`document.querySelector('.reminder-row .check.small').click()`); await sleep(60);
out.afterRemind = await snap();
await ev(`document.querySelector('#toastUndo').click()`); await sleep(60);
// add task via flow
await ev(`document.querySelector('#quickAddBtn').click()`); await sleep(280);
out.addModal = await ev(`JSON.stringify({open: document.querySelector('#addLayer').classList.contains('open'), flowOptions:[...document.querySelectorAll('#addFlowSelect option')].map(o=>o.textContent), first: document.querySelector('.add-first-step')?.textContent.trim()})`).then(JSON.parse);
await ev(`(()=>{const i=document.querySelector('#addTitleInput'); i.value='测试新增客户'; i.dispatchEvent(new Event('input',{bubbles:true})); document.querySelector('#addSubmitBtn').click();})()`); await sleep(100);
out.afterAdd = await snap();
// flow edit: open flow tab, edit annual, rename first step, move down, save
await ev(`document.querySelector('.tab[data-tab="flows"]').click()`); await sleep(60);
await ev(`document.querySelector('[data-edit-flow="annual"]').click()`); await sleep(280);
await ev(`(()=>{const n=document.querySelector('#flowNameInput'); n.value='年度续约流程 v2'; n.dispatchEvent(new Event('input',{bubbles:true})); const name=document.querySelector('.step-edit-row[data-index="0"] .step-name-input'); name.value='首次联系（改）'; name.dispatchEvent(new Event('input',{bubbles:true})); document.querySelector('.step-edit-row[data-index="0"] [data-step-action="down"]').click();})()`); await sleep(80);
out.editorAfterMove = await ev(`JSON.stringify({rows:[...document.querySelectorAll('.step-edit-row .step-name-input')].map(i=>i.value), durs:[...document.querySelectorAll('.step-edit-row .duration-select')].map(s=>s.value)})`).then(JSON.parse);
await ev(`document.querySelector('#flowSaveBtn').click()`); await sleep(120);
out.afterFlowSave = await ev(`JSON.stringify({cards:[...document.querySelectorAll('.flow-card h3')].map(e=>e.textContent.replace(/\\s+/g,' ').trim()), toast: document.querySelector('#toastTitle').textContent, stepCount: document.querySelectorAll('.flow-card').length})`).then(JSON.parse);
// existing task unchanged? create new task via add modal flow (select annual v2)
await ev(`document.querySelector('#quickAddBtn').click()`); await sleep(280);
await ev(`(()=>{const i=document.querySelector('#addTitleInput'); i.value='新流程测试客户'; i.dispatchEvent(new Event('input',{bubbles:true})); const f=document.querySelector('#addFlowSelect'); f.value='annual'; f.dispatchEvent(new Event('change',{bubbles:true})); document.querySelector('#addSubmitBtn').click();})()`); await sleep(100);
out.afterNewFlowTask = await ev(`JSON.stringify([...document.querySelectorAll('.task-card')].map(e=>({deal:e.querySelector('.task-deal')?.textContent, action:e.querySelector('.task-action')?.textContent, next:e.querySelector('.task-next')?.textContent.replace(/\\s+/g,' ').trim()})))`).then(JSON.parse);
// complete all steps of the new task to test archive
out.errors = errors;
console.log(JSON.stringify(out, null, 2));
ws.close(); chrome.kill();
setTimeout(()=>{ try{rmSync(profile,{recursive:true,force:true});}catch{} }, 300);
