// 用真实等待 + CDP 截图，避免 --virtual-time-budget 下 CSS 过渡尚未结束造成的截图残影
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = resolve(root, 'exports');
mkdirSync(outDir, { recursive: true });

const CHROME = process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const port = 9334;
const profile = mkdtempSync(join(tmpdir(), 'liuzhuan-export-'));
const chrome = spawn(CHROME, [
  '--headless=new', '--disable-gpu', '--no-sandbox', '--hide-scrollbars',
  '--force-color-profile=srgb', '--font-render-hinting=none',
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, 'about:blank',
], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function getPage() {
  for (let i = 0; i < 80; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const p = list.find((t) => t.type === 'page');
      if (p) return p;
    } catch { /* keep polling */ }
    await sleep(120);
  }
  throw new Error('Chrome 调试端口未就绪');
}

let ws;
let seq = 0;
const pending = new Map();
const errors = [];
const consoleErrors = [];
async function connect() {
  const page = await getPage();
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener('open', r));
  ws.addEventListener('message', (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    if (m.method === 'Runtime.exceptionThrown') {
      const d = m.params.exceptionDetails;
      errors.push(`${d.text}: ${d.exception?.description || ''}`);
    }
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') {
      consoleErrors.push(m.params.args.map((a) => a.value ?? a.description ?? '').join(' '));
    }
  });
  await send('Page.enable');
  await send('Runtime.enable');
}
const send = (method, params = {}) => new Promise((res) => {
  const i = ++seq;
  pending.set(i, res);
  ws.send(JSON.stringify({ id: i, method, params }));
});
const evaluate = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text);
  return r.result.result.value;
};
const base = pathToFileURL(resolve(root, 'html/liuzhuan-prototype.html')).href;

const shots = [
  { file: '01-today-clean.png', w: 1600, h: 1000, query: '?chrome=0', settle: 900 },
  { file: '02-today-annotated.png', w: 1760, h: 1300, query: '?annot=1&chrome=0', settle: 1200 },
  { file: '03-after-click.png', w: 1600, h: 1000, query: '?chrome=0&demo=after', settle: 1200 },
  { file: '04-flow-list.png', w: 1600, h: 1000, query: '?chrome=0&tab=flows', settle: 900 },
  { file: '05-flow-editor-annotated.png', w: 1760, h: 1200, query: '?annot=1&chrome=0&tab=flows&edit=0', settle: 1200 },
  { file: '06-flow-editor-clean.png', w: 1600, h: 1000, query: '?chrome=0&tab=flows&edit=0', settle: 900 },
  { file: '07-all-tab.png', w: 1600, h: 1000, query: '?chrome=0&tab=all', settle: 900 },
  { file: '08-notification.png', w: 1600, h: 1000, query: '?chrome=0&notify=1', settle: 1200 },
  { file: '09-add-task.png', w: 1600, h: 1000, query: '?chrome=0', settle: 700, after: `document.querySelector('#quickAddBtn').click()`, post: 500 },
  { file: '10-settings.png', w: 1600, h: 1000, query: '?chrome=0', settle: 700, after: `document.querySelector('#btnSettings').click()`, post: 500 },
  { file: '11-close-to-tray.png', w: 1600, h: 1000, query: '?chrome=0', settle: 700, after: `document.querySelector('#btnClose').click()`, post: 500 },
  { file: '12-after-complete-flow.png', w: 1600, h: 1000, query: '?chrome=0', settle: 700, after: `
      // 把北辰医疗（最后一步）点完，演示归档 toast；然后切到“全部”展示已完成
      const cards = [...document.querySelectorAll('#view-today .task-card')];
      const last = cards.find(c => c.querySelector('.task-action')?.textContent === '确认到账');
      last.querySelector('.check').click();
    `, post: 500 },
  { file: '13-desktop-card.png', w: 1600, h: 1000, query: '?chrome=0&demo=desktop', settle: 1000 },
  { file: '14-desktop-card-annotated.png', w: 1760, h: 1240, query: '?chrome=0&annot=1&demo=desktop', settle: 1300 },
  { file: '15-tray-card.png', w: 1600, h: 1000, query: '?chrome=0&demo=tray', settle: 1000 },
  { file: '16-tray-card-annotated.png', w: 1760, h: 1240, query: '?chrome=0&annot=1&demo=tray', settle: 1300 },
  { file: '17-tray-card-after-click.png', w: 1600, h: 1000, query: '?chrome=0&demo=tray', settle: 800, after: `
      document.querySelector('#trayCard .dk-task.is-first .check').click();
    `, post: 650 },
];

try {
  await connect();
  for (const shot of shots) {
    await send('Emulation.setDeviceMetricsOverride', { width: shot.w, height: shot.h, deviceScaleFactor: 1, mobile: false });
    await send('Page.navigate', { url: `${base}${shot.query}` });
    await sleep(shot.settle);
    if (shot.after) {
      await evaluate(shot.after);
      await sleep(shot.post || 400);
    }
    const shotRes = await send('Page.captureScreenshot', { format: 'png', fromSurface: true, captureBeyondViewport: false });
    const data = shotRes.result?.data;
    if (!data) throw new Error(`截图失败: ${shot.file} ${JSON.stringify(shotRes.error || {})}`);
    writeFileSync(resolve(outDir, shot.file), Buffer.from(data, 'base64'));
    console.log(`✓ ${shot.file}  ${shot.w}×${shot.h}`);
  }
  if (errors.length || consoleErrors.length) {
    console.log('--- 页面错误 ---');
    errors.forEach((e) => console.log(e));
    consoleErrors.forEach((e) => console.log(e));
  } else {
    console.log('无页面脚本错误');
  }
} finally {
  try { await send('Browser.close'); } catch { /* ignore */ }
  try { ws && ws.close(); } catch { /* ignore */ }
  await sleep(250);
  try { chrome.kill(); } catch { /* ignore */ }
  try { rmSync(profile, { recursive: true, force: true }); } catch { /* ignore */ }
}
