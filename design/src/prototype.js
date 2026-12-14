/* ============================================================
   流转 · 原型交互脚本
   模拟时间固定为 2025-10-24（周五）10:45，让所有“今天/明天/超时”文案可复现
   ============================================================ */
(() => {
  'use strict';

  const NOW = new Date(2025, 9, 24, 10, 45, 0, 0);
  const params = new URLSearchParams(location.search);

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
  const ICON = (name, cls = 'i') => `<svg class="${cls}"><use href="#i-${name}"/></svg>`;

  /* ---------------- 数据与工具 ---------------- */
  const DURATION_OPTIONS = [30, 60, 120, 240, 480, 1440, 2880, 4320, 10080];
  const ESC_MAP = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ESC_MAP[c]);
  const clone = (v) => {
    if (v instanceof Date) return new Date(v.getTime());
    if (Array.isArray(v)) return v.map(clone);
    if (v && typeof v === 'object') {
      const out = {};
      Object.keys(v).forEach((k) => { out[k] = clone(v[k]); });
      return out;
    }
    return v;
  };
  const addMin = (date, minutes) => new Date(date.getTime() + minutes * 60000);
  const pad2 = (n) => String(n).padStart(2, '0');
  const hhmm = (d) => `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  const dayIndex = (d) => Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 86400000);
  const sameDay = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

  function fmtDuration(min) {
    const m = Number(min);
    if (!Number.isFinite(m)) return '';
    if (m < 60) return `${m} 分钟`;
    if (m < 1440) {
      const h = Math.floor(m / 60);
      const r = m % 60;
      return r ? `${h} 小时 ${r} 分钟` : `${h} 小时`;
    }
    const d = m / 1440;
    if (Number.isInteger(d)) return d === 7 ? '1 周' : `${d} 天`;
    const days = Math.floor(m / 1440);
    const hours = Math.round((m % 1440) / 60);
    return hours ? `${days} 天 ${hours} 小时` : `${days} 天`;
  }

  function fmtSpan(minutes) {
    const m = Math.max(0, Math.round(minutes));
    if (m < 60) return `${m} 分钟`;
    const d = Math.floor(m / 1440);
    const h = Math.floor((m % 1440) / 60);
    const rem = m % 60;
    if (d > 0) return `${d} 天${h ? ` ${h} 小时` : ''}`;
    return `${h} 小时${rem ? ` ${rem} 分` : ''}`;
  }

  function fmtDueShort(date) {
    const diff = dayIndex(date) - dayIndex(NOW);
    const t = hhmm(date);
    if (diff === 0) return `今天 ${t}`;
    if (diff === 1) return `明天 ${t}`;
    if (diff === 2) return `后天 ${t}`;
    return `${date.getMonth() + 1}月${date.getDate()}日 ${t}`;
  }

  function fmtDateTimeShort(date) {
    if (sameDay(date, NOW)) return `今天 ${hhmm(date)}`;
    return `${date.getMonth() + 1}月${date.getDate()}日 ${hhmm(date)}`;
  }

  function repeatLabel(repeat) {
    return repeat === 'once' ? '单次' : repeat === 'daily' ? '每天' : '每个工作日';
  }

  function nextReminderDate(reminder) {
    const [hh, mm] = String(reminder.time || '09:00').split(':').map(Number);
    let d = new Date(NOW.getFullYear(), NOW.getMonth(), NOW.getDate() + 1, Number.isFinite(hh) ? hh : 9, Number.isFinite(mm) ? mm : 0, 0, 0);
    if (reminder.repeat === 'workdays') {
      while (d.getDay() === 0 || d.getDay() === 6) d = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1, d.getHours(), d.getMinutes(), 0, 0);
    }
    return d;
  }

  function makeInitialState() {
    const flows = [
      {
        id: 'annual', name: '年度续约流程',
        steps: [
          { name: '首次联系', minutes: 1440 },
          { name: '确认方案需求', minutes: 240 },
          { name: '提交报价审批', minutes: 1440 },
          { name: '安排签约', minutes: 120 },
        ],
      },
      {
        id: 'newclient', name: '新客开发流程',
        steps: [
          { name: '找到关键联系人', minutes: 1440 },
          { name: '首次沟通', minutes: 1440 },
          { name: '确认需求', minutes: 2880 },
          { name: '提交报价', minutes: 1440 },
          { name: '安排成交', minutes: 1440 },
        ],
      },
      {
        id: 'payment', name: '回款跟进流程',
        steps: [
          { name: '开具发票', minutes: 1440 },
          { name: '寄送发票', minutes: 2880 },
          { name: '确认到账', minutes: 4320 },
        ],
      },
    ];
    const byId = (id) => flows.find((f) => f.id === id);
    return {
      flows,
      tasks: [
        {
          id: 't1', deal: '华东制造 · 年度续约', flowId: 'annual', flowName: '年度续约流程',
          steps: clone(byId('annual').steps), stepIndex: 1, due: addMin(NOW, -135),
        },
        {
          id: 't2', deal: '恒远物流 · 车队管理系统', flowId: 'newclient', flowName: '新客开发流程',
          steps: clone(byId('newclient').steps), stepIndex: 2, due: addMin(NOW, 345),
        },
        {
          id: 't3', deal: '北辰医疗 · 设备维保续签', flowId: 'payment', flowName: '回款跟进流程',
          steps: clone(byId('payment').steps), stepIndex: 2, due: addMin(NOW, 3 * 1440 + 195),
        },
      ],
      reminders: [
        { id: 'r1', title: '给李总发合同扫描件', time: '11:30', repeat: 'once' },
        { id: 'r2', title: '写今日销售日报', time: '17:30', repeat: 'workdays' },
      ],
      completed: [],
      settings: { autostart: true, brief: true, notify: true, tray: true, desktopCard: true },
      briefDismissed: false,
      tab: 'today',
    };
  }

  let state = makeInitialState();
  const ui = {
    idSeq: 100,
    winState: 'normal',
    scale: 1,
    lastFocusId: undefined,
    justAdvanced: null,
    justTimer: null,
    flowEditorOpen: false,
    annoKind: 'today',
    editor: null,
    add: { mode: 'flow', flowId: null, time: '17:30', repeat: 'once' },
    sysTimer: null,
    toast: { timer: null, snapshot: null, duration: 6000 },
  };

  const captureSnapshot = () => clone({
    tasks: state.tasks, reminders: state.reminders, completed: state.completed, flows: state.flows,
  });
  function restoreSnapshot(snap) {
    state.tasks = clone(snap.tasks);
    state.reminders = clone(snap.reminders);
    state.completed = clone(snap.completed);
    state.flows = clone(snap.flows);
  }
  const sortedTasks = () => state.tasks.slice().sort((a, b) => a.due.getTime() - b.due.getTime());

  /* ---------------- 图层基础 ---------------- */
  const layerTimers = new WeakMap();
  function openLayer(el) {
    const timer = layerTimers.get(el);
    if (timer) clearTimeout(timer);
    el.hidden = false;
    requestAnimationFrame(() => el.classList.add('open'));
  }
  function closeLayer(el) {
    el.classList.remove('open');
    const timer = setTimeout(() => { el.hidden = true; }, 210);
    layerTimers.set(el, timer);
  }
  function isLayerOpen(el) { return !el.hidden && el.classList.contains('open'); }

  /* ---------------- Toast ---------------- */
  const toastRing = $('#toastRing');
  const RING_C = 2 * Math.PI * 9;
  function showActionToast({ titleHTML, sub = '', undo = false, snapshot = null, duration = 6000 }) {
    const el = $('#actionToast');
    $('#toastTitle').innerHTML = titleHTML;
    $('#toastSub').textContent = sub;
    $('#toastUndo').hidden = !undo;
    $('#toastIcon use').setAttribute('href', '#i-check');
    ui.toast.snapshot = undo ? snapshot : null;
    ui.toast.duration = duration;
    el.classList.add('show');
    clearInterval(ui.toast.timer);
    let start = null;
    const tick = () => {
      if (start === null) start = performance.now();
      const rem = Math.max(0, duration - (performance.now() - start));
      toastRing.style.strokeDasharray = String(RING_C);
      toastRing.style.strokeDashoffset = String(RING_C * (1 - rem / duration));
      $('#toastSec').textContent = String(Math.ceil(rem / 1000));
      if (rem <= 0) hideActionToast();
    };
    tick();
    ui.toast.timer = setInterval(tick, 100);
  }
  function hideActionToast() {
    $('#actionToast').classList.remove('show');
    if (ui.toast.timer) clearInterval(ui.toast.timer);
    ui.toast.timer = null;
    ui.toast.snapshot = null;
  }
  function showSimpleToast(title, sub = '', duration = 3200) {
    showActionToast({ titleHTML: title, sub, undo: false, snapshot: null, duration });
  }

  /* ---------------- 任务/提醒卡片 ---------------- */
  function taskStatus(task) {
    const diffMin = (task.due.getTime() - NOW.getTime()) / 60000;
    const overdue = diffMin < 0;
    return {
      diff: diffMin,
      overdue,
      remainText: overdue ? `${fmtDueShort(task.due)} 到期` : `剩 ${fmtSpan(diffMin)}`,
      chipText: overdue ? `已超时 ${fmtSpan(-diffMin)}` : fmtDueShort(task.due),
      chipClass: overdue ? 'overdue' : 'normal',
      subClass: overdue ? 'due-sub overdue-sub' : 'due-sub',
    };
  }

  function nextPreviewHTML(task, withTag = true) {
    const next = task.steps[task.stepIndex + 1];
    if (next) {
      return `<span class="next-label">下一步</span><span class="next-step">${esc(next.name)}</span><span class="next-time">给 ${fmtDuration(next.minutes)}</span>`;
    }
    return `<span class="next-label">下一步</span><span class="next-end">完成并归档</span>`;
  }

  function focusCardHTML(task, { extraClass = '' } = {}) {
    const step = task.steps[task.stepIndex];
    const st = taskStatus(task);
    return `<article class="task-card focus-card ${extraClass}" data-task="${esc(task.id)}">
      <button class="check big" data-action="advance" data-id="${esc(task.id)}" title="点一下完成当前步骤，自动进入下一步" aria-label="完成「${esc(step.name)}」，自动进入下一步">
        ${ICON('check')}
      </button>
      <div class="task-main">
        <div class="task-top">
          <span class="task-deal">${esc(task.deal)}</span>
          <span class="flow-tag">${esc(task.flowName)} · 第 ${task.stepIndex + 1}/${task.steps.length} 步</span>
        </div>
        <div class="task-action">${esc(step.name)}</div>
        <div class="task-next">${nextPreviewHTML(task)}</div>
      </div>
      <div class="task-side">
        <button class="time-chip ${st.chipClass}" data-action="time" data-id="${esc(task.id)}" title="点击可以调整到期时间">
          ${ICON('clock')}<span>${esc(st.chipText)}</span>
        </button>
        <div class="${st.subClass}">${esc(st.remainText)}</div>
      </div>
    </article>`;
  }

  function rowCardHTML(task, { extraClass = '' } = {}) {
    const step = task.steps[task.stepIndex];
    const st = taskStatus(task);
    return `<article class="task-card row-card ${extraClass}" data-task="${esc(task.id)}">
      <button class="check" data-action="advance" data-id="${esc(task.id)}" title="点一下完成当前步骤，自动进入下一步" aria-label="完成「${esc(step.name)}」，自动进入下一步">
        ${ICON('check')}
      </button>
      <div class="task-main">
        <div class="task-top">
          <span class="task-action">${esc(step.name)}</span>
          <span class="task-deal">${esc(task.deal)} · 第 ${task.stepIndex + 1}/${task.steps.length} 步</span>
        </div>
        <div class="task-next">${nextPreviewHTML(task)}</div>
      </div>
      <div class="task-side">
        <button class="time-chip ${st.chipClass}" data-action="time" data-id="${esc(task.id)}" title="点击可以调整到期时间">
          ${ICON('clock')}<span>${esc(st.chipText)}</span>
        </button>
        <div class="${st.subClass}">${esc(st.remainText)}</div>
      </div>
    </article>`;
  }

  function reminderRowHTML(r) {
    const recur = r.repeat !== 'once' ? 'recur' : '';
    return `<div class="reminder-row" data-reminder="${esc(r.id)}">
      <button class="check small" data-action="remind" data-id="${esc(r.id)}" title="点一下算完成一次" aria-label="完成提醒「${esc(r.title)}」">
        ${ICON('check')}
      </button>
      <span class="rem-time">${esc(r.time)}</span>
      <span class="rem-title">${esc(r.title)}</span>
      <span class="rem-tag ${recur}">${esc(repeatLabel(r.repeat))}</span>
    </div>`;
  }

  function emptyStateHTML(title, sub, compact = false) {
    return `<div class="empty-state ${compact ? 'compact' : ''}">
      <span class="big-emoji">${ICON('check')}</span>
      <span><b>${esc(title)}</b>${sub ? `<br>${esc(sub)}` : ''}</span>
    </div>`;
  }

  /* ---------------- 渲染 ---------------- */
  function syncTabs() {
    $$('.tab').forEach((btn) => {
      const active = btn.dataset.tab === state.tab;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
    });
    $$('.view').forEach((v) => { v.hidden = v.id !== `view-${state.tab}`; });
  }

  function renderToday() {
    const sorted = sortedTasks();
    const focus = sorted[0] || null;
    const overdueCount = state.tasks.filter((t) => t.due.getTime() < NOW.getTime()).length;

    $('#todayCounts').innerHTML = `<span><b>${state.tasks.length}</b> 件要推进</span><span class="dot"></span><span><b>${state.reminders.length}</b> 条提醒</span>${overdueCount ? `<span class="dot"></span><span class="overdue-txt">${overdueCount} 个已超时</span>` : ''}`;

    const brief = $('#briefStrip');
    const showBrief = state.settings.brief && !state.briefDismissed;
    brief.hidden = !showBrief;
    if (showBrief) {
      let html;
      if (focus) {
        const step = focus.steps[focus.stepIndex];
        const diffMin = (focus.due.getTime() - NOW.getTime()) / 60000;
        const status = diffMin < 0
          ? `，<span class="brief-accent">已超时 ${fmtSpan(-diffMin)}</span>`
          : `，${fmtDueShort(focus.due)} 到期`;
        html = `早上好。今天 <b>${state.tasks.length} 件要推进</b>、<b>${state.reminders.length} 条提醒</b>；最急的是 <b>「${esc(step.name)}」</b>${status}。`;
      } else if (state.reminders.length) {
        html = `早上好。今天没有要推进的任务，<b>${state.reminders.length} 条提醒</b>会按时叫你。`;
      } else {
        html = '早上好。今天没有要推进的任务，也没有提醒，安心收工。';
      }
      $('#briefText').innerHTML = html;
    }

    $('#taskCount').textContent = String(state.tasks.length);
    $('#reminderCount').textContent = String(state.reminders.length);

    const oldFocus = ui.lastFocusId;
    const just = ui.justAdvanced;
    const focusSlot = $('#focusSlot');
    const rows = $('#rowTasks');
    if (focus) {
      const isJust = just === focus.id;
      const entering = !isJust && oldFocus !== undefined && oldFocus !== focus.id;
      focusSlot.innerHTML = focusCardHTML(focus, { extraClass: isJust ? 'just-advanced' : (entering ? 'enter-in' : '') });
      rows.innerHTML = sorted.slice(1).map((t) => rowCardHTML(t, { extraClass: t.id === just ? 'just-advanced' : '' })).join('');
    } else {
      focusSlot.innerHTML = emptyStateHTML('今天没有要推进的任务', '去「全部」看看，或点底部添加一个。');
      rows.innerHTML = '';
    }
    ui.lastFocusId = focus ? focus.id : null;

    const remList = $('#reminderList');
    remList.innerHTML = state.reminders.length
      ? state.reminders.map(reminderRowHTML).join('')
      : '<div class="reminder-empty">今天没有提醒了。</div>';
  }

  function renderAllView() {
    const sorted = sortedTasks();
    $('#allActiveCount').textContent = String(sorted.length);
    $('#allActiveList').innerHTML = sorted.length
      ? sorted.map((t) => rowCardHTML(t)).join('')
      : emptyStateHTML('全部清空了，今天可以收工。', '', true);

    $('#allDoneCount').textContent = String(state.completed.length);
    $('#allDoneList').innerHTML = state.completed.length
      ? state.completed.map((c) => {
          const t = c.task;
          return `<div class="done-row">
            <span class="done-check">${ICON('check')}</span>
            <div class="done-main">
              <div class="done-title">${esc(t.deal)}</div>
              <div class="done-sub">${esc(t.flowName)} · 走完全部 ${t.steps.length} 步 · ${esc(fmtDateTimeShort(c.completedAt))} 完成</div>
            </div>
            <span class="done-tag">已完成</span>
            <button class="restore-btn" data-action="restore" data-id="${esc(t.id)}" title="恢复到进行中（从最后一步重新计时）">恢复</button>
          </div>`;
        }).join('')
      : emptyStateHTML('还没有完成记录。', '完成一个节点或走完一单，会出现在这里。', true);
  }

  function flowCardHTML(f) {
    const total = f.steps.reduce((sum, s) => sum + Number(s.minutes || 0), 0);
    const used = state.tasks.filter((t) => t.flowId === f.id).length;
    const steps = f.steps.map((s, i) => `${i === 0 ? '' : `<span class="step-arrow">${ICON('arrow-right')}</span>`}<span class="step-pill"><span class="n">${i + 1}</span><span class="sname">${esc(s.name)}</span><span class="sdur">${fmtDuration(s.minutes)}</span></span>`).join('');
    return `<article class="flow-card" data-flow="${esc(f.id)}">
      <div class="flow-card-top">
        <div class="flow-title-wrap">
          <h3>${esc(f.name)} ${used ? `<span class="flow-badge">${used} 个任务在用</span>` : ''}</h3>
          <div class="flow-meta">共 ${f.steps.length} 步 · 全程约 ${fmtDuration(total)}</div>
        </div>
        <button class="flow-edit-btn" data-edit-flow="${esc(f.id)}" title="编辑步骤、顺序和时长">${ICON('pen')}编辑</button>
      </div>
      <div class="flow-steps">${steps}<span class="step-arrow">${ICON('arrow-right')}</span><span class="step-end">完成</span></div>
    </article>`;
  }

  function renderFlows() {
    $('#flowCount').textContent = String(state.flows.length);
    $('#flowList').innerHTML = state.flows.map(flowCardHTML).join('');
    $('#flowEmpty').hidden = state.flows.length > 0;
  }

  function renderAll() {
    syncTabs();
    renderToday();
    renderAllView();
    renderFlows();
    renderMiniCards();
    if (document.body.classList.contains('anno-mode')) refreshAnnotationsSoon();
  }

  function setTab(tab) {
    if (!['today', 'all', 'flows'].includes(tab)) return;
    const target = $(`#view-${tab}`);
    if (!target) return;
    state.tab = tab;
    $$('.view').forEach((v) => {
      v.hidden = v !== target;
      v.classList.remove('swap-in');
    });
    target.scrollTop = 0;
    void target.offsetWidth;
    target.classList.add('swap-in');
    renderAll();
  }

  /* ---------------- 核心动作：一键流转 ---------------- */
  function clearJustAdvanced() {
    if (ui.justTimer) clearTimeout(ui.justTimer);
    ui.justTimer = null;
    ui.justAdvanced = null;
  }

  function advanceTask(id) {
    const task = state.tasks.find((t) => t.id === id);
    if (!task) return;
    const snap = captureSnapshot();
    const idx = task.stepIndex;
    const step = task.steps[idx];
    const next = task.steps[idx + 1];
    if (next) {
      task.stepIndex = idx + 1;
      task.due = addMin(NOW, next.minutes);
      clearJustAdvanced();
      ui.justAdvanced = task.id;
      ui.justTimer = setTimeout(() => {
        if (ui.justAdvanced === task.id) ui.justAdvanced = null;
      }, 950);
      renderAll();
      showActionToast({
        titleHTML: `已完成「${esc(step.name)}」 <span class="tstep">→ 下一步：${esc(next.name)}</span>`,
        sub: `已自动开始计时 · ${fmtDueShort(task.due)} 到期（给 ${fmtDuration(next.minutes)}）`,
        undo: true, snapshot: snap, duration: 6000,
      });
    } else {
      state.tasks = state.tasks.filter((t) => t.id !== id);
      state.completed.unshift({ task: clone(task), completedAt: new Date(NOW.getTime()) });
      clearJustAdvanced();
      renderAll();
      showActionToast({
        titleHTML: `「${esc(step.name)}」完成，<span class="tstep">${esc(task.deal)}</span> 走完了整个流程`,
        sub: '已归档到「全部 → 已完成」 · 随时可以恢复',
        undo: true, snapshot: snap, duration: 6000,
      });
    }
  }

  function completeReminder(id) {
    const idx = state.reminders.findIndex((r) => r.id === id);
    if (idx < 0) return;
    const r = state.reminders[idx];
    const snap = captureSnapshot();
    state.reminders.splice(idx, 1);
    let sub;
    if (r.repeat === 'once') sub = '已从今天的提醒中移除';
    else sub = `下次提醒：${fmtDueShort(nextReminderDate(r))}（${repeatLabel(r.repeat)}）`;
    renderAll();
    showActionToast({
      titleHTML: r.repeat === 'once' ? `提醒「${esc(r.title)}」已完成` : `提醒「${esc(r.title)}」完成一次`,
      sub, undo: true, snapshot: snap, duration: 6000,
    });
  }

  function restoreCompleted(id) {
    const idx = state.completed.findIndex((c) => c.task.id === id);
    if (idx < 0) return;
    const entry = state.completed[idx];
    const snap = captureSnapshot();
    state.completed.splice(idx, 1);
    const task = clone(entry.task);
    const last = task.steps[task.steps.length - 1];
    task.stepIndex = task.steps.length - 1;
    task.due = addMin(NOW, last.minutes);
    state.tasks.push(task);
    clearJustAdvanced();
    renderAll();
    showActionToast({
      titleHTML: `「${esc(task.deal)}」已恢复到进行中`,
      sub: `回到最后一步「${esc(last.name)}」，给 ${fmtDuration(last.minutes)} 重新计时`,
      undo: true, snapshot: snap, duration: 5000,
    });
  }

  /* ---------------- 桌面待办卡片 / 托盘待办卡片 ---------------- */
  function miniTaskHTML(task, rank) {
    const idx = task.stepIndex;
    const step = task.steps[idx];
    const next = task.steps[idx + 1];
    const st = taskStatus(task);
    const nextHTML = next
      ? `<span class="dk-next-label">下一步</span><b>${esc(next.name)}</b><span class="dk-give">给 ${fmtDuration(next.minutes)}</span>`
      : `<span class="dk-next-label">下一步</span><b class="dk-end">完成并归档</b>`;
    const chipText = st.overdue ? `超时${fmtSpan(-st.diff).replace(/ /g, '')}` : st.chipText;
    return `<article class="dk-task${rank === 1 ? ' is-first' : ''}${ui.justAdvanced === task.id ? ' is-just' : ''}" data-dk-task="${task.id}">
      <button class="check ${rank === 1 ? 'big' : 'small'}" data-action="advance" data-id="${task.id}" aria-label="完成「${esc(step.name)}」，进入下一步"><svg class="i"><use href="#i-check"/></svg></button>
      <div class="dk-main">
        <div class="dk-task-top">
          <span class="dk-rank" title="优先级 ${rank}">P${rank}</span>
          <span class="dk-deal">${esc(task.deal)}</span>
          <span class="time-chip ${st.chipClass}" title="${esc(st.remainText)}">${esc(chipText)}</span>
        </div>
        <div class="dk-step">${esc(step.name)}</div>
        <div class="dk-next">${nextHTML}</div>
      </div>
    </article>`;
  }

  function renderMiniCards() {
    const sorted = sortedTasks();
    const overdue = state.tasks.filter((t) => t.due.getTime() < NOW.getTime()).length;
    let summary = '今天都清空了';
    if (sorted.length) {
      summary = `${state.tasks.length} 件要推进${overdue ? ` · ${overdue} 个已超时` : ''}`;
      if (state.reminders.length) summary += ` · ${state.reminders.length} 条提醒`;
    } else if (state.reminders.length) {
      summary = `没有要推进的任务 · ${state.reminders.length} 条提醒`;
    }
    const listHTML = sorted.length
      ? sorted.map((task, i) => miniTaskHTML(task, i + 1)).join('')
      : `<div class="dk-empty"><b>今天清空了</b><span>没有要推进的流程任务，安心收工。</span></div>`;
    $('#deskList').innerHTML = listHTML;
    $('#trayList').innerHTML = listHTML;
    $('#deskSummary').textContent = summary;
    $('#traySummary').textContent = summary;
    const badge = $('#trayTaskCount');
    badge.textContent = String(state.tasks.length);
    badge.hidden = state.tasks.length === 0;
  }

  /* ---------------- 时间胶囊改期 ---------------- */
  function closeTimePop() {
    const pop = $('.time-pop');
    if (pop) pop.remove();
  }

  function openTimePop(taskId, anchor) {
    closeTimePop();
    const task = state.tasks.find((t) => t.id === taskId);
    if (!task) return;
    const step = task.steps[task.stepIndex];
    const base = new Date(Math.max(task.due.getTime(), NOW.getTime()));
    const plusHour = addMin(base, 60);
    const tomorrow = new Date(NOW.getFullYear(), NOW.getMonth(), NOW.getDate() + 1, 10, 0, 0, 0);
    const reset = addMin(NOW, step.minutes);
    const pop = document.createElement('div');
    pop.className = 'time-pop';
    pop.innerHTML = `
      <button type="button" data-time-action="hour">延后 1 小时<span>${esc(fmtDueShort(plusHour))}</span></button>
      <button type="button" data-time-action="tomorrow">改到明天 10:00<span>${esc(fmtDueShort(tomorrow))}</span></button>
      <button type="button" data-time-action="reset">按当前步骤重新计时<span>${esc(fmtDueShort(reset))}</span></button>`;
    document.body.appendChild(pop);
    const r = anchor.getBoundingClientRect();
    const pr = pop.getBoundingClientRect();
    let left = Math.min(window.innerWidth - pr.width - 10, Math.max(10, r.right - pr.width));
    let top = r.bottom + 7;
    if (top + pr.height > window.innerHeight - 10) top = Math.max(10, r.top - pr.height - 7);
    pop.style.left = `${left}px`;
    pop.style.top = `${top}px`;
    pop.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-time-action]');
      if (!btn) return;
      applyTimeChange(taskId, btn.dataset.timeAction);
      closeTimePop();
    });
  }

  function applyTimeChange(taskId, action) {
    const task = state.tasks.find((t) => t.id === taskId);
    if (!task) return;
    const step = task.steps[task.stepIndex];
    const snap = captureSnapshot();
    if (action === 'hour') {
      task.due = addMin(new Date(Math.max(task.due.getTime(), NOW.getTime())), 60);
    } else if (action === 'tomorrow') {
      task.due = new Date(NOW.getFullYear(), NOW.getMonth(), NOW.getDate() + 1, 10, 0, 0, 0);
    } else {
      task.due = addMin(NOW, step.minutes);
    }
    clearJustAdvanced();
    renderAll();
    showActionToast({
      titleHTML: `已改期：<span class="tstep">${esc(task.deal)}</span>`,
      sub: `新的到期时间：${fmtDueShort(task.due)} · 当前步骤「${step.name}」`,
      undo: true, snapshot: snap, duration: 5000,
    });
  }

  /* ---------------- 流程编辑 ---------------- */
  function setEditorError(msg) {
    const el = $('#editorError');
    el.textContent = msg || '';
    el.hidden = !msg;
  }

  function renderStepRows(focusIndex = -1) {
    if (!ui.editor) return;
    const steps = ui.editor.steps;
    const rows = $('#stepRows');
    rows.innerHTML = steps.map((s, i) => {
      const options = DURATION_OPTIONS.slice();
      if (!options.includes(Number(s.minutes))) options.push(Number(s.minutes));
      const optsHTML = options.sort((a, b) => a - b).map((m) => `<option value="${m}" ${Number(s.minutes) === m ? 'selected' : ''}>${fmtDuration(m)}</option>`).join('');
      return `<div class="step-edit-row" data-index="${i}">
        <span class="step-num">${i + 1}</span>
        <input class="step-name-input" data-step-field="name" value="${esc(s.name)}" maxlength="20" placeholder="这一步要做什么" autocomplete="off" aria-label="第 ${i + 1} 步名称">
        <select class="duration-select" data-step-field="minutes" aria-label="第 ${i + 1} 步默认时长">${optsHTML}</select>
        <button class="row-icon-btn up" data-step-action="up" title="上移（变成更早的一步）" aria-label="第 ${i + 1} 步上移" ${i === 0 ? 'disabled' : ''}>${ICON('arrow-up')}</button>
        <button class="row-icon-btn down" data-step-action="down" title="下移（变成更晚的一步）" aria-label="第 ${i + 1} 步下移" ${i === steps.length - 1 ? 'disabled' : ''}>${ICON('arrow-down')}</button>
        <button class="row-icon-btn del" data-step-action="del" title="${steps.length <= 1 ? '至少保留一步' : '删除这一步'}" aria-label="删除第 ${i + 1} 步" ${steps.length <= 1 ? 'disabled' : ''}>${ICON('trash')}</button>
      </div>`;
    }).join('');
    if (focusIndex >= 0) {
      const input = rows.querySelector(`.step-edit-row[data-index="${focusIndex}"] .step-name-input`);
      if (input) {
        requestAnimationFrame(() => {
          input.focus();
          input.select();
        });
      }
    }
  }

  function openFlowEditor(flowId, { silent = false } = {}) {
    const existing = flowId ? state.flows.find((f) => f.id === flowId) : null;
    if (flowId && !existing) return;
    ui.editor = existing
      ? { mode: 'edit', flowId: existing.id, name: existing.name, steps: clone(existing.steps) }
      : { mode: 'new', flowId: null, name: '', steps: [{ name: '第一步', minutes: 1440 }] };
    ui.flowEditorOpen = true;
    $('#flowModalEyebrow').textContent = existing ? '编辑流程' : '新建流程';
    $('#flowNameInput').value = ui.editor.name;
    $('#deleteFlowBtn').hidden = !existing;
    setEditorError('');
    renderStepRows();
    openLayer($('#flowLayer'));
    if (!silent) {
      setTimeout(() => {
        const input = $('#flowNameInput');
        if (input) { input.focus(); input.select(); }
      }, 220);
    }
    refreshAnnotationsSoon();
  }

  function closeFlowEditor() {
    closeLayer($('#flowLayer'));
    ui.flowEditorOpen = false;
    ui.editor = null;
    refreshAnnotationsSoon();
  }

  function saveFlowEditor() {
    if (!ui.editor) return;
    const name = String(ui.editor.name || '').trim();
    const steps = ui.editor.steps.map((s) => ({ name: String(s.name || '').trim(), minutes: Number(s.minutes) }));
    if (!name) return setEditorError('先给流程起个名字，例如「年度续约流程」。');
    if (!steps.length) return setEditorError('至少保留一步。');
    if (steps.some((s) => !s.name)) return setEditorError('每一步都要写清楚要做什么。');
    if (steps.some((s) => !Number.isFinite(s.minutes) || s.minutes <= 0)) return setEditorError('每步的默认时长需要大于 0。');
    const mode = ui.editor.mode;
    const flowId = ui.editor.flowId;
    const snap = captureSnapshot();
    if (mode === 'new') {
      state.flows.push({ id: `flow-${Date.now()}`, name, steps });
    } else {
      const flow = state.flows.find((f) => f.id === flowId);
      if (flow) { flow.name = name; flow.steps = steps; }
    }
    closeFlowEditor();
    renderAll();
    showActionToast({
      titleHTML: `流程「${esc(name)}」已保存`,
      sub: '之后新建的任务按新步骤走；进行中的任务继续用它创建时的步骤',
      undo: true, snapshot: snap, duration: 5500,
    });
  }

  function deleteFlowEditor() {
    if (!ui.editor || ui.editor.mode !== 'edit') return;
    const flow = state.flows.find((f) => f.id === ui.editor.flowId);
    if (!flow) return;
    const name = flow.name;
    const snap = captureSnapshot();
    state.flows = state.flows.filter((f) => f.id !== flow.id);
    closeFlowEditor();
    renderAll();
    showActionToast({
      titleHTML: `已删除流程「${esc(name)}」`,
      sub: '用它创建的任务不受影响，仍按原来的步骤继续走',
      undo: true, snapshot: snap, duration: 5500,
    });
  }

  /* ---------------- 添加任务/提醒 ---------------- */
  function setAddError(msg) {
    const el = $('#addError');
    el.textContent = msg || '';
    el.hidden = !msg;
  }

  function syncModeChips() {
    $$('#modeChips .mode-chip').forEach((chip) => {
      chip.classList.toggle('selected', chip.dataset.mode === ui.add.mode);
    });
  }

  function renderAddFields() {
    const wrap = $('#addFields');
    const submit = $('#addSubmitBtn');
    if (ui.add.mode === 'flow') {
      if (!state.flows.length) {
        wrap.innerHTML = '<div class="add-empty-flows">还没有可用流程。请先去「流程」页新建一个，或切换到「普通提醒」。</div>';
        submit.disabled = true;
        return;
      }
      let flow = state.flows.find((f) => f.id === ui.add.flowId);
      if (!flow) { flow = state.flows[0]; ui.add.flowId = flow.id; }
      const first = flow.steps[0];
      wrap.innerHTML = `
        <div class="add-field-row">
          <label>用哪个流程</label>
          <select class="add-select grow" id="addFlowSelect" aria-label="选择流程">
            ${state.flows.map((f) => `<option value="${esc(f.id)}" ${f.id === flow.id ? 'selected' : ''}>${esc(f.name)}（${f.steps.length} 步）</option>`).join('')}
          </select>
          <span class="add-preview">从第 1 步开始</span>
        </div>
        <div class="add-field-row">
          <label>第一步</label>
          <span class="add-first-step">${esc(first.name)} <b>给 ${fmtDuration(first.minutes)}</b></span>
          <span class="add-preview">后面的步骤自动排好</span>
        </div>`;
      submit.disabled = false;
    } else {
      wrap.innerHTML = `
        <div class="add-field-row">
          <label>提醒时间</label>
          <input type="time" class="add-time" id="addTime" value="${esc(ui.add.time)}" aria-label="提醒时间">
          <select class="add-select" id="addRepeat" aria-label="重复方式">
            <option value="once" ${ui.add.repeat === 'once' ? 'selected' : ''}>只提醒一次</option>
            <option value="daily" ${ui.add.repeat === 'daily' ? 'selected' : ''}>每天</option>
            <option value="workdays" ${ui.add.repeat === 'workdays' ? 'selected' : ''}>每个工作日</option>
          </select>
          <span class="add-preview">到点弹 Windows 通知</span>
        </div>`;
      submit.disabled = false;
    }
  }

  function openAddModal({ flowId = null, title = '' } = {}) {
    ui.add = {
      mode: state.flows.length ? 'flow' : 'remind',
      flowId: (flowId && state.flows.find((f) => f.id === flowId)?.id) || state.flows[0]?.id || null,
      time: '17:30',
      repeat: 'once',
    };
    $('#addTitleInput').value = title;
    setAddError('');
    syncModeChips();
    renderAddFields();
    openLayer($('#addLayer'));
    setTimeout(() => { const input = $('#addTitleInput'); if (input) input.focus(); }, 230);
  }

  function closeAddModal() {
    closeLayer($('#addLayer'));
  }

  function submitAdd() {
    const titleInput = $('#addTitleInput');
    const title = titleInput.value.trim();
    if (!title) {
      setAddError('先写一下要做什么，例如「给周经理发方案」。');
      titleInput.focus();
      return;
    }
    const snap = captureSnapshot();
    if (ui.add.mode === 'flow') {
      const flow = state.flows.find((f) => f.id === ui.add.flowId);
      if (!flow) {
        setAddError('还没有可用流程。请先去「流程」页新建一个，或切换到「普通提醒」。');
        return;
      }
      const steps = clone(flow.steps);
      const task = {
        id: `t${++ui.idSeq}`, deal: title, flowId: flow.id, flowName: flow.name,
        steps, stepIndex: 0, due: addMin(NOW, steps[0].minutes),
      };
      state.tasks.push(task);
      closeAddModal();
      state.tab = 'today';
      setTab('today');
      showActionToast({
        titleHTML: `已添加「${esc(title)}」`,
        sub: `第一步：${steps[0].name} · 给 ${fmtDuration(steps[0].minutes)}，${fmtDueShort(task.due)} 到期`,
        undo: true, snapshot: snap, duration: 6000,
      });
    } else {
      const time = /^\d{2}:\d{2}$/.test(ui.add.time) ? ui.add.time : '17:30';
      const reminder = { id: `r${++ui.idSeq}`, title, time, repeat: ui.add.repeat };
      state.reminders.push(reminder);
      closeAddModal();
      state.tab = 'today';
      setTab('today');
      showActionToast({
        titleHTML: `已添加提醒「${esc(title)}」`,
        sub: `${time} · ${repeatLabel(reminder.repeat)} · 到点弹 Windows 通知`,
        undo: true, snapshot: snap, duration: 6000,
      });
    }
  }

  /* ---------------- 设置 / 窗口 / 托盘 ---------------- */
  function applySettingsToDOM() {
    $$('.switch').forEach((sw) => {
      const key = sw.dataset.setting;
      sw.setAttribute('aria-checked', String(Boolean(state.settings[key])));
    });
  }

  function isTrayCardOpen() { return $('#trayCard').classList.contains('show'); }
  function hideTrayCard() {
    $('#trayCard').classList.remove('show');
    $('#trayApp').classList.remove('active');
    $('#trayChevron').classList.remove('active');
  }
  function showTrayCard() {
    closeTimePop();
    renderMiniCards();
    $('#trayCard').classList.add('show');
    $('#trayApp').classList.add('active');
    $('#trayChevron').classList.add('active');
  }
  function toggleTrayCard() {
    if (isTrayCardOpen()) hideTrayCard();
    else showTrayCard();
  }

  function updateDeskCardUI() {
    const on = Boolean(state.settings.desktopCard);
    document.body.classList.toggle('has-desk-card', on);
    document.body.classList.toggle('win-max', ui.winState === 'max');
    const btn = $('#btnPinDesk');
    if (!btn) return;
    btn.classList.toggle('active', on);
    btn.setAttribute('aria-pressed', String(on));
    const tip = on ? '已在桌面显示今日卡片（点击取消）' : '钉到桌面（显示今日卡片）';
    btn.title = tip;
    btn.setAttribute('aria-label', tip);
  }

  function updateWindowUI() {
    const hidden = ui.winState === 'min' || ui.winState === 'tray';
    $('#winFit').classList.toggle('minimized', hidden);
    $('#taskbarApp').classList.toggle('minimized', hidden);
    const isMax = ui.winState === 'max';
    $('#maxIcon use').setAttribute('href', isMax ? '#i-restore' : '#i-max');
    $('#btnMax').title = isMax ? '向下还原' : '最大化';
    $('#btnMax').setAttribute('aria-label', isMax ? '向下还原' : '最大化');
    $('#taskbarApp').title = hidden ? '流转 — 点击恢复窗口' : '流转 — 点击最小化';
  }

  function layout() {
    const stage = $('#stage');
    const fit = $('#winFit');
    const win = $('#appWindow');
    const rect = stage.getBoundingClientRect();
    const availW = Math.max(280, rect.width - 32);
    const availH = Math.max(200, rect.height - 16);
    let scale;
    if (ui.winState === 'max') scale = Math.min(availW / 1120, availH / 700, 1.38);
    else scale = Math.min(1, availW / 1120, availH / 700);
    scale = Math.max(0.32, scale);
    ui.scale = scale;
    fit.style.width = `${1120 * scale}px`;
    fit.style.height = `${700 * scale}px`;
    win.style.transform = `scale(${scale})`;
    scheduleAnnoDraw();
  }

  function restoreWindow() {
    ui.winState = 'normal';
    hideTrayCard();
    updateWindowUI();
    updateDeskCardUI();
    layout();
  }

  function minimizeWindow() {
    if (ui.winState === 'min') return;
    ui.winState = 'min';
    hideTrayCard();
    closeTimePop();
    updateWindowUI();
    updateDeskCardUI();
    layout();
  }

  function toggleMaximize() {
    if (ui.winState === 'min' || ui.winState === 'tray') return;
    ui.winState = ui.winState === 'max' ? 'normal' : 'max';
    updateWindowUI();
    updateDeskCardUI();
    layout();
  }

  function closeToTray() {
    ui.winState = 'tray';
    hideTrayCard();
    closeTimePop();
    updateWindowUI();
    updateDeskCardUI();
    layout();
    showSimpleToast('已收起到托盘，计时继续', state.settings.desktopCard ? '桌面卡片还在左侧 · 单击托盘图标看今日卡片' : '单击托盘图标看今日待办卡片，双击卡片打开主窗口', 3600);
  }

  function openFromMiniCard(e) {
    if (e.target.closest('button')) return;
    hideTrayCard();
    leaveAnnoForFreeUse();
    restoreWindow();
    setTab('today');
  }

  function previewDesktopCard() {
    leaveAnnoForFreeUse();
    if (ui.winState === 'tray' && !isTrayCardOpen()) {
      restoreWindow();
      setTab('today');
      return;
    }
    hideTrayCard();
    if (!state.settings.desktopCard) {
      state.settings.desktopCard = true;
      applySettingsToDOM();
    }
    setTab('today');
    ui.winState = 'tray';
    updateWindowUI();
    updateDeskCardUI();
    layout();
    showSimpleToast('桌面卡片已钉在桌面左侧', '点圆圈直接完成 · 双击卡片打开主窗口', 3200);
  }

  function previewTrayCard() {
    leaveAnnoForFreeUse();
    toggleTrayCard();
  }

  function toggleDesktopCard() {
    const next = !state.settings.desktopCard;
    state.settings.desktopCard = next;
    applySettingsToDOM();
    updateDeskCardUI();
    layout();
    showSimpleToast(
      next ? '已钉到桌面' : '已从桌面取消卡片',
      next ? '今日待办按优先级显示在桌面左侧，双击卡片可打开主窗口' : '需要时点窗口右上角的图钉再钉上',
      3000
    );
  }

  function openDrawer() { openLayer($('#drawerLayer')); }
  function closeDrawer() { closeLayer($('#drawerLayer')); }

  /* ---------------- 系统通知预览 ---------------- */
  function hideSysToast() {
    $('#sysToast').classList.remove('show');
    if (ui.sysTimer) clearTimeout(ui.sysTimer);
    ui.sysTimer = null;
  }

  function showSysToast() {
    const sorted = sortedTasks();
    const focus = sorted[0] || null;
    const overdueCount = state.tasks.filter((t) => t.due.getTime() < NOW.getTime()).length;
    $('#sysToastTime').textContent = hhmm(NOW);
    let title;
    let body;
    if (focus) {
      const step = focus.steps[focus.stepIndex];
      title = `早上好，今天有 ${state.tasks.length} 个节点要推进`;
      const diffMin = (focus.due.getTime() - NOW.getTime()) / 60000;
      const status = diffMin < 0
        ? `<b>已超时 ${fmtSpan(-diffMin)}</b>`
        : `${fmtDueShort(focus.due)} 到期`;
      body = `${overdueCount ? `有 <b>${overdueCount} 个节点已超时</b>。` : ''}最急的是「${esc(focus.deal)}」走到「${esc(step.name)}」，${status}。${state.reminders.length ? `今天还有 ${state.reminders.length} 条提醒。` : ''}`;
    } else if (state.reminders.length) {
      title = '早上好，今天没有要推进的节点';
      body = `今天有 ${state.reminders.length} 条提醒，到点会弹通知。`;
    } else {
      title = '早上好，今天都清空了';
      body = '没有要推进的节点，也没有提醒。安心收工。';
    }
    $('#sysToastTitle').textContent = title;
    $('#sysToastBody').innerHTML = body;
    $('#sysToast').classList.add('show');
    if (ui.sysTimer) clearTimeout(ui.sysTimer);
    ui.sysTimer = setTimeout(hideSysToast, 14000);
  }

  /* ---------------- 交互标注 ---------------- */
  const ANNOT_SCENES = {
    today: {
      title: '今天页 · 交互标注',
      subtitle: '虚线把界面元素和右侧说明连起来；左侧原型仍可点击。',
      items: [
        {
          n: 1, title: '窗口按钮与标题栏', selector: '.win-controls',
          paras: [
            ['操作', '最小化到任务栏 / 最大化 / × 关闭。拖动标题栏移动窗口，双击标题栏也可最大化。'],
            ['逻辑', '× 默认关闭到系统托盘（可改），计时和提醒不停；点托盘或任务栏图标恢复。悬停亮浅底、× 变红，按下缩到 96%。', 'motion'],
          ],
        },
        {
          n: 2, title: '只留三个页签', selector: '.tabs',
          paras: [
            ['作用', '今天 / 全部 / 流程。打开永远先看「今天」；另外两页只负责补看全部和处理流程模板，不做看板、日历、四象限。'],
            ['动效', '切换时当前页签成白底小卡片，内容 180ms 淡入上滑，一眼知道自己在哪。', 'motion'],
          ],
        },
        {
          n: 3, title: '今天：一屏看完', selector: '.today-head',
          paras: [
            ['作用', '清单只回答三件事：现在做什么、下一步做什么、什么时候到期。最急的自动排到第一并放大，其余收成紧凑行。'],
            ['逻辑', '按到期时间自动排序；没有要推进的任务时显示空状态，提醒区仍然保留。'],
          ],
        },
        {
          n: 4, title: '晨间简报', selector: '.brief-strip',
          paras: [
            ['作用', '每天第一次打开时，这里和 Windows 系统通知同时汇总：今天几个节点、几条提醒、最急哪一件。'],
            ['交互', '点任务直接开始，点右边 × 收起；完成或改期后简报会同步更新。'],
          ],
        },
        {
          n: 5, title: '唯一的主动作：点一下大圆点', selector: '.focus-card .check.big',
          paras: [
            ['操作', '点一下 = 完成当前步骤 → 自动进入下一步 → 按下一步的默认时长重新计时。没有确认弹窗，也不用选菜单。'],
            ['动效', '圆点悬停变实心绿、按下回弹；卡片轻闪并自动重排，底部浮出 6 秒「撤销」。', 'motion'],
          ],
        },
        {
          n: 6, title: '下一步预告', selector: '.focus-card .task-next',
          paras: [
            ['作用', '点击之前就告诉你下一步做什么、给多久（这里是「提交报价审批 · 给 1 天」）。点完后它变成当前步骤，新的下一步又接在后面。'],
            ['逻辑', '最后一步会显示「完成并归档」，点完直接进「全部 → 已完成」，不会多问一句。'],
          ],
        },
        {
          n: 7, title: '时间胶囊与到期', selector: '.focus-card .task-side',
          paras: [
            ['操作', '显示到期时间和剩余 / 超时；超时变琥珀色并自动置顶。点时间胶囊可「延后 1 小时 / 改到明天 10:00 / 按当前步骤重新计时」。'],
            ['逻辑', '正式客户端每 30 秒刷新一次显示，不跳秒；超时不会打断你，只变颜色和排到最上面。'],
          ],
        },
        {
          n: 8, title: '普通提醒混在今天', selector: '#reminderList',
          paras: [
            ['作用', '提醒任务不需要流程：到点弹 Windows 通知。点圆圈算完成一次；重复提醒自动排下一次（例如每个工作日 17:30）。'],
            ['逻辑', '与流程任务共用同一个清单和「点圆圈」手势，不用学两套操作。'],
          ],
        },
        {
          n: 9, title: '底部添加栏', selector: '#quickAddBtn',
          paras: [
            ['操作', '只用一个输入框添加：输入做什么，选「按流程推进」或「普通提醒」，回车保存。按流程会从第 1 步开始，后面自动排好。'],
            ['逻辑', '正式客户端快捷键 Ctrl + N；原型里直接按 N 也可以。Esc 取消。', 'motion'],
          ],
        },
      ],
    },
    flow: {
      title: '流程编辑 · 交互标注',
      subtitle: '一张有序清单就是一个流程：改顺序，就是改下一步。',
      items: [
        {
          n: 1, title: '窗口按钮仍然可用', selector: '.win-controls',
          paras: [
            ['操作', '最小化 / 最大化 / 关闭到托盘。'],
            ['逻辑', '关闭后计时和提醒继续；正在编辑的内容需要点「保存」才生效。'],
          ],
        },
        {
          n: 2, title: '流程名称', selector: '#flowNameInput',
          paras: [
            ['作用', '给流程起个一眼能懂的名字，例如「年度续约流程」；新建任务时在下拉框里选它。'],
            ['逻辑', '重命名不影响已经创建的任务，它们保留自己的步骤快照。'],
          ],
        },
        {
          n: 3, title: '步骤清单：顺序就是「下一步」', selector: '#stepRows',
          paras: [
            ['作用', '每一行是一步。做完这一行，自动进入下一行；最后一行做完，任务归档。想改下一步，只要把对应行上移或下移。'],
            ['逻辑', '没有箭头连线、条件分支或画布；销售流程保持一条直线，学习和修改成本最低。'],
          ],
        },
        {
          n: 4, title: '调整顺序 / 删除一步', selector: '#stepRows .step-edit-row:first-child .row-icon-btn.down',
          paras: [
            ['操作', '每行右边有 ↑ ↓ 和删除。上移让这一步更早发生，下移让它更晚发生；下一步关系自动跟着变。'],
            ['动效', '行移动 180ms 滑动重排；至少保留一步时删除按钮才可用；误删可在保存后的 5.5 秒内撤销。', 'motion'],
          ],
        },
        {
          n: 5, title: '每步默认时长', selector: '#stepRows .step-edit-row:first-child .duration-select',
          paras: [
            ['作用', '30 分钟到 1 周任选。任务点完上一步后，下一步的到期时间 = 点击时刻 + 这里的时长。'],
            ['逻辑', '超时变琥珀色并自动置顶；到时仍可点时间胶囊临时改期，不改流程默认值。'],
          ],
        },
        {
          n: 6, title: '添加一步', selector: '#addStepBtn',
          paras: [
            ['操作', '点一下就多一行，默认 1 天，可以马上改名或改时长。'],
            ['逻辑', '新增行在最后；如果想让它更早发生，用 ↑ 移到想要的位置即可。'],
          ],
        },
        {
          n: 7, title: '保存只影响以后新建的任务', selector: '.flow-modal-foot',
          paras: [
            ['逻辑', '保存后新任务按新流程走；正在进行中的任务继续用它创建时的步骤，不会被中途改乱。删除流程也不会删除已创建的任务。'],
            ['动效', '保存后弹窗滑出，底部浮出带「撤销」的结果提示。', 'motion'],
          ],
        },
      ],
    },
    desktop: {
      title: '桌面卡片 · 交互标注',
      subtitle: '钉在桌面上的今日待办：点圆圈直接推进，双击卡片打开主窗口。',
      items: [
        {
          n: 1, title: '钉在桌面的今日卡片', selector: '#deskCard',
          paras: [
            ['作用', '不打开主窗口，也能看到今天要推进的事。点主窗口右上角的图钉、卡片上的「钉在桌面」或设置里的「在桌面显示今日卡片」随时取消；再点图钉或设置可钉回。'],
            ['逻辑', '窗口打开时卡片留在桌面左侧，窗口自动让出位置；最大化时暂时收起；最小化或关闭到托盘后，卡片仍留在桌面上。'],
          ],
        },
        {
          n: 2, title: '优先级：最急的排最上面', selector: '#deskCard .dk-summary',
          paras: [
            ['作用', '只列今天要推进的流程任务，按优先级从上到下排：已超时最优先，其余按到期时间从早到晚。'],
            ['逻辑', 'P1、P2、P3 是顺序编号；完成一条就自动重排，下一条顶上来。下方仍会汇总今天的提醒条数。'],
          ],
        },
        {
          n: 3, title: '第一件自动放大', selector: '#deskCard .dk-task.is-first',
          paras: [
            ['作用', '最该先做的那一件放大显示：当前步骤、下一步做什么、给多久，一眼全部看到；其余事项收成紧凑行。'],
            ['动效', '完成后卡片自动重排：新置顶项淡入，其余行轻滑补位，不需要手动刷新。', 'motion'],
          ],
        },
        {
          n: 4, title: '点一下大圆圈，直接推进', selector: '#deskCard .dk-task.is-first .check.big',
          paras: [
            ['操作', '单击圆圈 = 完成当前步骤 → 自动进入下一步 → 按下一步默认时长重新计时。不用先打开主窗口，也没有确认弹窗。'],
            ['动效', '悬停变实心绿、按下回弹；圆点转一圈，屏幕底部浮出 6 秒「撤销」条。', 'motion'],
          ],
        },
        {
          n: 5, title: '下一步预告就在眼前', selector: '#deskCard .dk-task.is-first .dk-next',
          paras: [
            ['作用', '点之前就告诉你下一步做什么、给多久（这里是「提交报价审批 · 给 1 天」）；最后一步显示「完成并归档」。'],
            ['逻辑', '点完后，这一步变成当前步骤，新的下一步接在后面；整条流程与主窗口完全同步。'],
          ],
        },
        {
          n: 6, title: '超时和到期时间一眼看到', selector: '#deskCard .dk-task.is-first .time-chip',
          paras: [
            ['作用', '已超时用琥珀色标出并排到最前；其余直接显示今天/明天的到期时刻，如「今天 16:30」。'],
            ['逻辑', '桌面卡片上时间胶囊只读，避免误触改期；要改期请双击卡片打开主窗口，再点时间胶囊操作。'],
          ],
        },
        {
          n: 7, title: '两个手势：点圆圈 / 双击卡片', selector: '#deskCard .dk-foot',
          paras: [
            ['操作', '点圆圈 = 完成当前步骤；双击卡片任意非按钮区域 = 打开主窗口并回到「今天」。'],
            ['逻辑', '单击卡片空白处不跳转，避免误触；双击圆圈也不会触发打开窗口。'],
          ],
        },
        {
          n: 8, title: '和托盘、主窗口是一套数据', selector: '#trayApp',
          paras: [
            ['逻辑', '桌面卡片、托盘卡片、主窗口共用同一份任务：在任何一处完成或撤销，另外两处同时更新；计时在后台继续跑。'],
            ['操作', '单击托盘图标可再弹出托盘卡片；主窗口收起到任务栏后，点任务栏图标也能恢复。'],
          ],
        },
      ],
    },
    tray: {
      title: '托盘卡片 · 交互标注',
      subtitle: '单击托盘图标弹出可交互的待办卡片：点圆圈完成，双击卡片打开主程序。',
      items: [
        {
          n: 1, title: '单击托盘图标：弹出 / 收起卡片', selector: '#trayApp',
          paras: [
            ['操作', '单击托盘里的「流」图标，弹出或收起今日待办卡片；角标数字是今天未完成的事项数。'],
            ['逻辑', '不再弹「程序还在后台运行」的提示，托盘单击直接给一张能操作的待办卡片；点旁边的小箭头也有同样效果。'],
          ],
        },
        {
          n: 2, title: '托盘卡片：今天的事项按优先级排', selector: '#trayCard',
          paras: [
            ['作用', '列出今天要推进的全部事项，按优先级排序：已超时最优先，其余到期越早越靠前。每条显示当前步骤、下一步和给多久。'],
            ['逻辑', '卡片高度随事项数量自适应，超过约 4 条可在卡片内滚动；没有要推进的事项时显示空状态，提醒条数仍保留在摘要里。'],
          ],
        },
        {
          n: 3, title: '标题与收起', selector: '#trayCard .dk-head',
          paras: [
            ['操作', '点右上角 × 收起卡片；点卡片外的任何地方或按 Esc 也会收起。'],
            ['动效', '弹出从右下角向上淡入并缩放（约 220ms）；收起反向播放；悬停图标时整个胶囊浅亮。', 'motion'],
          ],
        },
        {
          n: 4, title: '双击卡片 → 打开主程序', selector: '#trayCard .dk-summary',
          paras: [
            ['操作', '双击卡片任意非按钮区域，立即恢复并打开主窗口的「今天」页；托盘卡片同时收起。'],
            ['逻辑', '单击卡片本身不打开窗口，避免误触；点在圆圈、× 等按钮上双击不会触发跳转，只有双击空白/文字区域才打开主程序。'],
          ],
        },
        {
          n: 5, title: '在卡片里点圆圈，直接完成', selector: '#trayCard .dk-task.is-first .check.big',
          paras: [
            ['操作', '单击圆圈 = 完成当前步骤 → 自动进入下一步并重新计时；卡片原地刷新并重排，不用打开主窗口。'],
            ['动效', '悬停变实心绿、按下回弹；完成后下一条顶上来；屏幕底部出现 6 秒撤销条——窗口没打开也看得到。', 'motion'],
          ],
        },
        {
          n: 6, title: '下一步做什么、给多久', selector: '#trayCard .dk-task.is-first .dk-next',
          paras: [
            ['作用', '每条都写着「下一步 + 给多久」，右侧时间胶囊显示到期时间；最后一步显示「完成并归档」。'],
            ['逻辑', '走完最后一步后，事项从卡片消失，归到主窗口的「全部 → 已完成」，随时可恢复。'],
          ],
        },
        {
          n: 7, title: '优先级与超时颜色', selector: '#trayCard .dk-task.is-first .time-chip',
          paras: [
            ['逻辑', '优先级 = 紧急程度：已超时排最前并用琥珀色标出，其余按到期时间从早到晚；P1、P2… 是顺序编号。'],
            ['作用', '摘要里同时显示「几件要推进 / 几个已超时 / 几条提醒」，不用打开主窗口就能判断今天忙不忙。'],
          ],
        },
        {
          n: 8, title: '和主窗口共用同一份数据', selector: '#trayCard .dk-list',
          paras: [
            ['逻辑', '卡片和主窗口、桌面卡片实时同步：在卡片里完成后，主窗口的清单、晨间简报和计数同时更新。'],
            ['边界', '卡片只做三件事：看优先级、点圆圈完成、双击打开主程序；改期、编辑流程、看全部和设置仍然回主窗口处理。'],
          ],
        },
      ],
    },
  };

  const ANNO_SCENE_KEYS = ['today', 'flow', 'desktop', 'tray'];
  function syncAnnoSceneClass(scene) {
    ANNO_SCENE_KEYS.forEach((key) => document.body.classList.toggle(`scene-${key}`, key === scene));
  }

  function pickAnnoScene() {
    if (ui.flowEditorOpen) return 'flow';
    if (isTrayCardOpen()) return 'tray';
    if ((ui.winState === 'min' || ui.winState === 'tray') && state.settings.desktopCard) return 'desktop';
    return 'today';
  }

  function annoScene() {
    return ui.annoKind || 'today';
  }

  let annoRaf = null;
  let annoTimers = [];

  function scheduleAnnoDraw() {
    if (!document.body.classList.contains('anno-mode')) return;
    if (annoRaf) cancelAnimationFrame(annoRaf);
    annoRaf = requestAnimationFrame(() => {
      annoRaf = null;
      drawAnnoLines();
    });
  }

  function drawAnnoLines() {
    if (!document.body.classList.contains('anno-mode')) return;
    const svg = $('#annoLinks');
    const scene = ANNOT_SCENES[annoScene()];
    if (!scene) return;
    const cardsWrap = $('#annoCards');
    const wrapRect = cardsWrap.getBoundingClientRect();
    const frag = [];
    scene.items.forEach((item) => {
      const card = cardsWrap.querySelector(`[data-anno-card="${item.n}"]`);
      const target = document.querySelector(item.selector);
      if (!card || !target) return;
      const tr = target.getBoundingClientRect();
      const cr = card.getBoundingClientRect();
      if (tr.width < 1 || tr.height < 1) return;
      if (cr.bottom < wrapRect.top + 2 || cr.top > wrapRect.bottom - 2) return;
      const tx = tr.right;
      const ty = tr.top + tr.height * 0.5;
      const cx = cr.left - 2;
      const cy = cr.top + cr.height * 0.5;
      const dx = cx - tx;
      const bend = Math.max(28, Math.min(120, dx * 0.42));
      const d = `M ${tx.toFixed(1)} ${ty.toFixed(1)} C ${(tx + bend).toFixed(1)} ${ty.toFixed(1)}, ${(cx - Math.max(18, dx * 0.18)).toFixed(1)} ${cy.toFixed(1)}, ${cx.toFixed(1)} ${cy.toFixed(1)}`;
      frag.push(`<path d="${d}" fill="none" stroke="#fffdf9" stroke-width="4.5" stroke-linecap="round" opacity="0.72"/>`);
      frag.push(`<path d="${d}" fill="none" stroke="#e6582f" stroke-width="1.55" stroke-dasharray="6 5" stroke-linecap="round" opacity="0.88"/>`);
      frag.push(`<circle cx="${tx.toFixed(1)}" cy="${ty.toFixed(1)}" r="5" fill="#fffdf9"/>`);
      frag.push(`<circle cx="${tx.toFixed(1)}" cy="${ty.toFixed(1)}" r="3.2" fill="#e6582f"/>`);
    });
    svg.innerHTML = frag.join('');
  }

  function renderAnnotations() {
    if (!document.body.classList.contains('anno-mode')) return;
    $$('.anno-anchor').forEach((el) => el.classList.remove('anno-anchor'));
    const sceneKey = annoScene();
    const scene = ANNOT_SCENES[sceneKey];
    if (!scene) return;
    syncAnnoSceneClass(sceneKey);
    const cardsWrap = $('#annoCards');
    $('#annoTitle').textContent = scene.title;
    $('#annoSubtitle').textContent = scene.subtitle;
    const scrollTop = cardsWrap.scrollTop;
    cardsWrap.innerHTML = scene.items.map((item) => {
      const paras = item.paras.map(([label, text, cls]) => `<p><span class="a-k ${cls || ''}">${esc(label)}</span>${esc(text)}</p>`).join('');
      return `<div class="anno-card" data-anno-card="${item.n}">
        <span class="anno-num">${item.n}</span>
        <h3>${esc(item.title)}</h3>
        ${paras}
      </div>`;
    }).join('');
    cardsWrap.scrollTop = scrollTop;
    scene.items.forEach((item) => {
      const target = document.querySelector(item.selector);
      if (target) target.classList.add('anno-anchor');
    });
    scheduleAnnoDraw();
  }

  function refreshAnnotationsSoon() {
    if (!document.body.classList.contains('anno-mode')) return;
    renderAnnotations();
    annoTimers.forEach(clearTimeout);
    annoTimers = [];
    annoTimers.push(setTimeout(() => { drawAnnoLines(); }, 80));
    annoTimers.push(setTimeout(() => { layout(); drawAnnoLines(); }, 340));
    drawAnnoLines();
  }

  function applyAnnoMode(on) {
    document.body.classList.toggle('anno-mode', on);
    if (on) {
      ui.annoKind = pickAnnoScene();
      syncAnnoSceneClass(ui.annoKind);
    } else {
      syncAnnoSceneClass(null);
      $$('.anno-anchor').forEach((el) => el.classList.remove('anno-anchor'));
      $('#annoCards').innerHTML = '';
      $('#annoLinks').innerHTML = '';
    }
    layout();
    if (on) {
      renderAnnotations();
      refreshAnnotationsSoon();
    } else {
      closeTimePop();
    }
    setTimeout(() => { layout(); if (document.body.classList.contains('anno-mode')) drawAnnoLines(); }, 360);
  }

  function leaveAnnoForFreeUse() {
    if (document.body.classList.contains('anno-mode')) applyAnnoMode(false);
  }

  /* ---------------- 重置原型 ---------------- */
  function resetDemo() {
    const wasAnno = document.body.classList.contains('anno-mode');
    state = makeInitialState();
    ui.idSeq = 100;
    ui.lastFocusId = undefined;
    clearJustAdvanced();
    ui.flowEditorOpen = false;
    ui.annoKind = 'today';
    ui.editor = null;
    ui.winState = 'normal';
    ui.add = { mode: 'flow', flowId: null, time: '17:30', repeat: 'once' };
    hideActionToast();
    closeTimePop();
    hideTrayCard();
    hideSysToast();
    closeLayer($('#flowLayer'));
    closeLayer($('#addLayer'));
    closeLayer($('#drawerLayer'));
    applySettingsToDOM();
    updateWindowUI();
    updateDeskCardUI();
    setTab('today');
    layout();
    if (wasAnno) applyAnnoMode(true);
    setTimeout(() => {
      layout();
      if (document.body.classList.contains('anno-mode')) {
        renderAnnotations();
        refreshAnnotationsSoon();
      }
    }, 320);
  }

  /* ---------------- 事件绑定 ---------------- */
  function bindEvents() {
    // tabs：标注模式下切换页签 = 离开标注，避免说明和页面对不上
    $$('.tab').forEach((btn) => btn.addEventListener('click', () => {
      if (document.body.classList.contains('anno-mode')) applyAnnoMode(false);
      setTab(btn.dataset.tab);
    }));

    // top buttons：标注模式下要操作这些入口时，自动退出标注
    $('#btnNew').addEventListener('click', () => { leaveAnnoForFreeUse(); openAddModal(); });
    $('#btnSettings').addEventListener('click', () => { leaveAnnoForFreeUse(); openDrawer(); });
    $('#btnPinDesk').addEventListener('click', () => { leaveAnnoForFreeUse(); toggleDesktopCard(); });
    $('#deskUnpin').addEventListener('click', () => { leaveAnnoForFreeUse(); toggleDesktopCard(); });
    $('#btnNewFlow').addEventListener('click', () => { leaveAnnoForFreeUse(); openFlowEditor(null); });
    $('#quickAddBtn').addEventListener('click', () => { leaveAnnoForFreeUse(); openAddModal(); });
    $('#briefClose').addEventListener('click', () => {
      state.briefDismissed = true;
      renderToday();
      if (document.body.classList.contains('anno-mode')) refreshAnnotationsSoon();
    });

    // 完成任务：主窗口、桌面卡片、托盘卡片共用同一套动作
    const handleTaskClick = (e) => {
      const actionEl = e.target.closest('[data-action]');
      if (actionEl) {
        const { action, id } = actionEl.dataset;
        if (action === 'advance') { advanceTask(id); return; }
        if (action === 'time') { openTimePop(id, actionEl); return; }
        if (action === 'remind') { completeReminder(id); return; }
        if (action === 'restore') { restoreCompleted(id); return; }
      }
    };
    // content delegation (today, all, flow list)
    $('#content').addEventListener('click', (e) => {
      handleTaskClick(e);
      const editBtn = e.target.closest('[data-edit-flow]');
      if (editBtn) { leaveAnnoForFreeUse(); openFlowEditor(editBtn.dataset.editFlow); return; }
    });
    // 桌面卡片：点圆圈完成当前步骤；双击空白处打开主窗口
    $('#deskCard').addEventListener('click', handleTaskClick);
    $('#trayCard').addEventListener('click', handleTaskClick);
    $('#deskCard').addEventListener('dblclick', openFromMiniCard);
    $('#trayCard').addEventListener('dblclick', openFromMiniCard);

    // undo
    $('#toastUndo').addEventListener('click', () => {
      if (!ui.toast.snapshot) return;
      const snap = ui.toast.snapshot;
      hideActionToast();
      restoreSnapshot(snap);
      clearJustAdvanced();
      renderAll();
      showSimpleToast('已撤销，回到上一步', '按原计划继续推进', 2600);
    });

    // flow modal
    $('#flowCloseBtn').addEventListener('click', closeFlowEditor);
    $('#flowCancelBtn').addEventListener('click', closeFlowEditor);
    $('#flowLayer').addEventListener('click', (e) => { if (e.target === $('#flowLayer')) closeFlowEditor(); });
    $('#flowSaveBtn').addEventListener('click', saveFlowEditor);
    $('#deleteFlowBtn').addEventListener('click', deleteFlowEditor);
    $('#flowNameInput').addEventListener('input', (e) => {
      if (ui.editor) ui.editor.name = e.target.value;
      setEditorError('');
    });
    $('#addStepBtn').addEventListener('click', () => {
      if (!ui.editor) return;
      ui.editor.steps.push({ name: '新步骤', minutes: 1440 });
      setEditorError('');
      const idx = ui.editor.steps.length - 1;
      renderStepRows(idx);
    });
    $('#stepRows').addEventListener('input', (e) => {
      const row = e.target.closest('.step-edit-row');
      if (!row || !ui.editor) return;
      const idx = Number(row.dataset.index);
      if (e.target.matches('.step-name-input')) {
        ui.editor.steps[idx].name = e.target.value;
        setEditorError('');
      }
    });
    $('#stepRows').addEventListener('change', (e) => {
      const row = e.target.closest('.step-edit-row');
      if (!row || !ui.editor) return;
      const idx = Number(row.dataset.index);
      if (e.target.matches('.duration-select')) {
        ui.editor.steps[idx].minutes = Number(e.target.value);
        setEditorError('');
      }
    });
    $('#stepRows').addEventListener('click', (e) => {
      const btn = e.target.closest('[data-step-action]');
      if (!btn || !ui.editor) return;
      const row = btn.closest('.step-edit-row');
      if (!row) return;
      const idx = Number(row.dataset.index);
      const action = btn.dataset.stepAction;
      const steps = ui.editor.steps;
      if (action === 'up' && idx > 0) {
        [steps[idx - 1], steps[idx]] = [steps[idx], steps[idx - 1]];
        renderStepRows(idx - 1);
      } else if (action === 'down' && idx < steps.length - 1) {
        [steps[idx + 1], steps[idx]] = [steps[idx], steps[idx + 1]];
        renderStepRows(idx + 1);
      } else if (action === 'del' && steps.length > 1) {
        steps.splice(idx, 1);
        renderStepRows();
      }
      setEditorError('');
      refreshAnnotationsSoon();
    });

    // add modal
    $('#addCloseBtn').addEventListener('click', closeAddModal);
    $('#addCancelBtn').addEventListener('click', closeAddModal);
    $('#addSubmitBtn').addEventListener('click', submitAdd);
    $('#addLayer').addEventListener('click', (e) => { if (e.target === $('#addLayer')) closeAddModal(); });
    $('#addLayer').addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && (e.target.id === 'addTitleInput' || e.target.id === 'addTime')) {
        e.preventDefault();
        submitAdd();
      }
    });
    $('#addTitleInput').addEventListener('input', () => setAddError(''));
    $('#modeChips').addEventListener('click', (e) => {
      const chip = e.target.closest('.mode-chip');
      if (!chip) return;
      ui.add.mode = chip.dataset.mode;
      setAddError('');
      syncModeChips();
      renderAddFields();
    });
    $('#addFields').addEventListener('input', (e) => {
      if (e.target.id === 'addTime') ui.add.time = e.target.value;
    });
    $('#addFields').addEventListener('change', (e) => {
      if (e.target.id === 'addFlowSelect') {
        ui.add.flowId = e.target.value;
        renderAddFields();
      } else if (e.target.id === 'addRepeat') {
        ui.add.repeat = e.target.value;
      }
    });

    // settings
    $('#drawerCloseBtn').addEventListener('click', closeDrawer);
    $('#drawerLayer').addEventListener('click', (e) => { if (e.target === $('#drawerLayer')) closeDrawer(); });
    $('.settings-drawer').addEventListener('click', (e) => {
      const sw = e.target.closest('.switch');
      if (!sw) return;
      const key = sw.dataset.setting;
      const next = sw.getAttribute('aria-checked') !== 'true';
      sw.setAttribute('aria-checked', String(next));
      state.settings[key] = next;
      if (key === 'brief') renderAll();
      if (key === 'desktopCard') {
        updateDeskCardUI();
        layout();
        showSimpleToast(
          next ? '已钉到桌面' : '已从桌面取消卡片',
          next ? '今日待办按优先级显示在桌面左侧，双击卡片可打开主窗口' : '需要时点窗口右上角的图钉再钉上',
          3000
        );
      }
    });

    // window + taskbar + tray
    $('#btnMin').addEventListener('click', minimizeWindow);
    $('#btnMax').addEventListener('click', toggleMaximize);
    $('#btnClose').addEventListener('click', closeToTray);
    $('#titlebar').addEventListener('dblclick', (e) => {
      if (e.target.closest('button')) return;
      toggleMaximize();
    });
    $('#taskbarApp').addEventListener('click', () => {
      leaveAnnoForFreeUse();
      if (ui.winState === 'min' || ui.winState === 'tray') restoreWindow();
      else minimizeWindow();
      updateWindowUI();
    });
    $('#trayApp').addEventListener('click', () => {
      if (document.body.classList.contains('anno-mode')) return;
      toggleTrayCard();
    });
    $('#trayChevron').addEventListener('click', () => {
      if (document.body.classList.contains('anno-mode')) return;
      toggleTrayCard();
    });
    $('#trayCardClose').addEventListener('click', hideTrayCard);

    // prototype chrome
    $('#btnPreviewDesk').addEventListener('click', previewDesktopCard);
    $('#btnPreviewTray').addEventListener('click', previewTrayCard);
    $('#btnPreviewNotify').addEventListener('click', () => showSysToast());
    $('#btnReset').addEventListener('click', resetDemo);
    $('#btnAnnot').addEventListener('click', () => {
      if ((ui.winState === 'min' || ui.winState === 'tray') && !state.settings.desktopCard) restoreWindow();
      const enteringTray = isTrayCardOpen();
      const enteringDesktop = !enteringTray && (ui.winState === 'min' || ui.winState === 'tray');
      if (!ui.flowEditorOpen && state.tab !== 'today' && !enteringTray && !enteringDesktop) setTab('today');
      applyAnnoMode(true);
    });
    $('#annoExitBtn').addEventListener('click', () => applyAnnoMode(false));
    $('#annoCards').addEventListener('scroll', scheduleAnnoDraw, { passive: true });

    // simulated Windows notification
    $('#sysToastClose').addEventListener('click', hideSysToast);
    $('#sysToastLater').addEventListener('click', () => {
      hideSysToast();
      showSimpleToast('已稍后 10 分钟', '原型演示：10:55 会再次提醒', 2800);
    });
    $('#sysToastOpen').addEventListener('click', () => {
      hideSysToast();
      restoreWindow();
      setTab('today');
    });

    // outside clicks
    document.addEventListener('click', (e) => {
      // composedPath 在派发时固定：卡片内的圆圈被点后列表会重绘，节点虽已脱离 DOM，仍能判断点击来自托盘卡片
      const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
      const from = (sel) => path.some((n) => n.matches && n.matches(sel)) || Boolean(e.target.closest && e.target.closest(sel));
      if (!from('.time-pop') && !from('[data-action="time"]')) closeTimePop();
      const keepTray = ['#trayCard', '#trayChevron', '#trayApp', '#btnClose', '#actionToast', '#btnPreviewTray', '#btnAnnot', '#annoPanel'];
      if (!keepTray.some(from)) hideTrayCard();
    });

    // keyboard
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        if ($('.time-pop')) { closeTimePop(); return; }
        if (isLayerOpen($('#addLayer'))) { closeAddModal(); return; }
        if (isLayerOpen($('#flowLayer'))) { closeFlowEditor(); return; }
        if (isLayerOpen($('#drawerLayer'))) { closeDrawer(); return; }
        if (document.body.classList.contains('anno-mode')) { applyAnnoMode(false); return; }
        if (isTrayCardOpen()) { hideTrayCard(); return; }
        return;
      }
      const typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes((document.activeElement && document.activeElement.tagName) || '');
      const anyLayer = isLayerOpen($('#addLayer')) || isLayerOpen($('#flowLayer')) || isLayerOpen($('#drawerLayer'));
      if (anyLayer || typing) return;
      if (e.key.toLowerCase() === 'n' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        if (ui.winState === 'min' || ui.winState === 'tray') restoreWindow();
        openAddModal();
      } else if (e.key.toLowerCase() === 'n' && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        if (ui.winState === 'min' || ui.winState === 'tray') restoreWindow();
        openAddModal();
      }
    });

    // resize
    let resizeRaf = null;
    window.addEventListener('resize', () => {
      if (resizeRaf) cancelAnimationFrame(resizeRaf);
      resizeRaf = requestAnimationFrame(() => {
        resizeRaf = null;
        layout();
        closeTimePop();
      });
    });
  }

  /* ---------------- 初始化与截图参数 ---------------- */
  function init() {
    // Query 参数：用于无头浏览器导出设计稿 / 静态状态
    const initialTab = ['today', 'all', 'flows'].includes(params.get('tab')) ? params.get('tab') : 'today';
    const editParam = params.get('edit');
    const annotOn = params.get('annot') === '1';
    const chromeOn = params.get('chrome') !== '0';
    const demo = params.get('demo');
    const demoAfter = demo === 'after';
    const demoDesktop = demo === 'desktop';
    const demoTray = demo === 'tray';
    const notifyOn = params.get('notify') === '1';

    $('#trayTime').textContent = hhmm(NOW);
    $('#trayDate').textContent = '2025/10/24';

    bindEvents();
    applySettingsToDOM();
    state.tab = initialTab;
    if (demoDesktop || demoTray) {
      ui.winState = 'tray';
      if (demoDesktop) state.settings.desktopCard = true;
      if (demoTray) document.body.classList.add('tray-preview');
    }
    updateWindowUI();
    updateDeskCardUI();
    if (!chromeOn) document.body.classList.add('no-chrome');

    renderAll();

    if (editParam !== null) {
      const index = Number(editParam);
      const flow = Number.isInteger(index) && index >= 0 ? state.flows[index] : state.flows.find((f) => f.id === editParam);
      if (flow) openFlowEditor(flow.id, { silent: true });
    }

    if (demoTray) showTrayCard();

    layout();

    if (annotOn) {
      applyAnnoMode(true);
    }

    if (demoAfter) {
      setTimeout(() => {
        const sorted = sortedTasks();
        if (sorted[0]) advanceTask(sorted[0].id);
      }, 360);
    }

    if (notifyOn) {
      setTimeout(() => showSysToast(), 260);
    }

    // 等字体 / 布局稳定后再次校准窗口与标注连线
    setTimeout(() => { layout(); if (document.body.classList.contains('anno-mode')) drawAnnoLines(); }, 120);
    setTimeout(() => { layout(); if (document.body.classList.contains('anno-mode')) drawAnnoLines(); }, 600);
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
