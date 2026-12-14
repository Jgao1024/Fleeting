// 端到端冒烟测试：以“用户真实打开页面”的方式（带头部工具条）走一遍核心交互
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const port = 9335;
const profile = mkdtempSync(join(tmpdir(), 'liuzhuan-smoke-'));
const chrome = spawn(CHROME, [
  '--headless=new', '--disable-gpu', '--no-sandbox', '--hide-scrollbars',
  '--force-color-profile=srgb', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, 'about:blank',
], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let ws;
let seq = 0;
const pending = new Map();
const errors = [];
const failList = [];

async function getPage() {
  for (let i = 0; i < 80; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const p = list.find((t) => t.type === 'page');
      if (p) return p;
    } catch { /* retry */ }
    await sleep(120);
  }
  throw new Error('Chrome 调试端口未就绪');
}
async function connect() {
  const page = await getPage();
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener('open', r));
  ws.addEventListener('message', (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    if (m.method === 'Runtime.exceptionThrown') {
      errors.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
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
async function ev(expression) {
  const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text);
  return r.result.result.value;
}
const snap = () => ev(`(() => ({
  tab: document.querySelector('.tab.active')?.dataset.tab,
  focusDeal: document.querySelector('.focus-card .task-deal')?.textContent,
  focusAction: document.querySelector('.focus-card .task-action')?.textContent,
  focusNext: document.querySelector('.focus-card .task-next')?.textContent.replace(/\\s+/g, ' ').trim(),
  chip: document.querySelector('.focus-card .time-chip')?.textContent.trim(),
  rows: [...document.querySelectorAll('#view-today .row-card .task-action')].map((e) => e.textContent),
  reminderTitles: [...document.querySelectorAll('#view-today .rem-title')].map((e) => e.textContent),
  taskCount: document.querySelector('#taskCount')?.textContent,
  reminderCount: document.querySelector('#reminderCount')?.textContent,
  toast: document.querySelector('#actionToast').classList.contains('show') ? document.querySelector('#toastTitle').textContent : null,
  flowCards: [...document.querySelectorAll('.flow-card h3')].map((e) => e.textContent.replace(/\\s+/g, ' ').trim()),
  briefVisible: !document.querySelector('#briefStrip').hidden,
  anno: document.body.classList.contains('anno-mode'),
}))()`);

function check(name, cond, detail = '') {
  const ok = Boolean(cond);
  console.log(`${ok ? '✓' : '✗'} ${name}${detail ? ` — ${detail}` : ''}`);
  if (!ok) failList.push(name);
}

const base = pathToFileURL(resolve(root, 'html/liuzhuan-prototype.html')).href;

try {
  await connect();
  await send('Emulation.setDeviceMetricsOverride', { width: 1760, height: 1240, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: base });
  await sleep(900);

  // 1. initial
  let s = await snap();
  check('初始为今天页，3 个任务、2 条提醒，最急为确认方案需求', s.tab === 'today' && s.taskCount === '3' && s.reminderCount === '2' && s.focusAction === '确认方案需求', JSON.stringify({ tab: s.tab, taskCount: s.taskCount, reminderCount: s.reminderCount, focus: s.focusAction }));
  check('带工具条的交互模式正常显示', await ev(`!document.body.classList.contains('no-chrome') && getComputedStyle(document.querySelector('#protoTools')).display !== 'none'`));
  check('初始倒计时显示正确（2 小时 15 分）', s.chip === '已超时 2 小时 15 分', s.chip);
  const initialDesk = await ev(`(() => {
    const d = document.querySelector('#deskCard');
    const dr = d.getBoundingClientRect(), wr = document.querySelector('#winFit').getBoundingClientRect();
    return {
      display: getComputedStyle(d).display,
      cards: d.querySelectorAll('.dk-task').length,
      p1: d.querySelector('.dk-task.is-first .dk-step')?.textContent,
      p1Deal: d.querySelector('.dk-task.is-first .dk-deal')?.textContent,
      pinActive: document.querySelector('#btnPinDesk').classList.contains('active'),
      stageLeft: Math.round(document.querySelector('#stage').getBoundingClientRect().left),
      clear: dr.right < wr.left,
      badge: document.querySelector('#trayTaskCount').textContent,
    };
  })()`);
  check('桌面卡片默认钉在左侧：按优先级列出 3 件事、主窗口右移不遮挡、托盘角标为 3', initialDesk.display === 'flex' && initialDesk.cards === 3 && initialDesk.p1 === '确认方案需求' && initialDesk.p1Deal === '华东制造 · 年度续约' && initialDesk.pinActive && initialDesk.stageLeft === 352 && initialDesk.clear && initialDesk.badge === '3', JSON.stringify(initialDesk));

  // 2. annotation mode from another tab
  await ev(`document.querySelector('.tab[data-tab="flows"]').click()`); await sleep(200);
  await ev(`document.querySelector('#btnAnnot').click()`); await sleep(700);
  const anno = await ev(`(() => ({ anno: document.body.classList.contains('anno-mode'), tab: document.querySelector('.tab.active')?.dataset.tab, cards: document.querySelectorAll('#annoCards .anno-card').length, anchors: document.querySelectorAll('.anno-anchor').length, lineGroups: document.querySelectorAll('#annoLinks circle').length, toolsHidden: getComputedStyle(document.querySelector('#protoTools')).display === 'none', stageTop: Math.round(document.querySelector('#stage').getBoundingClientRect().top), winRight: Math.round(document.querySelector('#appWindow').getBoundingClientRect().right), panelLeft: Math.round(document.querySelector('#annoPanel').getBoundingClientRect().left) }))()`);
  check('交互标注：自动回到今天页并显示 9 条标注', anno.anno && anno.tab === 'today' && anno.cards === 9, JSON.stringify(anno));
  check('交互标注：目标虚线框、连线、面板不遮挡窗口', anno.anchors === 9 && anno.lineGroups >= 9 && anno.toolsHidden && anno.stageTop === 18 && anno.winRight < anno.panelLeft, JSON.stringify({ anchors: anno.anchors, dots: anno.lineGroups, stageTop: anno.stageTop, winRight: anno.winRight, panelLeft: anno.panelLeft }));

  // 3. leaving annotation when using other entries
  await ev(`document.querySelector('#btnNew').click()`); await sleep(350);
  const afterNew = await ev(`({ anno: document.body.classList.contains('anno-mode'), addOpen: document.querySelector('#addLayer').classList.contains('open') })`);
  check('标注模式下点「+ 新建」自动退出标注并打开添加弹窗', !afterNew.anno && afterNew.addOpen);
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(300);
  check('Esc 关闭添加弹窗', await ev(`document.querySelector('#addLayer').hidden`));

  // 4. add reminder through modal
  await ev(`document.querySelector('#quickAddBtn').click()`); await sleep(300);
  await ev(`(() => {
    const input = document.querySelector('#addTitleInput');
    input.value = '冒烟测试提醒'; input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#modeChips [data-mode="remind"]').click();
    const t = document.querySelector('#addTime'); t.value = '09:15'; t.dispatchEvent(new Event('input', { bubbles: true }));
    const r = document.querySelector('#addRepeat'); r.value = 'daily'; r.dispatchEvent(new Event('change', { bubbles: true }));
    document.querySelector('#addSubmitBtn').click();
  })()`); await sleep(350);
  s = await snap();
  check('添加每日提醒成功并浮出撤销提示', s.reminderCount === '3' && s.reminderTitles.includes('冒烟测试提醒') && (s.toast || '').includes('冒烟测试提醒'), JSON.stringify({ count: s.reminderCount, toast: s.toast }));
  await ev(`document.querySelector('#toastUndo').click()`); await sleep(250);
  s = await snap();
  check('撤销添加提醒后恢复为 2 条', s.reminderCount === '2' && !s.reminderTitles.includes('冒烟测试提醒'));

  // 5. add flow task
  await ev(`document.querySelector('#quickAddBtn').click()`); await sleep(300);
  await ev(`(() => {
    const input = document.querySelector('#addTitleInput');
    input.value = '冒烟新增客户'; input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#modeChips [data-mode="flow"]').click();
    const sel = document.querySelector('#addFlowSelect'); sel.value = 'annual'; sel.dispatchEvent(new Event('change', { bubbles: true }));
    document.querySelector('#addSubmitBtn').click();
  })()`); await sleep(350);
  s = await snap();
  check('按流程新建任务成功（从第 1 步开始）', s.taskCount === '4' && s.tab === 'today' && (s.toast || '').includes('冒烟新增客户') && s.rows.includes('首次联系'), JSON.stringify({ count: s.taskCount, rows: s.rows, toast: s.toast }));
  // complete its first step quickly: find its card in today view
  await ev(`(() => { const cards = [...document.querySelectorAll('#view-today .task-card')]; const card = cards.find((c) => c.querySelector('.task-deal')?.textContent.startsWith('冒烟新增客户')); card.querySelector('.check').click(); })()`); await sleep(120);
  s = await snap();
  const newNext = await ev(`(() => { const cards = [...document.querySelectorAll('#view-today .task-card')]; const card = cards.find((c) => c.querySelector('.task-deal')?.textContent.startsWith('冒烟新增客户')); return card ? { action: card.querySelector('.task-action')?.textContent, next: card.querySelector('.task-next')?.textContent.replace(/\\s+/g, ' ').trim() } : null; })()`);
  check('新建任务点一下完成，自动进入第 2 步并预告第 3 步', newNext && newNext.action === '确认方案需求' && newNext.next.includes('提交报价审批'), JSON.stringify(newNext));

  // 6. time popover
  await ev(`document.querySelector('.focus-card .time-chip').click()`); await sleep(200);
  const pop = await ev(`(() => ({ count: document.querySelectorAll('.time-pop button').length, labels: [...document.querySelectorAll('.time-pop button')].map((b) => b.firstChild.textContent.trim()) }))()`);
  check('时间胶囊弹出 3 个改期选项', pop.count === 3 && pop.labels[0] === '延后 1 小时', JSON.stringify(pop));
  await ev(`document.querySelector('.time-pop [data-time-action="hour"]').click()`); await sleep(200);
  s = await snap();
  check('延后 1 小时后到期时间变为今天 11:45', s.chip === '今天 11:45', s.chip);
  await ev(`document.querySelector('#toastUndo').click()`); await sleep(200);
  s = await snap();
  check('撤销改期后恢复超时状态', s.chip === '已超时 2 小时 15 分', s.chip);

  // 7. flow editor: new flow, add step, reorder, save
  await ev(`document.querySelector('.tab[data-tab="flows"]').click()`); await sleep(200);
  await ev(`document.querySelector('#btnNewFlow').click()`); await sleep(320);
  await ev(`(() => {
    const n = document.querySelector('#flowNameInput'); n.value = '报价审批流程'; n.dispatchEvent(new Event('input', { bubbles: true }));
    const s0 = document.querySelector('.step-edit-row[data-index="0"] .step-name-input'); s0.value = '准备报价单'; s0.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#addStepBtn').click();
  })()`); await sleep(200);
  await ev(`(() => {
    const s1 = document.querySelector('.step-edit-row[data-index="1"] .step-name-input'); s1.value = '内部审批'; s1.dispatchEvent(new Event('input', { bubbles: true }));
    const d1 = document.querySelector('.step-edit-row[data-index="1"] .duration-select'); d1.value = '60'; d1.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const rowsNow = await ev(`[...document.querySelectorAll('.step-edit-row .step-name-input')].map((i) => i.value)`);
  check('流程编辑器可新增步骤并改名/改时长', rowsNow.length === 2 && rowsNow[0] === '准备报价单' && rowsNow[1] === '内部审批', JSON.stringify(rowsNow));
  await ev(`document.querySelector('.step-edit-row[data-index="0"] [data-step-action="down"]').click()`); await sleep(120);
  const rowsMoved = await ev(`[...document.querySelectorAll('.step-edit-row .step-name-input')].map((i) => i.value)`);
  check('下移按钮可调整步骤顺序', rowsMoved[0] === '内部审批' && rowsMoved[1] === '准备报价单', JSON.stringify(rowsMoved));
  await ev(`document.querySelector('#flowSaveBtn').click()`); await sleep(350);
  s = await snap();
  check('新流程保存成功（4 个流程 + 撤销提示）', s.flowCards.length === 4 && s.flowCards.some((x) => x.startsWith('报价审批流程')) && (s.toast || '').includes('报价审批流程'), JSON.stringify({ cards: s.flowCards, toast: s.toast }));
  await ev(`document.querySelector('#toastUndo').click()`); await sleep(250);
  s = await snap();
  check('撤销保存后流程恢复为 3 个', s.flowCards.length === 3);

  // 8. delete flow with existing tasks
  await ev(`document.querySelector('[data-edit-flow="annual"]').click()`); await sleep(320);
  await ev(`document.querySelector('#deleteFlowBtn').click()`); await sleep(350);
  s = await snap();
  check('删除流程不删除正在用它创建的任务', s.flowCards.length === 2 && s.flowCards.every((x) => !x.includes('年度续约流程')), JSON.stringify({ cards: s.flowCards, tempFlow: s.flowCards }));
  const taskAfterDelete = await ev(`document.querySelector('#taskCount').textContent`);
  check('删除流程后任务数仍为 4', taskAfterDelete === '4', taskAfterDelete);
  await ev(`document.querySelector('#toastUndo').click()`); await sleep(250);
  s = await snap();
  check('撤销删除流程后恢复 3 个流程', s.flowCards.length === 3);

  // 9. window controls
  await ev(`document.querySelector('.tab[data-tab="today"]').click()`); await sleep(150);
  await ev(`document.querySelector('#btnMax').click()`); await sleep(500);
  const maxState = await ev(`({ icon: document.querySelector('#maxIcon use').getAttribute('href'), fitW: parseFloat(document.querySelector('#winFit').style.width) })`);
  check('最大化按钮生效（图标变还原、窗口放大）', maxState.icon === '#i-restore' && maxState.fitW > 1120, JSON.stringify(maxState));
  check('最大化时桌面卡片暂时隐藏，避免和窗口打架', await ev(`getComputedStyle(document.querySelector('#deskCard')).display === 'none' && document.body.classList.contains('win-max')`));
  await ev(`document.querySelector('#titlebar').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))`); await sleep(500);
  const normalState = await ev(`({ icon: document.querySelector('#maxIcon use').getAttribute('href'), fitW: parseFloat(document.querySelector('#winFit').style.width) })`);
  check('双击标题栏还原窗口', normalState.icon === '#i-max' && Math.round(normalState.fitW) === 1120, JSON.stringify(normalState));
  check('还原后桌面卡片回来、窗口退回右侧', await ev(`getComputedStyle(document.querySelector('#deskCard')).display === 'flex' && Math.round(document.querySelector('#stage').getBoundingClientRect().left) === 352`));
  await ev(`document.querySelector('#btnClose').click()`); await sleep(500);
  const trayState = await ev(`({ min: document.querySelector('#winFit').classList.contains('minimized'), cardShow: document.querySelector('#trayCard').classList.contains('show'), oldPop: Boolean(document.querySelector('#trayPop')), desk: getComputedStyle(document.querySelector('#deskCard')).display })`);
  check('关闭按钮：窗口收起到托盘、桌面卡片仍在，不主动弹卡片打扰（旧提示已移除）', trayState.min && !trayState.cardShow && !trayState.oldPop && trayState.desk === 'flex', JSON.stringify(trayState));
  await ev(`document.querySelector('#trayApp').click()`); await sleep(450);
  const trayCardState = await ev(`(() => {
    const c = document.querySelector('#trayCard');
    const r = c.getBoundingClientRect();
    return {
      show: c.classList.contains('show'),
      cards: c.querySelectorAll('.dk-task').length,
      p1: c.querySelector('.dk-task.is-first .dk-step')?.textContent,
      width: Math.round(r.width),
      bottom: Math.round(r.bottom),
      taskbarTop: Math.round(document.querySelector('#taskbar').getBoundingClientRect().top),
      right: Math.round(r.right),
      viewportW: innerWidth,
    };
  })()`);
  check('单击托盘图标弹出待办卡片：在任务栏上方展开、当前 4 件待办、最急的排最上面', trayCardState.show && trayCardState.cards === 4 && trayCardState.p1 === '确认方案需求' && trayCardState.width === 376 && trayCardState.bottom <= trayCardState.taskbarTop && trayCardState.right <= trayCardState.viewportW, JSON.stringify(trayCardState));
  await ev(`document.querySelector('#trayCardClose').click()`); await sleep(350);
  check('托盘卡片点 × 可收起', await ev(`!document.querySelector('#trayCard').classList.contains('show')`));
  await ev(`document.querySelector('#trayApp').click()`); await sleep(400);
  check('再次单击托盘图标，待办卡片重新弹出', await ev(`document.querySelector('#trayCard').classList.contains('show')`));
  await ev(`document.querySelector('#trayCard .dk-task.is-first .check').click()`); await sleep(500);
  const trayAfter = await ev(`(() => {
    const c = document.querySelector('#trayCard');
    const steps = [...c.querySelectorAll('.dk-task .dk-step')].map((e) => e.textContent);
    return {
      show: c.classList.contains('show'),
      p1: c.querySelector('.dk-task.is-first .dk-step')?.textContent,
      p1Deal: c.querySelector('.dk-task.is-first .dk-deal')?.textContent,
      steps,
      toast: document.querySelector('#actionToast').classList.contains('show') ? document.querySelector('#toastTitle').textContent : null,
      toastSub: document.querySelector('#toastSub').textContent,
      undo: !document.querySelector('#toastUndo').hidden,
      deskP1: document.querySelector('#deskCard .dk-task.is-first .dk-step')?.textContent,
      badge: document.querySelector('#trayTaskCount').textContent,
    };
  })()`);
  check('托盘卡片里点圆圈：直接完成当前步骤并自动流转，卡片保持打开，卡片/桌面卡片/toast 同步重排',
    trayAfter.show && trayAfter.p1 === '确认方案需求' && trayAfter.p1Deal.startsWith('冒烟新增客户') && trayAfter.steps.includes('提交报价审批') && (trayAfter.toast || '').includes('确认方案需求') && trayAfter.toastSub.includes('明天 10:45 到期') && trayAfter.toastSub.includes('给 1 天') && trayAfter.undo && trayAfter.deskP1 === trayAfter.p1 && trayAfter.badge === '4',
    JSON.stringify(trayAfter));
  await ev(`document.querySelector('#toastUndo').click()`); await sleep(450);
  const trayUndo = await ev(`({ show: document.querySelector('#trayCard').classList.contains('show'), p1Deal: document.querySelector('#trayCard .dk-task.is-first .dk-deal')?.textContent, p1: document.querySelector('#trayCard .dk-task.is-first .dk-step')?.textContent, toast: document.querySelector('#toastTitle').textContent })`);
  check('在托盘卡片里完成也可撤销，撤销后卡片仍保持展开、顺序恢复', trayUndo.show && trayUndo.p1Deal.startsWith('华东制造') && trayUndo.p1 === '确认方案需求' && trayUndo.toast.includes('已撤销'), JSON.stringify(trayUndo));
  await ev(`document.querySelector('#trayCard .dk-task.is-first .check').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))`); await sleep(300);
  check('双击圆圈等按钮不会误打开主窗口', await ev(`document.querySelector('#winFit').classList.contains('minimized') && document.querySelector('#trayCard').classList.contains('show')`));
  await ev(`document.querySelector('#trayCard .dk-task.is-first .dk-step').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))`); await sleep(500);
  const openedFromTray = await ev(`({ min: document.querySelector('#winFit').classList.contains('minimized'), show: document.querySelector('#trayCard').classList.contains('show'), tab: document.querySelector('.tab.active')?.dataset.tab, desk: getComputedStyle(document.querySelector('#deskCard')).display })`);
  check('双击托盘卡片打开主程序：窗口恢复并回到今天页，托盘卡片收起', !openedFromTray.min && !openedFromTray.show && openedFromTray.tab === 'today' && openedFromTray.desk === 'flex', JSON.stringify(openedFromTray));
  await ev(`document.querySelector('#trayApp').click()`); await sleep(350);
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(300);
  check('Esc 可收起托盘卡片', !(await ev(`document.querySelector('#trayCard').classList.contains('show')`)));
  await ev(`document.querySelector('#btnMin').click()`); await sleep(300);
  check('最小化按钮生效', await ev(`document.querySelector('#winFit').classList.contains('minimized')`));
  await ev(`document.querySelector('#taskbarApp').click()`); await sleep(450);
  check('点任务栏图标恢复窗口', await ev(`!document.querySelector('#winFit').classList.contains('minimized')`));

  // 9b. pin button
  await ev(`document.querySelector('#deskUnpin').click()`); await sleep(450);
  const cardUnpinned = await ev(`({ display: getComputedStyle(document.querySelector('#deskCard')).display, active: document.querySelector('#btnPinDesk').classList.contains('active'), has: document.body.classList.contains('has-desk-card'), left: Math.round(document.querySelector('#stage').getBoundingClientRect().left), toast: document.querySelector('#toastTitle').textContent })`);
  check('卡片右上角「钉在桌面」也能取消卡片：卡片隐藏、主窗口居中、提示可再钉上', cardUnpinned.display === 'none' && !cardUnpinned.active && !cardUnpinned.has && cardUnpinned.left === 0 && (cardUnpinned.toast || '').includes('已从桌面取消卡片'), JSON.stringify(cardUnpinned));
  await ev(`document.querySelector('#btnPinDesk').click()`); await sleep(450);
  await ev(`document.querySelector('#btnPinDesk').click()`); await sleep(450);
  const unpinned = await ev(`({ display: getComputedStyle(document.querySelector('#deskCard')).display, active: document.querySelector('#btnPinDesk').classList.contains('active'), has: document.body.classList.contains('has-desk-card'), left: Math.round(document.querySelector('#stage').getBoundingClientRect().left), toast: document.querySelector('#toastTitle').textContent })`);
  check('点图钉可取消桌面卡片：卡片隐藏、主窗口居中、提示可再钉上', unpinned.display === 'none' && !unpinned.active && !unpinned.has && unpinned.left === 0 && (unpinned.toast || '').includes('已从桌面取消卡片'), JSON.stringify(unpinned));
  await ev(`document.querySelector('#btnPinDesk').click()`); await sleep(450);
  check('再次点图钉把卡片钉回桌面，主窗口让出左侧', await ev(`getComputedStyle(document.querySelector('#deskCard')).display === 'flex' && document.querySelector('#btnPinDesk').classList.contains('active') && Math.round(document.querySelector('#stage').getBoundingClientRect().left) === 352`));

  // 9c. annotation scenes for desktop & tray cards
  await ev(`document.querySelector('#btnPreviewDesk').click()`); await sleep(500);
  await ev(`document.querySelector('#btnAnnot').click()`); await sleep(750);
  const annoDesk = await ev(`(() => {
    const d = document.querySelector('#deskCard').getBoundingClientRect();
    const p = document.querySelector('#annoPanel').getBoundingClientRect();
    return {
      scene: document.body.classList.contains('scene-desktop'),
      anno: document.body.classList.contains('anno-mode'),
      cards: document.querySelectorAll('#annoCards .anno-card').length,
      anchors: document.querySelectorAll('.anno-anchor').length,
      dots: document.querySelectorAll('#annoLinks circle').length,
      stageOpacity: parseFloat(getComputedStyle(document.querySelector('#stage')).opacity),
      deskDisplay: getComputedStyle(document.querySelector('#deskCard')).display,
      deskRight: Math.round(d.right), panelLeft: Math.round(p.left),
    };
  })()`);
  check('桌面卡片标注稿：8 条标注 + 8 个虚线锚点 + 连线，卡片完整位于标注面板左侧', annoDesk.anno && annoDesk.scene && annoDesk.cards === 8 && annoDesk.anchors === 8 && annoDesk.dots >= 16 && annoDesk.stageOpacity === 0 && annoDesk.deskDisplay === 'flex' && annoDesk.deskRight < annoDesk.panelLeft, JSON.stringify(annoDesk));
  await ev(`document.querySelector('#annoExitBtn').click()`); await sleep(450);
  await ev(`document.querySelector('#btnPreviewTray').click()`); await sleep(450);
  check('工具条的「托盘卡片」按钮可打开托盘卡片', await ev(`document.querySelector('#trayCard').classList.contains('show') && !document.body.classList.contains('anno-mode')`));
  await ev(`document.querySelector('#btnAnnot').click()`); await sleep(750);
  const annoTray = await ev(`(() => {
    const c = document.querySelector('#trayCard').getBoundingClientRect();
    const p = document.querySelector('#annoPanel').getBoundingClientRect();
    return {
      scene: document.body.classList.contains('scene-tray'),
      cards: document.querySelectorAll('#annoCards .anno-card').length,
      anchors: document.querySelectorAll('.anno-anchor').length,
      dots: document.querySelectorAll('#annoLinks circle').length,
      show: document.querySelector('#trayCard').classList.contains('show'),
      cardRight: Math.round(c.right), panelLeft: Math.round(p.left),
    };
  })()`);
  check('托盘卡片标注稿：8 条标注 + 8 个虚线锚点 + 连线，卡片紧贴面板左侧不被遮挡', annoTray.scene && annoTray.cards === 8 && annoTray.anchors === 8 && annoTray.dots >= 16 && annoTray.show && annoTray.cardRight < annoTray.panelLeft, JSON.stringify(annoTray));
  await ev(`document.querySelector('#annoExitBtn').click()`); await sleep(450);
  check('退出标注后托盘卡片仍保持展开', await ev(`document.querySelector('#trayCard').classList.contains('show')`));

  // 10. Windows notification preview + open
  await ev(`document.querySelector('#btnPreviewNotify').click()`); await sleep(350);
  const sys = await ev(`({ show: document.querySelector('#sysToast').classList.contains('show'), title: document.querySelector('#sysToastTitle').textContent, body: document.querySelector('#sysToastBody').textContent })`);
  check('通知预览：显示晨间简报且文案与当前状态一致', sys.show && sys.title.includes('今天有 4 个节点要推进') && sys.body.includes('已超时'), JSON.stringify({ title: sys.title }));
  await ev(`document.querySelector('#sysToastOpen').click()`); await sleep(250);
  check('通知点「打开今天」会关闭通知并留在今天页', await ev(`!document.querySelector('#sysToast').classList.contains('show') && document.querySelector('.tab.active').dataset.tab === 'today'`));

  // 11. settings drawer switch
  await ev(`document.querySelector('#btnSettings').click()`); await sleep(320);
  await ev(`document.querySelector('.switch[data-setting="brief"]').click()`); await sleep(120);
  s = await snap();
  check('设置里关闭晨间简报后顶部简报隐藏', await ev(`document.querySelector('#drawerLayer').classList.contains('open')`) && !s.briefVisible);
  await ev(`document.querySelector('.switch[data-setting="brief"]').click()`); await sleep(120);
  s = await snap();
  check('重新打开晨间简报后恢复显示', s.briefVisible);
  await ev(`document.querySelector('.switch[data-setting="desktopCard"]').click()`); await sleep(450);
  const deskOff = await ev(`({ display: getComputedStyle(document.querySelector('#deskCard')).display, has: document.body.classList.contains('has-desk-card'), active: document.querySelector('#btnPinDesk').classList.contains('active'), left: Math.round(document.querySelector('#stage').getBoundingClientRect().left) })`);
  check('设置里关闭「在桌面显示今日卡片」后卡片隐藏、图钉熄灭、主窗口居中', deskOff.display === 'none' && !deskOff.has && !deskOff.active && deskOff.left === 0, JSON.stringify(deskOff));
  await ev(`document.querySelector('.switch[data-setting="desktopCard"]').click()`); await sleep(450);
  const deskOn = await ev(`({ display: getComputedStyle(document.querySelector('#deskCard')).display, has: document.body.classList.contains('has-desk-card'), active: document.querySelector('#btnPinDesk').classList.contains('active'), left: Math.round(document.querySelector('#stage').getBoundingClientRect().left) })`);
  check('重新打开设置开关后桌面卡片回来、主窗口让出左侧', deskOn.display === 'flex' && deskOn.has && deskOn.active && deskOn.left === 352, JSON.stringify(deskOn));
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(300);
  check('Esc 关闭设置抽屉', await ev(`document.querySelector('#drawerLayer').hidden`));

  // 12. reset
  await ev(`document.querySelector('#btnReset').click()`); await sleep(600);
  s = await snap();
  check('重置恢复初始状态（3 个任务 / 2 条提醒 / 确认方案需求）', s.taskCount === '3' && s.reminderCount === '2' && s.focusAction === '确认方案需求' && s.chip === '已超时 2 小时 15 分', JSON.stringify({ count: s.taskCount, focus: s.focusAction, chip: s.chip }));
  check('重置后桌面卡片恢复默认开启、主窗口回到右侧', await ev(`getComputedStyle(document.querySelector('#deskCard')).display === 'flex' && document.body.classList.contains('has-desk-card') && Math.round(document.querySelector('#stage').getBoundingClientRect().left) === 352 && document.querySelector('#trayTaskCount').textContent === '3'`));

  if (errors.length) {
    console.log('--- 页面错误 ---');
    errors.forEach((e) => console.log(e));
  }
  check('全程无页面脚本错误', errors.length === 0, errors.join(' | '));
  console.log(failList.length ? `\nFAILED (${failList.length}): ${failList.join('; ')}` : '\n全部冒烟检查通过');
  process.exitCode = failList.length ? 1 : 0;
} finally {
  try { await send('Browser.close'); } catch { /* ignore */ }
  try { ws && ws.close(); } catch { /* ignore */ }
  await sleep(250);
  try { chrome.kill(); } catch { /* ignore */ }
  try { rmSync(profile, { recursive: true, force: true }); } catch { /* ignore */ }
}
