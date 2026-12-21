/* Still v1.0 Frontend Controller — Tauri v2 invoke bridge with standalone preview fallback */

const hasTauri = () => Boolean(window.__TAURI__ && window.__TAURI__.core);

async function invokeRust(cmd, args = {}) {
  if (hasTauri()) {
    return window.__TAURI__.core.invoke(cmd, args);
  }
  return null;
}

const appState = {
  activeTab: 'home',
  timeframe: 'Today',
  chartMode: 'bar',
  timerStrictLock: false,
  permissions: {
    usage_access: true,
    display_over_apps: true,
    unrestricted_battery: false,
    accessibility_service: true,
  },
  youtube: {
    autoClassify: true,
    keepStudyPastLimit: true,
    quietStudyMode: false,
    silentNudgeOnly: false,
    studyMinutes: 64,
    distractingMinutes: 12,
    lastChannel: '3Blue1Brown',
    lastVerdict: 'Productive',
    whitelist: ['3blue1brown', 'physicswallah', 'jonhoo', 'mitocw'],
  },
  shortForm: {
    YouTubeShorts: { enabled: true, limit: 0 },
    InstagramReels: { enabled: true, limit: 10 },
    SnapchatSpotlight: { enabled: true, limit: 0 },
  },
  appLimits: [
    { pkg: 'com.instagram.android', label: 'Instagram', usedMin: 26, limitMin: 30 },
    { pkg: 'com.google.android.youtube', label: 'YouTube', usedMin: 42, limitMin: 45 },
    { pkg: 'com.snapchat.android', label: 'Snapchat', usedMin: 8, limitMin: 20 },
  ],
  apps: [
    { pkg: 'md.obsidian', label: 'Obsidian', minutes: 78, category: 'P' },
    { pkg: 'com.google.android.youtube', label: 'YouTube', minutes: 76, category: 'N' },
    { pkg: 'com.ichi2.anki', label: 'AnkiDroid', minutes: 44, category: 'P' },
    { pkg: 'com.instagram.android', label: 'Instagram', minutes: 26, category: 'U' },
    { pkg: 'com.snapchat.android', label: 'Snapchat', minutes: 8, category: 'U' },
  ],
  series: {
    Today: [
      { label: '08h', p: 25, n: 10, u: 0 },
      { label: '11h', p: 38, n: 14, u: 6 },
      { label: '14h', p: 24, n: 18, u: 10 },
      { label: '17h', p: 35, n: 16, u: 12 },
      { label: '20h', p: 0, n: 18, u: 6 },
    ],
    Days7: [
      { label: 'Mon', p: 110, n: 45, u: 30 },
      { label: 'Tue', p: 140, n: 50, u: 22 },
      { label: 'Wed', p: 95, n: 60, u: 45 },
      { label: 'Thu', p: 130, n: 40, u: 25 },
      { label: 'Fri', p: 120, n: 55, u: 28 },
      { label: 'Sat', p: 122, n: 76, u: 34 },
      { label: 'Sun', p: 88, n: 40, u: 18 },
    ],
    Days28: [
      { label: 'W1', p: 640, n: 320, u: 210 },
      { label: 'W2', p: 720, n: 290, u: 165 },
      { label: 'W3', p: 790, n: 270, u: 140 },
      { label: 'W4', p: 845, n: 255, u: 115 },
    ],
  },
  pomodoro: { work: 25, shortBreak: 5, longBreak: 15, cycle: 1, phase: 'Work' },
  focus: { mode: 'countdown', minutes: 45, label: 'Deep Work' },
  activeTimer: { running: false, mode: 'Pomodoro', label: 'Study', phase: 'Work', elapsed: 0, target: 1500, intervalId: null },
};

const TAB_TITLES = { home: 'Home', timers: 'Timers', blockers: 'Blockers', analytics: 'Analytics' };

function fmtDuration(mins) {
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return h > 0 ? `${h}h ${String(m).padStart(2, '0')}m` : `${m}m`;
}

function fmtClock(totalSecs) {
  const s = Math.max(0, Math.floor(totalSecs));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${String(m).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
}

function calcTotals() {
  let p = 0, n = 0, u = 0;
  for (const a of appState.apps) {
    if (a.category === 'P') p += a.minutes;
    else if (a.category === 'U') u += a.minutes;
    else n += a.minutes;
  }
  const total = p + n + u;
  const score = total === 0 ? 100 : Math.round(((p * 100) + (n * 50)) / total);
  return { p, n, u, total, score };
}

function renderHeader() {
  const d = new Date();
  document.getElementById('top-date').textContent = d.toLocaleDateString('en-US', {
    weekday: 'short', month: 'short', day: 'numeric',
  });
  document.getElementById('top-title').textContent = TAB_TITLES[appState.activeTab];
  const pill = document.getElementById('strict-pill');
  pill.classList.toggle('on', appState.timerStrictLock);
  document.getElementById('strict-pill-text').textContent = appState.timerStrictLock ? 'Strict On' : 'Strict Off';
}

function renderHome() {
  const { p, n, u, total, score } = calcTotals();
  document.getElementById('home-score').textContent = `${score}%`;
  document.getElementById('home-total-time').textContent = fmtDuration(total);

  const safeTotal = Math.max(1, total);
  document.getElementById('seg-p').style.width = `${(p / safeTotal) * 100}%`;
  document.getElementById('seg-n').style.width = `${(n / safeTotal) * 100}%`;
  document.getElementById('seg-u').style.width = `${(u / safeTotal) * 100}%`;

  document.getElementById('lbl-p').textContent = fmtDuration(p);
  document.getElementById('lbl-n').textContent = fmtDuration(n);
  document.getElementById('lbl-u').textContent = fmtDuration(u);

  const activeFeeds = Object.values(appState.shortForm).filter(r => r.enabled).length;
  document.getElementById('home-blockers-summary').textContent =
    `Quiet Guard ${appState.youtube.autoClassify ? 'Active' : 'Paused'} · ${activeFeeds}/3 Short-form feeds guarded`;

  const container = document.getElementById('home-approaching-limits');
  container.innerHTML = '';
  const approaching = appState.appLimits.filter(l => (l.usedMin / Math.max(1, l.limitMin)) >= 0.7);
  if (approaching.length === 0) {
    container.innerHTML = '<div class="card-sub">All capped apps comfortably below 70%.</div>';
  } else {
    for (const lim of approaching) {
      const pct = Math.min(100, Math.round((lim.usedMin / lim.limitMin) * 100));
      const fillClass = pct >= 100 ? 'full' : pct >= 80 ? 'warn' : '';
      container.innerHTML += `
        <div class="limit-item">
          <div class="limit-top">
            <span>${lim.label}</span>
            <span class="mono" style="color:${pct >= 80 ? 'var(--amber)' : 'var(--muted)'}">${lim.usedMin}m / ${lim.limitMin}m</span>
          </div>
          <div class="progress-track"><div class="progress-fill ${fillClass}" style="width:${pct}%"></div></div>
        </div>`;
    }
  }
}

function renderBlockers() {
  document.getElementById('yt-auto-classify').checked = appState.youtube.autoClassify;
  document.getElementById('yt-keep-study').checked = appState.youtube.keepStudyPastLimit;
  document.getElementById('yt-quiet-study').checked = appState.youtube.quietStudyMode;
  document.getElementById('yt-silent-nudge').checked = appState.youtube.silentNudgeOnly;
  document.getElementById('yt-study-min').textContent = `${appState.youtube.studyMinutes}m`;
  document.getElementById('yt-distract-min').textContent = `${appState.youtube.distractingMinutes}m`;
  document.getElementById('yt-last-detected').textContent =
    `${appState.youtube.lastChannel} · ${appState.youtube.lastVerdict}`;

  const chips = document.getElementById('whitelist-chips');
  chips.innerHTML = '';
  for (const ch of appState.youtube.whitelist) {
    const el = document.createElement('span');
    el.className = 'chip';
    el.innerHTML = `@${ch} <button aria-label="Remove ${ch}">&times;</button>`;
    el.querySelector('button').onclick = async () => {
      appState.youtube.whitelist = appState.youtube.whitelist.filter(c => c !== ch);
      await invokeRust('remove_youtube_whitelist', { channel: ch });
      renderBlockers();
    };
    chips.appendChild(el);
  }

  for (const [key, domId] of [
    ['YouTubeShorts', 'shorts'],
    ['InstagramReels', 'reels'],
    ['SnapchatSpotlight', 'spotlight'],
  ]) {
    const rule = appState.shortForm[key];
    document.getElementById(`sf-${domId}-toggle`).checked = rule.enabled;
    document.getElementById(`sf-${domId}-range`).value = rule.limit;
    document.getElementById(`sf-${domId}-val`).textContent = rule.limit === 0 ? '0m Strict' : `${rule.limit}m / day`;
  }

  const limList = document.getElementById('app-limits-list');
  limList.innerHTML = '';
  for (const lim of appState.appLimits) {
    const pct = Math.min(100, Math.round((lim.usedMin / Math.max(1, lim.limitMin)) * 100));
    const fillClass = pct >= 100 ? 'full' : pct >= 80 ? 'warn' : '';
    const isYtExempt = lim.pkg.includes('youtube') && appState.youtube.keepStudyPastLimit;
    const row = document.createElement('div');
    row.className = 'limit-item';
    row.innerHTML = `
      <div class="limit-top">
        <span>${lim.label} ${isYtExempt ? '<span style="color:var(--emerald);font-size:11px;">(Study Exempt)</span>' : ''}</span>
        <div style="display:flex;align-items:center;gap:8px;">
          <span class="mono" style="color:var(--muted)">${lim.usedMin}m / ${lim.limitMin}m</span>
          <button class="btn btn-ghost btn-sm" data-del="${lim.pkg}" style="padding:2px 6px;">&times;</button>
        </div>
      </div>
      <div class="progress-track"><div class="progress-fill ${fillClass}" style="width:${pct}%"></div></div>`;
    row.querySelector('[data-del]').onclick = async () => {
      appState.appLimits = appState.appLimits.filter(x => x.pkg !== lim.pkg);
      await invokeRust('remove_app_limit', { packageName: lim.pkg });
      renderBlockers();
      renderHome();
    };
    limList.appendChild(row);
  }
}

function renderTimers() {
  document.getElementById('pomo-work').value = appState.pomodoro.work;
  document.getElementById('pomo-short').value = appState.pomodoro.shortBreak;
  document.getElementById('pomo-long').value = appState.pomodoro.longBreak;
  document.getElementById('pomo-phase-label').textContent =
    `${appState.pomodoro.phase} · Cycle ${appState.pomodoro.cycle}/4`;

  const dots = document.getElementById('pomo-cycles');
  dots.innerHTML = '';
  for (let i = 1; i <= 4; i++) {
    const d = document.createElement('span');
    d.className = 'cycle-dot' + (i < appState.pomodoro.cycle ? ' done' : i === appState.pomodoro.cycle ? ' current' : '');
    dots.appendChild(d);
  }
}

function renderAnalytics() {
  const list = document.getElementById('analytics-app-list');
  list.innerHTML = '';
  if (!appState.apps || appState.apps.length === 0) {
    list.innerHTML = '<div class="card-sub">No app usage recorded yet today. Grant Usage Access in Settings and tap Refresh.</div>';
    drawAnalyticsChart();
    return;
  }
  for (const app of appState.apps) {
    const row = document.createElement('div');
    row.className = 'app-row';
    row.innerHTML = `
      <div>
        <div style="font-weight:500;">${app.label}</div>
        <div class="mono" style="font-size:11px;color:var(--dim);">${fmtDuration(app.minutes)}</div>
      </div>
      <div class="pnu-group">
        ${['P', 'N', 'U'].map(c => `<button class="pnu-btn ${app.category === c ? 'active-' + c : ''}" data-cat="${c}">${c}</button>`).join('')}
      </div>`;
    row.querySelectorAll('.pnu-btn').forEach(btn => {
      btn.onclick = async () => {
        app.category = btn.dataset.cat;
        const fullCat = app.category === 'P' ? 'Productive' : app.category === 'U' ? 'Unproductive' : 'Neutral';
        await invokeRust('set_app_category', { packageName: app.pkg, category: fullCat });
        renderAnalytics();
        renderHome();
      };
    });
    list.appendChild(row);
  }
  drawAnalyticsChart();
}

function drawAnalyticsChart() {
  const canvas = document.getElementById('analytics-chart');
  const ctx = canvas.getContext('2d');
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth || 340;
  const h = 150;
  canvas.width = w * dpr;
  canvas.height = h * dpr;
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);

  const pts = appState.series[appState.timeframe] || [];
  if (pts.length === 0) {
    ctx.fillStyle = '#71717A';
    ctx.font = '12px Lato, sans-serif';
    ctx.textAlign = 'center';
    ctx.fillText('No usage data yet for this timeframe', w / 2, h / 2);
    return;
  }
  const maxVal = Math.max(30, ...pts.map(pt => pt.p + pt.n + pt.u));
  const padL = 10, padR = 10, padT = 14, padB = 24;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;
  const step = plotW / pts.length;

  ctx.strokeStyle = '#27272A';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(padL, padT + plotH);
  ctx.lineTo(w - padR, padT + plotH);
  ctx.stroke();

  if (appState.chartMode === 'bar') {
    const barW = Math.min(26, step * 0.52);
    pts.forEach((pt, idx) => {
      const x = padL + idx * step + (step - barW) / 2;
      let y = padT + plotH;
      for (const [val, color] of [[pt.p, '#34D399'], [pt.n, '#52525B'], [pt.u, '#F87171']]) {
        const bh = (val / maxVal) * plotH;
        y -= bh;
        ctx.fillStyle = color;
        ctx.fillRect(x, y, barW, bh);
      }
      ctx.fillStyle = '#71717A';
      ctx.font = '10px Noto Mono, monospace';
      ctx.textAlign = 'center';
      ctx.fillText(pt.label, x + barW / 2, h - 7);
    });
  } else {
    const drawLine = (getter, color) => {
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.beginPath();
      pts.forEach((pt, idx) => {
        const x = padL + idx * step + step / 2;
        const y = padT + plotH - (getter(pt) / maxVal) * plotH;
        if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      });
      ctx.stroke();
    };
    drawLine(pt => pt.p, '#34D399');
    drawLine(pt => pt.u, '#F87171');
    pts.forEach((pt, idx) => {
      const x = padL + idx * step + step / 2;
      ctx.fillStyle = '#71717A';
      ctx.font = '10px Noto Mono, monospace';
      ctx.textAlign = 'center';
      ctx.fillText(pt.label, x, h - 7);
    });
  }
}

function renderPermissions() {
  if (window.StillAndroidPermissions) {
    try {
      appState.permissions = JSON.parse(window.StillAndroidPermissions.getPermissionStatus());
    } catch (_) {}
  }
  const defs = [
    ['usage_access', 'Usage Access'],
    ['display_over_apps', 'Display Over Other Apps'],
    ['unrestricted_battery', 'Unrestricted Battery'],
    ['accessibility_service', 'Accessibility Service'],
  ];
  const container = document.getElementById('permissions-list');
  container.innerHTML = '';
  for (const [key, label] of defs) {
    const granted = Boolean(appState.permissions[key]);
    const row = document.createElement('div');
    row.className = 'perm-row';
    row.innerHTML = `
      <span style="font-size:13px;">${label}</span>
      <button class="perm-status ${granted ? 'granted' : 'open'}">
        <span class="dot ${granted ? 'dot-p' : 'dot-amber'}"></span>
        ${granted ? 'Granted' : 'Open'}
      </button>`;
    row.querySelector('button').onclick = () => {
      if (window.StillAndroidPermissions) {
        window.StillAndroidPermissions.openPermission(key);
      } else {
        appState.permissions[key] = !appState.permissions[key];
        renderPermissions();
      }
    };
    container.appendChild(row);
  }
  document.getElementById('settings-strict-lock').checked = appState.timerStrictLock;
}

/* Active OLED Timer Overlay + Hold-3s Safety Bar */
function startActiveSession(mode, label, targetSecs) {
  const t = appState.activeTimer;
  if (t.intervalId) clearInterval(t.intervalId);
  t.running = true;
  t.mode = mode;
  t.label = label;
  t.elapsed = 0;
  t.target = targetSecs;

  document.getElementById('overlay-mode').textContent = `${mode.toUpperCase()} · ${label.toUpperCase()}`;
  document.getElementById('overlay-strict-note').textContent = appState.timerStrictLock
    ? 'Timer Strict Lock active — session cannot be ended early.'
    : 'Hold 3 seconds below to end session safely.';
  document.getElementById('timer-overlay').classList.add('active');
  updateOverlayClock();

  t.intervalId = setInterval(() => {
    t.elapsed += 1;
    if (t.target > 0 && t.elapsed >= t.target) {
      stopActiveSession();
    } else {
      updateOverlayClock();
    }
  }, 1000);
}

function updateOverlayClock() {
  const t = appState.activeTimer;
  const display = t.target > 0 ? Math.max(0, t.target - t.elapsed) : t.elapsed;
  document.getElementById('overlay-clock').textContent = fmtClock(display);
}

function stopActiveSession() {
  const t = appState.activeTimer;
  if (t.intervalId) clearInterval(t.intervalId);
  t.running = false;
  t.intervalId = null;
  document.getElementById('timer-overlay').classList.remove('active');
}

function bindEvents() {
  // Bottom Nav
  document.querySelectorAll('.nav-btn').forEach(btn => {
    btn.onclick = () => {
      appState.activeTab = btn.dataset.tab;
      document.querySelectorAll('.nav-btn').forEach(b => b.classList.toggle('active', b === btn));
      document.querySelectorAll('.tab-panel').forEach(p => p.classList.toggle('active', p.id === `tab-${appState.activeTab}`));
      renderHeader();
      if (appState.activeTab === 'analytics') drawAnalyticsChart();
    };
  });

  // Strict Pill & Settings Slide-Over
  const toggleStrict = async () => {
    appState.timerStrictLock = !appState.timerStrictLock;
    await invokeRust('set_timer_strict_lock', { enabled: appState.timerStrictLock });
    renderHeader();
    renderPermissions();
  };
  document.getElementById('strict-pill').onclick = toggleStrict;
  document.getElementById('settings-strict-lock').onchange = toggleStrict;

  document.getElementById('open-settings').onclick = () => {
    renderPermissions();
    document.getElementById('settings-panel').classList.add('open');
  };
  document.getElementById('close-settings').onclick = () => {
    document.getElementById('settings-panel').classList.remove('open');
  };
  document.getElementById('refresh-perms').onclick = async () => {
    renderPermissions();
    await hydrateFromRust().catch(() => {});
    renderHome();
    renderBlockers();
    renderAnalytics();
  };

  // Quick Start Buttons
  document.getElementById('quick-pomo').onclick = () =>
    startActiveSession('Pomodoro', 'Study', appState.pomodoro.work * 60);
  document.getElementById('quick-focus').onclick = () =>
    startActiveSession('Focus', appState.focus.label, appState.focus.minutes * 60);

  // Timers Tab
  document.getElementById('start-pomo-btn').onclick = () => {
    appState.pomodoro.work = Math.max(1, Number(document.getElementById('pomo-work').value) || 25);
    appState.pomodoro.shortBreak = Math.max(1, Number(document.getElementById('pomo-short').value) || 5);
    appState.pomodoro.longBreak = Math.max(1, Number(document.getElementById('pomo-long').value) || 15);
    startActiveSession('Pomodoro', appState.pomodoro.phase, appState.pomodoro.work * 60);
  };
  document.getElementById('skip-pomo-btn').onclick = () => {
    if (appState.pomodoro.phase === 'Work') {
      appState.pomodoro.phase = appState.pomodoro.cycle >= 4 ? 'Long Break' : 'Short Break';
    } else {
      appState.pomodoro.cycle = appState.pomodoro.cycle >= 4 ? 1 : appState.pomodoro.cycle + 1;
      appState.pomodoro.phase = 'Work';
    }
    renderTimers();
  };
  document.getElementById('start-focus-btn').onclick = () => {
    const mode = document.getElementById('focus-mode-select').value;
    const label = document.getElementById('focus-label-select').value;
    const mins = Math.max(1, Number(document.getElementById('focus-minutes').value) || 45);
    appState.focus = { mode, minutes: mins, label };
    startActiveSession(mode === 'stopwatch' ? 'Stopwatch' : 'Focus', label, mode === 'stopwatch' ? 0 : mins * 60);
  };

  // Hold-3s Safety Bar
  const holdBtn = document.getElementById('hold-end-btn');
  const holdFill = document.getElementById('hold-fill');
  let holdTimer = null;
  let holdStart = 0;

  const beginHold = () => {
    if (appState.timerStrictLock) return;
    holdStart = performance.now();
    holdTimer = setInterval(() => {
      const elapsed = performance.now() - holdStart;
      const pct = Math.min(100, (elapsed / 3000) * 100);
      holdFill.style.width = `${pct}%`;
      if (elapsed >= 3000) {
        clearInterval(holdTimer);
        holdFill.style.width = '0%';
        stopActiveSession();
      }
    }, 30);
  };
  const cancelHold = () => {
    if (holdTimer) clearInterval(holdTimer);
    holdFill.style.width = '0%';
  };
  holdBtn.addEventListener('pointerdown', beginHold);
  holdBtn.addEventListener('pointerup', cancelHold);
  holdBtn.addEventListener('pointerleave', cancelHold);

  // YouTube Guard Toggles & Whitelist Editor
  const syncYt = async () => {
    appState.youtube.autoClassify = document.getElementById('yt-auto-classify').checked;
    appState.youtube.keepStudyPastLimit = document.getElementById('yt-keep-study').checked;
    appState.youtube.quietStudyMode = document.getElementById('yt-quiet-study').checked;
    appState.youtube.silentNudgeOnly = document.getElementById('yt-silent-nudge').checked;
    await invokeRust('set_youtube_flags', {
      autoClassify: appState.youtube.autoClassify,
      keepStudyPastLimit: appState.youtube.keepStudyPastLimit,
      quietStudyMode: appState.youtube.quietStudyMode,
      silentNudgeOnly: appState.youtube.silentNudgeOnly,
    });
    renderBlockers();
    renderHome();
  };
  ['yt-auto-classify', 'yt-keep-study', 'yt-quiet-study', 'yt-silent-nudge'].forEach(id => {
    document.getElementById(id).onchange = syncYt;
  });

  document.getElementById('add-whitelist-btn').onclick = async () => {
    const input = document.getElementById('whitelist-input');
    const norm = input.value.trim().replace(/^@/, '').toLowerCase();
    if (!norm) return;
    if (!appState.youtube.whitelist.includes(norm)) {
      appState.youtube.whitelist.push(norm);
      await invokeRust('add_youtube_whitelist', { channel: norm });
    }
    input.value = '';
    renderBlockers();
  };

  // Short-form sliders & toggles
  for (const [key, domId] of [
    ['YouTubeShorts', 'shorts'],
    ['InstagramReels', 'reels'],
    ['SnapchatSpotlight', 'spotlight'],
  ]) {
    const syncSf = async () => {
      const enabled = document.getElementById(`sf-${domId}-toggle`).checked;
      const limit = Number(document.getElementById(`sf-${domId}-range`).value);
      appState.shortForm[key] = { enabled, limit };
      await invokeRust('set_short_form_rule', { platform: key, enabled, limitMinutes: limit });
      renderBlockers();
      renderHome();
    };
    document.getElementById(`sf-${domId}-toggle`).onchange = syncSf;
    document.getElementById(`sf-${domId}-range`).oninput = syncSf;
  }

  // Add App Limit
  document.getElementById('add-limit-btn').onclick = async () => {
    const nameEl = document.getElementById('limit-app-name');
    const minEl = document.getElementById('limit-app-min');
    const label = nameEl.value.trim();
    const limitMin = Math.max(5, Number(minEl.value) || 30);
    if (!label) return;
    const pkg = `com.app.${label.toLowerCase().replace(/[^a-z0-9]/g, '')}`;
    appState.appLimits.push({ pkg, label, usedMin: 0, limitMin });
    await invokeRust('upsert_app_limit', { packageName: pkg, appLabel: label, dailyLimitMinutes: limitMin });
    nameEl.value = '';
    renderBlockers();
    renderHome();
  };

  // Analytics timeframe & chart toggles
  document.querySelectorAll('[data-tf]').forEach(btn => {
    btn.onclick = async () => {
      appState.timeframe = btn.dataset.tf;
      document.querySelectorAll('[data-tf]').forEach(b => b.classList.toggle('active', b === btn));
      if (hasTauri()) {
        try {
          const summary = await invokeRust('get_analytics', { timeframe: appState.timeframe });
          if (summary && Array.isArray(summary.series)) {
            appState.series[appState.timeframe] = summary.series.map(pt => ({
              label: (pt.date_key || '').slice(5),
              p: pt.productive_minutes || 0,
              n: pt.neutral_minutes || 0,
              u: pt.unproductive_minutes || 0,
            }));
          }
        } catch (_) {}
      }
      drawAnalyticsChart();
    };
  });
  document.querySelectorAll('[data-chart]').forEach(btn => {
    btn.onclick = () => {
      appState.chartMode = btn.dataset.chart;
      document.querySelectorAll('[data-chart]').forEach(b => b.classList.toggle('active', b === btn));
      drawAnalyticsChart();
    };
  });
}

async function hydrateFromRust() {
  const isNative = hasTauri() || Boolean(window.StillAndroidPermissions);
  if (isNative) {
    // Never show placeholder demo apps (Instagram/Snapchat/Obsidian) inside the real APK
    appState.apps = [];
    appState.appLimits = [];
    appState.series = { Today: [], Days7: [], Days28: [] };
  }

  let savedCategories = {};
  const st = await invokeRust('get_state');
  if (st) {
    appState.timerStrictLock = Boolean(st.timer_strict_lock);
    savedCategories = st.app_categories || {};
    if (Array.isArray(st.app_limits)) {
      appState.appLimits = st.app_limits.map(l => ({
        pkg: l.package_name,
        label: l.app_label,
        usedMin: 0,
        limitMin: Number(l.daily_limit_minutes || 30),
      }));
    }
  }

  // Pull real installed app usage directly from Android UsageStatsManager
  if (window.StillAndroidPermissions && typeof window.StillAndroidPermissions.getTodayUsageJson === 'function') {
    try {
      const raw = JSON.parse(window.StillAndroidPermissions.getTodayUsageJson() || '[]');
      const mapped = raw
        .map(item => {
          const catRaw = savedCategories[item.package_name] || 'Neutral';
          const cat = catRaw === 'Productive' ? 'P' : catRaw === 'Unproductive' ? 'U' : 'N';
          return {
            pkg: item.package_name,
            label: item.app_label,
            minutes: Math.round((item.seconds || 0) / 60),
            category: cat,
          };
        })
        .filter(item => item.minutes > 0)
        .sort((a, b) => b.minutes - a.minutes);

      appState.apps = mapped;

      // Update usedMin on configured app limits
      const minsByPkg = Object.fromEntries(mapped.map(a => [a.pkg, a.minutes]));
      appState.appLimits = appState.appLimits.map(l => ({
        ...l,
        usedMin: minsByPkg[l.pkg] || 0,
      }));

      // Populate Today chart bar from real totals
      let p = 0, n = 0, u = 0;
      for (const a of mapped) {
        if (a.category === 'P') p += a.minutes;
        else if (a.category === 'U') u += a.minutes;
        else n += a.minutes;
      }
      if (p + n + u > 0) {
        appState.series.Today = [{ label: 'Today', p, n, u }];
      }
    } catch (_) {}
  }

  if (!st) return;
  appState.timerStrictLock = Boolean(st.timer_strict_lock);
  if (st.youtube_guard) {
    appState.youtube.autoClassify = Boolean(st.youtube_guard.auto_classify);
    appState.youtube.keepStudyPastLimit = Boolean(st.youtube_guard.keep_study_channels_past_limit);
    appState.youtube.quietStudyMode = Boolean(st.youtube_guard.quiet_study_mode);
    appState.youtube.silentNudgeOnly = Boolean(st.youtube_guard.silent_nudge_only);
    appState.youtube.studyMinutes = Math.floor((st.youtube_guard.study_yt_seconds_today || 0) / 60);
    appState.youtube.distractingMinutes = Math.floor((st.youtube_guard.distracting_yt_seconds_today || 0) / 60);
    if (st.youtube_guard.last_detected_channel) appState.youtube.lastChannel = st.youtube_guard.last_detected_channel;
    if (st.youtube_guard.last_detected_verdict) appState.youtube.lastVerdict = st.youtube_guard.last_detected_verdict;
    if (Array.isArray(st.youtube_guard.whitelist)) appState.youtube.whitelist = st.youtube_guard.whitelist;
  }
  if (st.short_form) {
    for (const k of ['YouTubeShorts', 'InstagramReels', 'SnapchatSpotlight']) {
      if (st.short_form[k]) {
        appState.shortForm[k] = {
          enabled: Boolean(st.short_form[k].enabled),
          limit: Number(st.short_form[k].daily_limit_minutes || 0),
        };
      }
    }
  }
  if (st.pomodoro) {
    appState.pomodoro.work = Number(st.pomodoro.work_minutes || 25);
    appState.pomodoro.shortBreak = Number(st.pomodoro.short_break_minutes || 5);
    appState.pomodoro.longBreak = Number(st.pomodoro.long_break_minutes || 15);
  }
}

window.addEventListener('DOMContentLoaded', async () => {
  await hydrateFromRust().catch(() => {});
  bindEvents();
  renderHeader();
  renderHome();
  renderTimers();
  renderBlockers();
  renderAnalytics();
  renderPermissions();

  // Smooth Splash fade-out once initialized
  setTimeout(() => {
    document.getElementById('splash').classList.add('hidden');
  }, 950);
});
