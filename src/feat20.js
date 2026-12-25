'use strict';
/* OMA-Explorer v20 additions (Bufflo 2026-12-22 14:40 + 14:42 KST):
   1. rclone scheduled copy/sync (only while the app is open, only when
      Bufflo turned the schedule on; default off).
   2. Hover file-info layered popup (small, not screen-covering).
   3. Right-click menus on trees (folder tree, TreeSize tree, feature
      rows) reusing the existing local file menu actions.
   4. Unified feature bookmarks: save each feature's settings with a
      designated pane (1-4); clicking opens that feature tab in that
      pane and connects with the saved settings. Passwords stay in the
      0600 bookmark file, never in the layout/settings file.
   v19 structure unchanged: 2x2 panes, tabs inside panes, settings in
   the right panel only, drag copy / Shift move. */

/* ================= 1. rclone schedule ================= */
function schedParseTime(v){
  const m = /^(\d{1,2}):(\d{2})$/.exec(String(v || '').trim());
  if(!m) return null;
  const h = +m[1], mi = +m[2];
  if(h > 23 || mi > 59) return null;
  return {h, mi};
}
function schedDayMatches(cfg, date){
  const day = date.getDay();
  switch(cfg.schedRepeat || 'daily'){
    case 'weekday': return day >= 1 && day <= 5;
    case 'weekend': return day === 0 || day === 6;
    case 'custom': return Array.isArray(cfg.schedDays) && cfg.schedDays.includes(day);
    default: return true;
  }
}
/* Next scheduled run strictly after `from` (Date), or null. */
function nextSchedRun(cfg, from){
  if(!cfg || !cfg.schedOn) return null;
  const t = schedParseTime(cfg.schedTime);
  if(!t) return null;
  for(let add = 0; add < 9; add++){
    const d = new Date(from.getFullYear(), from.getMonth(), from.getDate() + add, t.h, t.mi, 0, 0);
    if(d > from && schedDayMatches(cfg, d)) return d;
  }
  return null;
}
function fmtSchedDate(d){
  if(!d) return '없음';
  const days = ['일','월','화','수','목','금','토'];
  const p = (n)=>String(n).padStart(2,'0');
  return `${d.getMonth()+1}/${d.getDate()}(${days[d.getDay()]}) ${p(d.getHours())}:${p(d.getMinutes())}`;
}
function schedCfgOf(tab){
  tab.cfg.schedOn = !!tab.cfg.schedOn;
  tab.cfg.schedTime = tab.cfg.schedTime || '03:00';
  tab.cfg.schedRepeat = tab.cfg.schedRepeat || 'daily';
  if(!Array.isArray(tab.cfg.schedDays)) tab.cfg.schedDays = [1,2,3,4,5];
  tab.cfg.schedMode = tab.cfg.schedMode === 'sync' ? 'sync' : 'copy';
  return tab.cfg;
}
function updateSchedDisplay(tab){
  const el = document.getElementById('settings-panel');
  if(!el || el.dataset.tabId !== tab.id) return;
  const c = schedCfgOf(tab);
  const next = el.querySelector('#sched-next');
  if(next) next.textContent = c.schedOn
    ? '다음 실행: ' + fmtSchedDate(nextSchedRun(c, new Date())) +
      ' · ' + (c.schedMode === 'sync' ? '동기화(sync)' : '복사(copy)') +
      ' · ' + (c.src || '(원본 미설정)') + ' → ' + (c.remote || '(원격 미설정)') + (c.path || '')
    : '예약 꺼짐 — 켜야 지정 시간에 자동 실행돼요.';
  const last = el.querySelector('#sched-last');
  if(last) last.textContent = c.schedLast || '마지막 예약 실행: 없음';
}
async function runRcloneSchedule(pane, tab, manual){
  const c = schedCfgOf(tab);
  const stamp = ()=>fmtSchedDate(new Date());
  if(tab._schedRunning){
    c.schedLast = `마지막 예약 실행: ${stamp()} 건너뜀 — 이미 예약 실행 중`;
    persistSets(); updateSchedDisplay(tab);
    return '이미 예약 실행 중이라 건너뛰었어요.';
  }
  if(!c.src || !c.remote){
    c.schedLast = `마지막 예약 실행: ${stamp()} 실패 — 원본 폴더/원격이 비어 있어요`;
    persistSets(); updateSchedDisplay(tab);
    featStatus(pane, tab, '예약 실패: 원본 폴더와 원격을 설정하세요.');
    return '원본 폴더와 원격을 먼저 설정하세요.';
  }
  try{
    const st = await invoke('rc_upload_status');
    if(String(st).includes('전송 중')){
      c.schedLast = `마지막 예약 실행: ${stamp()} 건너뜀 — 다른 rclone 전송 실행 중`;
      persistSets(); updateSchedDisplay(tab);
      featStatus(pane, tab, '예약 건너뜀: 다른 rclone 전송이 실행 중이에요.');
      return '다른 rclone 전송이 실행 중이라 건너뛰었어요.';
    }
  }catch(e){ /* status unknown: still try, rc_upload is single-child */ }
  tab._schedRunning = true;
  try{
    const out = await invoke('rc_upload', {
      src:c.src, remote:c.remote, path:c.path || '', dryRun:false,
      mode:c.schedMode, transfers:featClampInt(c.transfers,1,32,2),
      checkers:featClampInt(c.checkers,1,32,4)});
    c.schedLast = `마지막 예약 실행: ${stamp()} ${manual ? '(수동) ' : ''}` +
      `${c.schedMode === 'sync' ? '동기화' : '복사'} 실행 중…`;
    persistSets(); updateSchedDisplay(tab);
    featStatus(pane, tab, String(out).split('\n')[0]);
    // Poll until the rclone child finishes, then record the result.
    const poll = setInterval(async ()=>{
      try{
        const st = String(await invoke('rc_upload_status'));
        if(st.includes('전송 중')) return;
        clearInterval(poll);
        tab._schedRunning = false;
        c.schedLast = `마지막 예약 실행: ${stamp()} ` +
          `${c.schedMode === 'sync' ? '동기화' : '복사'} ${st}`;
        persistSets(); updateSchedDisplay(tab);
        featStatus(pane, tab, '예약 ' + st);
        refreshFeatView(pane, tab).catch(()=>{});
      }catch(e){
        clearInterval(poll);
        tab._schedRunning = false;
        c.schedLast = `마지막 예약 실행: ${stamp()} 결과 확인 실패: ${e}`;
        persistSets(); updateSchedDisplay(tab);
      }
    }, 5000);
    return String(out);
  }catch(e){
    tab._schedRunning = false;
    c.schedLast = `마지막 예약 실행: ${stamp()} 실패 — ${String(e).split('\n')[0]}`;
    persistSets(); updateSchedDisplay(tab);
    featStatus(pane, tab, '예약 실패: ' + String(e).split('\n')[0]);
    return '예약 실행 실패: ' + e;
  }
}
function schedTick(){
  if(!Array.isArray(panes)) return;
  const now = new Date();
  panes.forEach(pane=>{
    (pane.featTabs || []).forEach(tab=>{
      if(tab.kind !== 'rclone') return;
      const c = schedCfgOf(tab);
      if(!c.schedOn) return;
      const t = schedParseTime(c.schedTime);
      if(!t || !schedDayMatches(c, now)) return;
      const due = new Date(now.getFullYear(), now.getMonth(), now.getDate(), t.h, t.mi, 0, 0);
      const diff = now - due;
      const key = `${due.getFullYear()}-${due.getMonth()+1}-${due.getDate()} ${c.schedTime}`;
      // Fire only in the 2 minutes after the set time while the app is
      // open. Missed while the app was closed = not run (said in UI).
      if(diff >= 0 && diff <= 120000 && c.schedLastFired !== key){
        c.schedLastFired = key;
        persistSets();
        runRcloneSchedule(pane, tab, false);
      }
    });
  });
}

/* ================= 4. unified feature bookmarks ================= */
let featBookmarks = null; // {migrated, items}
let featBookmarksPromise = null;
let bmEditing = null;     // {id, pane, tab, name, paneIdx, nameDraft, paneDraft}
let bmSeq = 0;
function bmUid(){
  return 'bm' + Date.now() + '-' + (++bmSeq) + '-' +
    Math.random().toString(36).slice(2, 10);
}
function bmSummary(bm){
  const c = bm.cfg || {};
  switch(bm.kind){
    case 'local': return c.path || '';
    case 'rclone': return `${c.src || ''} → ${c.remote || ''}${c.path || ''}`;
    case 'treesize': return c.path || '';
    case 'dock': return 'Dock 아이콘';
    case 'backup': return `${c.src || ''} → ${c.dest || ''}`;
    case 'net': return c.url || '';
    case 'ftp': case 'ssh':
      return `${c.user ? c.user + '@' : ''}${c.host || ''}:${c.port || ''} ${c.path || ''}`;
    case 'buildtest': return `${c.sourceDir || ''} → ${c.targetDir || ''}`;
    default: return '';
  }
}
async function loadFeatBookmarks(){
  if(featBookmarks) return featBookmarks;
  if(featBookmarksPromise) return featBookmarksPromise;
  featBookmarksPromise = loadFeatBookmarksInner()
    .finally(()=>{ featBookmarksPromise = null; });
  return featBookmarksPromise;
}
async function loadFeatBookmarksInner(){
  let data = {migrated:false, items:[]};
  try{ data = await invoke('feat_bookmarks_load') || data; }catch(e){}
  if(!Array.isArray(data.items)) data.items = [];
  if(!data.migrated){
    // Import existing bookmarks once; old files are kept untouched.
    const items = [];
    const push = (kind, name, cfg)=>items.push({
      id:bmUid(), name:name || kind, kind, pane:0, cfg});
    try{
      for(const kind of ['ftp','ssh']){
        const old = await invoke('conn_bookmarks_load', {kind}) || [];
        old.forEach(b=>push(kind, b.name || b.host, {
          name:b.name || '', host:b.host || '', port:b.port || (kind === 'ftp' ? 21 : 22),
          user:b.user || '', password:b.password || '',
          path:b.path || (kind === 'ftp' ? '/' : '~'),
          local:'~/Downloads', conc:8, file:''}));
      }
      const net = await invoke('conn_bookmarks_load', {kind:'net'}) || [];
      net.forEach(b=>push('net', b.name || featStripUrlCreds(b.url),
        {name:b.name || '', url:featStripUrlCreds(b.url)}));
      const rc = await invoke('rc_bookmarks_load') || [];
      rc.forEach(b=>push('rclone', b.name || ((b.remote || '') + (b.path || '')), {
        src:b.src || '', remote:b.remote || '', path:b.path || '',
        mountpoint:'~/rclone-mount', transfers:2, checkers:4, bmName:b.name || '',
        schedOn:false, schedTime:'03:00', schedRepeat:'daily',
        schedDays:[1,2,3,4,5], schedMode:'copy', schedLast:'', schedLastFired:''}));
    }catch(e){}
    try{
      (S.bookmarks || []).forEach(p=>push('local', baseOf(p) || p, {path:p}));
    }catch(e){}
    data = {migrated:true, items};
    try{ await invoke('feat_bookmarks_save', {data}); }catch(e){}
  }
  data.items.forEach(b=>{
    if(b && b.kind === 'net' && b.cfg && b.cfg.url)
      b.cfg.url = featStripUrlCreds(b.cfg.url);
  });
  featBookmarks = data;
  return data;
}
async function saveFeatBookmarks(){
  if(featBookmarks) featBookmarks.items.forEach(b=>{
    if(b && b.kind === 'net' && b.cfg && b.cfg.url)
      b.cfg.url = featStripUrlCreds(b.cfg.url);
  });
  await invoke('feat_bookmarks_save', {data:featBookmarks});
}
function cfgFromTab(pane, tab){
  if(tab.kind === 'local') return {path:pane.curDir()};
  const cfg = JSON.parse(JSON.stringify(tab.cfg || {}));
  delete cfg.file;
  if(tab.kind !== 'ftp' && tab.kind !== 'ssh') delete cfg.password;
  if(tab.kind === 'net' && cfg.url) cfg.url = featStripUrlCreds(cfg.url);
  if(cfg.local === '~/다운로드') cfg.local = '~/Downloads';
  for(const key of ['port','transfers','checkers','cell','conc','memLimit']){
    const r = featNumRange(tab, key);
    if(r && cfg[key] !== undefined)
      cfg[key] = featClampInt(cfg[key], r[0], r[1], r[2]);
  }
  if(tab.kind === 'rclone'){ cfg.schedLast = ''; cfg.schedLastFired = ''; }
  return cfg;
}
function bmResetRemoteState(tab){
  tab._tree21 = null;
  if(tab._r25){
    tab._r25.sel.clear(); tab._r25.anchor = null; tab._r25.query = '';
    tab._r25.hist = [tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path];
    tab._r25.hi = 0;
  }
}
async function saveFeatBookmarkFromTab(pane, tab, name, paneIdx){
  await loadFeatBookmarks();
  const c = tab.cfg || {};
  const bmName = (name || c.bmName || c.name ||
    (tab.kind === 'local' ? baseOf(pane.curDir()) : '') ||
    FEAT_KINDS[tab.kind].label).trim();
  const bm = {id:bmUid(), name:bmName, kind:tab.kind,
    pane:Math.max(0, Math.min(3, paneIdx === undefined ? pane.idx : paneIdx|0)),
    cfg:cfgFromTab(pane, tab)};
  featBookmarks.items.push(bm);
  await saveFeatBookmarks();
  refreshBookmarkLists();
  return `북마크 저장했어요: ⭐ ${bm.name} (${FEAT_KINDS[bm.kind].label}, 창 ${bm.pane+1}) — ⭐ 북마크에서 클릭하면 그 창에 열려 접속해요.`;
}
function bmTabMatches(tab, bm){
  if(tab.kind !== bm.kind) return false;
  const a = tab.cfg || {}, b = bm.cfg || {};
  switch(bm.kind){
    case 'ftp': case 'ssh': return a.host === b.host && a.user === b.user && a.path === b.path;
    case 'rclone': return a.remote === b.remote && a.path === b.path && a.src === b.src;
    case 'net': return a.url === b.url;
    case 'treesize': return a.path === b.path;
    case 'backup': return a.dest === b.dest && a.src === b.src;
    case 'local': return true;
    case 'dock': return true;
    case 'buildtest': return a.sourceDir === b.sourceDir && a.targetDir === b.targetDir;
    default: return false;
  }
}
async function openFeatBookmark(bm){
  const pane = panes[Math.max(0, Math.min(3, bm.pane|0))];
  if(!pane) return false;
  if(pane.idx >= visibleCount()) setLayout('2x2');
  setActive(pane.idx);
  let tab = (pane.featTabs || []).find(x=>bmTabMatches(x, bm));
  if(!tab){
    tab = addFeatureTab(pane.idx, bm.kind, JSON.parse(JSON.stringify(bm.cfg || {})));
    if(!tab){ // tab limit: reuse an existing tab of the same kind
      tab = (pane.featTabs || []).find(x=>x.kind === bm.kind);
      if(!tab){ toast('탭이 가득 차서 북마크를 열 수 없어요'); return false; }
    }
  }
  if(bm.kind !== 'local')
    Object.assign(tab.cfg, JSON.parse(JSON.stringify(bm.cfg || {})));
  bmResetRemoteState(tab);
  const idx = pane.featTabs.indexOf(tab);
  tab._suppressSwitchRefresh = true; // explicit refresh below
  switchFeatTab(pane, idx);
  persistSets();
  const sp = document.getElementById('settings-panel');
  if(sp && sp.dataset.tabId === tab.id) closePanel(sp);
  try{
    if(bm.kind === 'local'){
      pane.navigate({kind:'dir', path:(bm.cfg && bm.cfg.path) || homePath});
    }else if(bm.kind === 'net' && tab.cfg.url){
      featStatus(pane, tab, '연결 중… ' + tab.cfg.url);
      const out = await invoke('net_connect', {url:tab.cfg.url});
      featLog(pane, tab, out);
      await refreshFeatView(pane, tab);
    }else{
      // ftp/ssh list = connect, rclone list = open remote,
      // treesize = scan, backup = list, dock = show icons.
      await refreshFeatView(pane, tab);
    }
    featStatus(pane, tab, `⭐ ${bm.name} — 창 ${pane.idx+1}에 열었어요.`);
    return true;
  }catch(e){
    featStatus(pane, tab, `⭐ ${bm.name} 접속 실패: ${String(e).split('\n')[0]}`);
    toast(`북마크 접속 실패: ${String(e).split('\n')[0]}`);
    return false;
  }
}
function bookmarkRowHTML(bm){
  const m = FEAT_KINDS[bm.kind] || {icon:'⭐', label:bm.kind};
  return `<div class="panel-row bm-row" data-bm-id="${esc(bm.id)}" title="클릭하면 창 ${bm.pane+1}에 열려 접속해요">
    <span>${m.icon} <b>${esc(bm.name)}</b>
      <small>${m.label} · 창 ${bm.pane+1} · ${esc(bmSummary(bm))}</small></span>
    <button data-bm-open="${esc(bm.id)}">열기·접속</button>
    <button data-bm-edit="${esc(bm.id)}">수정</button>
    <button data-bm-del="${esc(bm.id)}">삭제</button>
  </div>`;
}
function wireBookmarkRows(box){
  const byId = (id)=>featBookmarks.items.find(b=>b.id === id);
  box.querySelectorAll('[data-bm-open]').forEach(btn=>btn.onclick=(ev)=>{
    ev.stopPropagation(); const bm = byId(btn.dataset.bmOpen);
    if(bm) openFeatBookmark(bm).catch(()=>{});
  });
  box.querySelectorAll('.bm-row').forEach(row=>row.onclick=(ev)=>{
    if(ev.target.closest('button')) return;
    const bm = byId(row.dataset.bmId);
    if(bm) openFeatBookmark(bm).catch(()=>{});
  });
  box.querySelectorAll('[data-bm-del]').forEach(btn=>btn.onclick=async (ev)=>{
    ev.stopPropagation();
    const bm = byId(btn.dataset.bmDel);
    if(!bm) return;
    const ok = await confirmModal('북마크 삭제', [`⭐ ${bm.name} 북마크를 지울까요?`], '삭제');
    if(!ok) return;
    featBookmarks.items = featBookmarks.items.filter(b=>b.id !== bm.id);
    if(bmEditing && bmEditing.id === bm.id) bmEditing = null;
    await saveFeatBookmarks();
    refreshBookmarkLists();
  });
  box.querySelectorAll('[data-bm-edit]').forEach(btn=>btn.onclick=async (ev)=>{
    ev.stopPropagation();
    const bm = byId(btn.dataset.bmEdit);
    if(bm) startBookmarkEdit(bm).catch(()=>{});
  });
}
async function renderUnifiedBookmarks(box, kindFilter){
  if(!box) return;
  box.dataset.bmKind = kindFilter || '';
  box.innerHTML = '<span class="hint">북마크 불러오는 중…</span>';
  await loadFeatBookmarks();
  if(!box.isConnected || box.dataset.bmKind !== (kindFilter || '')) return;
  const items = featBookmarks.items.filter(b=>!kindFilter || b.kind === kindFilter);
  box.innerHTML = items.map(bookmarkRowHTML).join('') ||
    '<span class="hint">저장된 북마크 없음 — 아래에서 현재 설정을 저장하세요.</span>';
  wireBookmarkRows(box);
}
function refreshBookmarkLists(){
  const panel = document.getElementById('settings-panel');
  if(panel && panel.dataset.tabId === 'bookmarks') showBookmarkPanel();
  document.querySelectorAll('#settings-bookmarks').forEach(box=>{
    const tabId = panel && panel.dataset.tabId;
    const tab = tabId ? featTabById.get(tabId) : null;
    if(tab) renderUnifiedBookmarks(box, tab.kind).catch(()=>{});
  });
}
async function startBookmarkEdit(bm){
  // Open its settings (without connecting) so cfg can be edited, then
  // the bookmark panel's save button captures name/pane + that cfg.
  const pane = panes[Math.max(0, Math.min(3, bm.pane|0))];
  if(pane.idx >= visibleCount()) setLayout('2x2');
  setActive(pane.idx);
  let tab = (pane.featTabs || []).find(x=>bmTabMatches(x, bm));
  const createdTab = !tab;
  if(!tab) tab = addFeatureTab(pane.idx, bm.kind, JSON.parse(JSON.stringify(bm.cfg || {})));
  if(!tab){ toast('탭이 가득 차서 북마크를 수정할 수 없어요'); return; }
  if(bm.kind !== 'local')
    Object.assign(tab.cfg, JSON.parse(JSON.stringify(bm.cfg || {})));
  bmResetRemoteState(tab);
  tab._suppressSwitchRefresh = true; // editing must not connect
  switchFeatTab(pane, pane.featTabs.indexOf(tab));
  bmEditing = {id:bm.id, pane, tab, createdTab, oldPane:bm.pane,
    name:bm.name, paneIdx:bm.pane, nameDraft:bm.name, paneDraft:bm.pane};
  showBookmarkPanel();
  toast('북마크 수정: 이름·창을 고치고, 설정은 해당 탭 ⚙에서 고친 뒤 수정 저장을 누르세요.');
}
function showBookmarkPanel(){
  const el = showSidePane('settings-panel', true);
  if(!el) return;
  el.dataset.tabId = 'bookmarks';
  const pane = panes[activeSet];
  const tab = pane && pane.featTabs ? featActiveTab(pane) : null;
  const kindLabel = tab ? FEAT_KINDS[tab.kind].label : '';
  el.innerHTML = `
    <div class="bigpanel">
      <div class="bigpanel-head"><b>⭐ 기능 북마크</b>
        <button class="bp-close">✕ 닫기</button></div>
      <p class="hint">북마크를 클릭하면 지정된 창에 그 기능 탭이 열리고
        저장된 정보로 접속·연결까지 실행돼요.</p>
      <div class="bp-grid">
        <label>북마크 이름<input id="bm-name" type="text"
          value="${esc(bmEditing ? (bmEditing.nameDraft ?? bmEditing.name ?? '') : '')}"
          placeholder="예: 집 FTP"></label>
        <label>지정 창<select id="bm-pane">
          ${[0,1,2,3].map(i=>`<option value="${i}" ${i===(bmEditing ? (bmEditing.paneDraft ?? bmEditing.paneIdx) : activeSet)?'selected':''}>창 ${i+1}</option>`).join('')}
        </select></label>
        <label>기능별 보기<select id="bm-filter">
          <option value="">전체</option>
          ${Object.keys(FEAT_KINDS).map(k=>`<option value="${k}">${FEAT_KINDS[k].icon} ${FEAT_KINDS[k].label}</option>`).join('')}
        </select></label>
      </div>
      <div class="bp-btns">
        <button id="bm-save-current">${bmEditing
          ? '수정 저장 (이름·창·현재 설정)'
          : `현재 활성 창 설정 저장 (${esc(kindLabel)}, 창 ${activeSet+1})`}</button>
        ${bmEditing ? '<button id="bm-cancel-edit">수정 취소</button>' : ''}
      </div>
      <div id="bm-list"></div>
      <pre id="settings-log" class="bp-log" data-tab-id="bookmarks"></pre>
    </div>`;
  el.querySelector('.bp-close').onclick=()=>{ bmEditing = null; closePanel(el); };
  const cancelEdit = el.querySelector('#bm-cancel-edit');
  if(cancelEdit) cancelEdit.onclick=()=>{ bmEditing = null; showBookmarkPanel(); };
  const nameInp0 = el.querySelector('#bm-name');
  const paneSel0 = el.querySelector('#bm-pane');
  if(nameInp0) nameInp0.oninput=()=>{
    if(bmEditing) bmEditing.nameDraft = nameInp0.value; };
  if(paneSel0) paneSel0.onchange=()=>{
    if(bmEditing) bmEditing.paneDraft = +paneSel0.value; };
  const renderList = async ()=>{
    await loadFeatBookmarks();
    if(!el.isConnected || el.dataset.tabId !== 'bookmarks') return;
    const filterEl = el.querySelector('#bm-filter');
    const filter = filterEl ? filterEl.value : '';
    const box = el.querySelector('#bm-list');
    if(!box) return;
    const kinds = filter ? [filter] : Object.keys(FEAT_KINDS);
    box.innerHTML = kinds.map(k=>{
      const items = featBookmarks.items.filter(b=>b.kind === k);
      if(!items.length) return '';
      return `<div class="side-head">${FEAT_KINDS[k].icon} ${FEAT_KINDS[k].label} (${items.length})</div>` +
        items.map(bookmarkRowHTML).join('');
    }).join('') || '<span class="hint">저장된 북마크 없음</span>';
    wireBookmarkRows(box);
  };
  el.querySelector('#bm-filter').onchange = ()=>renderList().catch(()=>{});
  el.querySelector('#bm-save-current').onclick = async ()=>{
    const name = el.querySelector('#bm-name').value.trim();
    const paneIdx = +el.querySelector('#bm-pane').value;
    const log = el.querySelector('#settings-log');
    try{
      if(bmEditing){
        const editing = bmEditing;
        await loadFeatBookmarks();
        const bm = featBookmarks.items.find(b=>b.id === editing.id);
        if(bm){
          bm.name = name || bm.name;
          bm.pane = paneIdx;
          if(editing.tab && editing.tab.kind === bm.kind)
            bm.cfg = cfgFromTab(editing.pane, editing.tab);
          await saveFeatBookmarks();
          log.textContent = `북마크 수정했어요: ⭐ ${bm.name} (창 ${bm.pane+1})`;
        }
        if(editing.createdTab && editing.tab && bm && bm.pane !== editing.oldPane){
          const ti = editing.pane.featTabs.indexOf(editing.tab);
          if(ti >= 0 && editing.pane.featTabs.length > 1)
            closeFeatTab(editing.pane, ti);
        }
        bmEditing = null;
        showBookmarkPanel();
        return;
      }
      const p = panes[activeSet];
      const t2 = featActiveTab(p);
      log.textContent = await saveFeatBookmarkFromTab(p, t2, name, paneIdx);
      renderList().catch(()=>{});
    }catch(e){ log.textContent = String(e); }
  };
  renderList().catch(()=>{});
}
/* Inject "save current settings as bookmark" into feature settings. */
function injectBookmarkSaveBox(){
  const panel = document.getElementById('settings-panel');
  if(!panel || panel.classList.contains('hidden')) return;
  if(panel.dataset.tabId === 'bookmarks') return;
  const big = panel.querySelector('.bigpanel');
  if(!big || big.querySelector('.feat-bm-box')) return;
  const tab = featTabById.get(panel.dataset.tabId);
  if(!tab) return;
  const pane = panes.find(p=>(p.featTabs || []).includes(tab));
  if(!pane) return;
  // The old per-kind save button now saves unified too; hide it so
  // there is one save path with name + designated pane.
  big.querySelectorAll('[data-act="bm-save"]').forEach(b=>b.classList.add('hidden'));
  const box = document.createElement('div');
  box.className = 'feat-bm-box sched-box';
  box.innerHTML = `
    <div class="side-head">⭐ 이 설정을 북마크로 저장</div>
    <label>북마크 이름<input class="bm-save-name" type="text"
      value="${esc(tab.cfg.bmName || tab.cfg.name || '')}"
      placeholder="${esc(FEAT_KINDS[tab.kind].label)} 북마크"></label>
    <label>지정 창<select class="bm-save-pane">
      ${[0,1,2,3].map(i=>`<option value="${i}" ${i===pane.idx?'selected':''}>창 ${i+1}</option>`).join('')}
    </select></label>
    <button class="bm-save-btn" type="button">⭐ 북마크 저장</button>
    <p class="hint">저장한 북마크는 위 ⭐ 북마크에서 클릭하면 지정된 창에 열려 접속해요.</p>`;
  const log = big.querySelector('#settings-log');
  if(log) big.insertBefore(box, log); else big.appendChild(box);
  box.querySelector('.bm-save-btn').onclick = async ()=>{
    try{
      const msg = await saveFeatBookmarkFromTab(pane, tab,
        box.querySelector('.bm-save-name').value.trim(),
        +box.querySelector('.bm-save-pane').value);
      featLog(pane, tab, msg);
    }catch(e){ featLog(pane, tab, e); }
  };
  if(tab.kind === 'rclone') updateSchedDisplay(tab);
}

/* ================= 2. hover file-info popup ================= */
let hoverTimer = null, hoverEl = null, hoverPos = null, hoverSeq = 0;
function hideHoverInfo(){
  clearTimeout(hoverTimer); hoverTimer = null; hoverEl = null; hoverSeq++;
  const el = document.getElementById('hover-info');
  if(el) el.classList.add('hidden');
}
window.hideHoverInfo = hideHoverInfo;
function hoverRows(rows){
  return rows.filter(r=>r && r[1] !== undefined && r[1] !== null && r[1] !== '')
    .map(r=>`<b>${esc(r[0])}</b><span>${esc(String(r[1]))}</span>`).join('');
}
function showHoverHTML(html, x, y){
  const el = document.getElementById('hover-info');
  if(!el) return;
  el.innerHTML = html;
  el.classList.remove('hidden');
  const r = el.getBoundingClientRect();
  el.style.left = Math.max(4, Math.min(x + 16, innerWidth - r.width - 8)) + 'px';
  el.style.top = Math.max(4, Math.min(y + 18, innerHeight - r.height - 8)) + 'px';
}
function localHoverHTML(info, thumb){
  const kind = info.is_dir ? '폴더' : (info.is_zip ? 'zip' : info.is_image ? '이미지' : '파일');
  const size = info.is_dir
    ? (info.items === null || info.items === undefined
        ? '항목 수 확인 중… (폴더 용량은 계산하지 않음)'
        : `항목 ${info.items}${info.items_capped ? '개 이상' : '개'} (폴더 용량은 계산하지 않음)`)
    : fmtSize(info.size);
  return `${thumb ? `<img class="hover-thumb" src="${thumb}" alt="">` : ''}
    <div class="hover-name">${esc(info.name)}</div>
    <div class="kv hover-kv">${hoverRows([
      ['종류', kind + (info.is_symlink ? ' · 심볼릭 링크' : '')],
      ['크기', size],
      ['이미지 크기', info.image_width ? `${info.image_width}×${info.image_height}` : ''],
      ['수정일', info.modified ? fmtDate(info.modified) : ''],
      ['권한', info.permissions],
      ['소유자', info.owner],
      ['경로', info.path],
    ])}</div>`;
}
async function hoverForLocal(path, entry, x, y, seq){
  const base = entry ? {
    name:entry.name, path:entry.path, is_dir:entry.is_dir,
    is_zip:entry.is_zip, is_image:entry.is_image,
    is_symlink:entry.is_symlink, size:entry.size,
    modified:entry.modified, items:null,
  } : {name:baseOf(path), path, is_dir:true, size:0, modified:0, items:null};
  showHoverHTML(localHoverHTML(base), x, y);
  try{
    const info = await invoke('file_info', {path});
    if(seq !== hoverSeq || !hoverEl) return;
    let thumb = '';
    if(info.image_width || (entry && entry.is_image)){
      try{ thumb = await invoke('thumbnail', {path, size:192}); }catch(e){}
    }
    if(seq !== hoverSeq || !hoverEl) return;
    showHoverHTML(localHoverHTML(Object.assign({}, base, info), thumb), x, y);
  }catch(e){ /* keep the basic info already shown */ }
}
function hoverResolve(target){
  if(!target || !target.closest) return null;
  if(target.closest('button,input,select,textarea,a,#ctx,#hover-info,.term')) return null;
  const setEl = target.closest('.pane-set');
  const pane = setEl ? panes[+setEl.dataset.set] : null;
  const row = target.closest('.list [data-path]');
  if(row && pane){
    const entry = pane.entryByPath(row.dataset.path);
    if(entry) return {el:row, run:(x,y,seq)=>hoverForLocal(entry.path, entry, x, y, seq)};
  }
  const ts = target.closest('.ts-row[data-ts-path]');
  if(ts && ts.dataset.tsPath){
    const sizeText = (ts.querySelector('.ts-size') || {}).textContent || '';
    const isDir = ts.dataset.tsDir !== '0';
    return {el:ts, run:async (x,y,seq)=>{
      await hoverForLocal(ts.dataset.tsPath,
        {name:baseOf(ts.dataset.tsPath), path:ts.dataset.tsPath,
         is_dir:isDir, size:null, modified:0}, x, y, seq);
      const kv = document.querySelector('#hover-info .hover-kv');
      if(kv && sizeText && seq === hoverSeq)
        kv.insertAdjacentHTML('beforeend',
          `<b>TreeSize</b><span>${esc(sizeText)} (스캔한 용량)</span>`);
    }};
  }
  const side = target.closest('.side-item[data-side]');
  if(side) return {el:side, run:(x,y,seq)=>hoverForLocal(side.dataset.side, null, x, y, seq)};
  const feat = target.closest('.feat-row');
  if(feat && pane && pane.featTabs){
    const tab = featActiveTab(pane);
    const item = tab && tab._items ? tab._items[+feat.dataset.i] : null;
    if(tab && item){
      return {el:feat, run:(x,y)=>{
        let rows;
        if(tab.kind === 'ftp' || tab.kind === 'ssh'){
          rows = [['종류', item.is_dir ? '폴더' : '파일'],
            ['크기', item.is_dir ? '원격 폴더 전체 크기는 계산하지 않음'
              : fmtSize(parseInt(item.size, 10) || 0)],
            ['경로', remoteJoin(tab.cfg.path, item.name)],
            ['서버', `${tab.cfg.user ? tab.cfg.user + '@' : ''}${tab.cfg.host}:${tab.cfg.port}`]];
        }else if(tab.kind === 'rclone'){
          rows = [['종류', item.is_dir ? '폴더' : '파일'],
            ['크기', item.is_dir ? '원격 폴더 전체 크기는 계산하지 않음'
              : fmtSize(item.size)],
            ['수정일', item.modified ? String(item.modified).replace('T',' ').slice(0,19) : ''],
            ['경로', (tab.cfg.remote || '') + (tab.cfg.path || '') + '/' + item.name]];
        }else if(tab.kind === 'backup'){
          rows = [['종류','백업'], ['수정일', item.modified], ['경로', item.path]];
        }else if(tab.kind === 'net'){
          rows = [['종류','네트워크 드라이브'], ['형식', item.fstype],
            ['원본', item.source], ['경로', item.mountpoint]];
        }else return;
        showHoverHTML(`<div class="hover-name">${esc(item.name || item.mountpoint || '')}</div>
          <div class="kv hover-kv">${hoverRows(rows)}</div>`, x, y);
      }};
    }
    if(tab && tab.kind === 'net' && feat.dataset.mount)
      return {el:feat, run:(x,y,seq)=>hoverForLocal(feat.dataset.mount, null, x, y, seq)};
  }
  return null;
}
function wireHover(){
  document.addEventListener('mouseover', (ev)=>{
    if(S.hoverInfo === false) return;
    const found = hoverResolve(ev.target);
    if(!found){ if(hoverEl && !hoverEl.contains(ev.target)) hideHoverInfo(); return; }
    if(found.el === hoverEl) return;
    hideHoverInfo();
    hoverEl = found.el;
    hoverPos = {x:ev.clientX, y:ev.clientY};
    const seq = ++hoverSeq;
    hoverTimer = setTimeout(()=>{ if(hoverEl === found.el) found.run(hoverPos.x, hoverPos.y, seq); }, 800);
  });
  document.addEventListener('mousemove', (ev)=>{
    if(!hoverEl) return;
    const dx = ev.clientX - hoverPos.x, dy = ev.clientY - hoverPos.y;
    if(dx*dx + dy*dy > 144){
      const el = hoverEl;
      hideHoverInfo();
      // Restart the wait at the new position if still on the same row.
      const found = hoverResolve(ev.target);
      if(found && found.el === el && S.hoverInfo !== false){
        hoverEl = el; hoverPos = {x:ev.clientX, y:ev.clientY};
        const seq = ++hoverSeq;
        hoverTimer = setTimeout(()=>{ if(hoverEl === el) found.run(hoverPos.x, hoverPos.y, seq); }, 800);
      }
    }
  });
  document.addEventListener('mouseout', (ev)=>{
    if(hoverEl && !hoverEl.contains(ev.relatedTarget)) hideHoverInfo();
  });
  document.addEventListener('scroll', hideHoverInfo, true);
  document.addEventListener('dragstart', hideHoverInfo, true);
  document.addEventListener('mousedown', hideHoverInfo, true);
  document.addEventListener('contextmenu', hideHoverInfo, true);
  addEventListener('resize', hideHoverInfo);
}

/* ================= 3. tree / feature-row right-click ================= */
function markCtxSelected(el){
  document.querySelectorAll('.ctx-selected').forEach(x=>x.classList.remove('ctx-selected'));
  if(el) el.classList.add('ctx-selected');
}
async function showProperties(path){
  try{
    const info = await invoke('file_info', {path});
    const box = openDialogPane(`<h3>${esc(info.name)}</h3>
      <div class="kv">${hoverRows([
        ['종류', info.is_dir ? '폴더' : '파일'],
        ['크기', info.is_dir ? `항목 ${info.items ?? '—'}개 (전체 크기는 우클릭 “크기 보기”)` : fmtSize(info.size)],
        ['이미지 크기', info.image_width ? `${info.image_width}×${info.image_height}` : ''],
        ['수정일', info.modified ? fmtDate(info.modified) : ''],
        ['권한', info.permissions], ['소유자', info.owner], ['경로', info.path],
      ])}</div>
      <div class="modal-btns"><button id="prop-close" class="primary">닫기</button></div>`);
    if(box) document.getElementById('prop-close').onclick = ()=>closeDialogPane();
  }catch(e){ toast(String(e)); }
}
function openLocalInPane(pane, path, isDir){
  setActive(pane.idx);
  if(pane.featTabs && featActiveTab(pane).kind !== 'local'){
    const li = pane.featTabs.findIndex(x=>x.kind === 'local');
    if(li >= 0) switchFeatTab(pane, li);
    else if(!addFeatureTab(pane.idx, 'local')){
      toast('탭이 가득 차서 로컬 탭을 열 수 없어요');
      return;
    }
  }
  if(isDir) pane.navigate({kind:'dir', path});
  else{
    pane.navigate({kind:'dir', path:parentOf(path)});
    setTimeout(()=>{ pane.selected = new Set([path]); pane.renderList(); pane.renderPreview(); }, 300);
  }
}
function localPathMenu(pane, path, isDir, extra){
  const items = [];
  items.push(['열기', ()=>openLocalInPane(pane, path, isDir)]);
  items.push(['새 탭에서 열기', ()=>{
    if(!addFeatureTab(pane.idx, 'local')) return; // tab limit
    openLocalInPane(pane, path, isDir);
  }]);
  const dest = pane.destPane ? pane.destPane() : null;
  if(dest) items.push([`다른 창(창 ${dest.idx+1})에서 열기`,
    ()=>openLocalInPane(dest, path, isDir)]);
  items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
    x:(window.__lastCtx26 || {}).x || innerWidth/2,
    y:(window.__lastCtx26 || {}).y || 120,
    name:baseOf(path), path, isDir,
    knownSize:isDir ? null : undefined,
    total:(pane.featTabs && featActiveTab(pane) && featActiveTab(pane)._tsRoot)
      ? featActiveTab(pane)._tsRoot.size : 0}).catch(()=>{})]);
  if(extra && extra.length) items.push('-', ...extra);
  items.push('-');
  items.push(['복사', ()=>{ clipboard = {paths:[path], mv:false};
    panes.forEach(p=>p.renderToolbar()); toast('복사: ' + path); }]);
  items.push(['잘라내기 (이동)', ()=>{ clipboard = {paths:[path], mv:true};
    panes.forEach(p=>p.renderToolbar()); toast('잘라내기: ' + path); }]);
  items.push(['이름 바꾸기', ()=>promptModal('이름 바꾸기', baseOf(path), async (name)=>{
    await invoke('rename', {path, newName:name});
    panes.forEach(p=>{ if(p.visible) p.load(); p.renderSidebar(); });
  })]);
  items.push(['삭제 (휴지통)', async ()=>{
    const ok = await confirmModal('삭제', [path + ' 을(를) 휴지통으로 보낼까요?'], '휴지통으로');
    if(!ok) return;
    await invoke('trash', {paths:[path]});
    panes.forEach(p=>{ if(p.visible) p.load(); p.renderSidebar(); });
  }]);
  items.push('-');
  if(isDir) items.push(['북마크에 추가 (폴더)', ()=>{
    if(!S.bookmarks.includes(path)){ S.bookmarks.push(path); persistSets(); renderAllSidebars(); }
    toast('폴더 북마크 추가: ' + path);
  }]);
  items.push(['경로 복사', ()=>{
    navigator.clipboard.writeText(path).then(()=>toast(path)).catch(()=>toast(path)); }]);
  items.push(['속성 / 정보', ()=>showProperties(path)]);
  return items;
}
function wireTreeContextMenu(){
  document.addEventListener('contextmenu', (ev)=>{
    if(ev.defaultPrevented) return;
    const setEl = ev.target.closest && ev.target.closest('.pane-set');
    const pane = setEl ? panes[+setEl.dataset.set] : null;
    if(!pane) return;
    // Local file rows and Dock cells already have their own menus.
    if(ev.target.closest('.list [data-path], .dock-cell')) return;
    const ts = ev.target.closest('.ts-row[data-ts-path]');
    if(ts && ts.dataset.tsPath){
      ev.preventDefault();
      setActive(pane.idx); markCtxSelected(ts);
      pane.selected = new Set([ts.dataset.tsPath]);
      const tab = featActiveTab(pane);
      const path = ts.dataset.tsPath;
      const isDir = ts.dataset.tsDir !== '0';
      showMenu(ev.clientX, ev.clientY, localPathMenu(pane, path, isDir, isDir ? [
        ['이 폴더로 TreeSize 스캔', ()=>{
          tab.cfg.path = path; syncSettingsInputs(pane, tab);
          refreshFeatView(pane, tab).catch(()=>{}); }],
        ['TreeSize 새로고침 (다시 스캔)', ()=>{ tab._tsForce = true; refreshFeatView(pane, tab).catch(()=>{}); }],
      ] : [['TreeSize 새로고침 (다시 스캔)', ()=>{ tab._tsForce = true; refreshFeatView(pane, tab).catch(()=>{}); }]]));
      return;
    }
    const side = ev.target.closest('.side-item[data-side]');
    if(side){
      ev.preventDefault();
      setActive(pane.idx); markCtxSelected(side);
      pane.selected = new Set([side.dataset.side]);
      showMenu(ev.clientX, ev.clientY, localPathMenu(pane, side.dataset.side, true, [
        ['트리 펼치기/접기', ()=>pane.toggleTree(side.dataset.side)],
        ['새로고침', ()=>{ pane.loadTreeChildren(side.dataset.side); pane.renderSidebar(); }],
      ]));
      return;
    }
    const feat = ev.target.closest('.feat-row');
    if(feat && pane.featTabs){
      const tab = featActiveTab(pane);
      const item = tab && tab._items ? tab._items[+feat.dataset.i] : null;
      if(!tab || !item) return;
      ev.preventDefault();
      setActive(pane.idx); markCtxSelected(feat);
      const items = [];
      if(tab.kind === 'ftp' || tab.kind === 'ssh'){
        const rp = remoteJoin(tab.cfg.path, item.name);
        if(item.is_dir) items.push(['열기', ()=>{
          if(typeof r25Go === 'function') r25Go(pane, tab, rp);
          else { tab.cfg.path = rp; syncSettingsInputs(pane, tab);
            refreshFeatView(pane, tab).catch(()=>{}); } }]);
        else items.push(['다운로드', async ()=>{
          try{ featLog(pane, tab, await invoke(tab.kind + '_download',
            Object.assign(remoteConn(tab),
              {remotePath:rp, localDir:featDownloadDir(tab.cfg)})));
            panes.forEach(p=>{ if(p.visible) p.load(); });
          }catch(e){ featStatus(pane, tab, String(e)); } }]);
        items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
          x:ev.clientX, y:ev.clientY, name:item.name, path:rp,
          isDir:item.is_dir, knownSize:parseInt(item.size, 10) || 0,
          remoteNote:true}).catch(()=>{})]);
        items.push(['원격 경로 복사', ()=>{
          navigator.clipboard.writeText(rp).then(()=>toast(rp)).catch(()=>toast(rp)); }]);
      }else if(tab.kind === 'rclone'){
        const rp = (tab.cfg.remote || '') + (tab.cfg.path || '') + '/' + item.name;
        if(item.is_dir) items.push(['열기', ()=>{
          const np = (tab.cfg.path || '').replace(/\/?$/, '/') + item.name;
          if(typeof r25Go === 'function') r25Go(pane, tab, np);
          else { tab.cfg.path = np; syncSettingsInputs(pane, tab);
            refreshFeatView(pane, tab).catch(()=>{}); } }]);
        items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
          x:ev.clientX, y:ev.clientY, name:item.name, path:rp,
          isDir:item.is_dir, knownSize:item.size || 0, remoteNote:true}).catch(()=>{})]);
        items.push(['원격 경로 복사', ()=>{
          navigator.clipboard.writeText(rp).then(()=>toast(rp)).catch(()=>toast(rp)); }]);
      }else if(tab.kind === 'backup'){
        items.push(['이 창에서 열기', ()=>openLocalInPane(pane, item.path, true)]);
        items.push(['경로 복사', ()=>{
          navigator.clipboard.writeText(item.path).then(()=>toast(item.path)).catch(()=>toast(item.path)); }]);
        items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
          x:ev.clientX, y:ev.clientY, name:item.name || baseOf(item.path),
          path:item.path, isDir:true}).catch(()=>{})]);
        items.push(['속성 / 정보', ()=>showProperties(item.path)]);
      }else if(tab.kind === 'net'){
        items.push(['이 창에서 열기', ()=>openLocalInPane(pane, item.mountpoint, true)]);
        items.push(['경로 복사', ()=>{
          navigator.clipboard.writeText(item.mountpoint).then(()=>toast(item.mountpoint)).catch(()=>toast(item.mountpoint)); }]);
        items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
          x:ev.clientX, y:ev.clientY, name:item.mountpoint,
          path:item.mountpoint, isDir:true}).catch(()=>{})]);
        items.push(['속성 / 정보', ()=>showProperties(item.mountpoint)]);
      }
      items.push('-');
      items.push(['새로고침', ()=>refreshFeatView(pane, tab).catch(()=>{})]);
      items.push(['설정 (오른쪽 패널)', ()=>showFeatSettings(pane, tab)]);
      showMenu(ev.clientX, ev.clientY, items);
    }
  });
  document.addEventListener('click', (ev)=>{
    if(!ev.target.closest('#ctx')) markCtxSelected(null);
  });
}

/* ================= init ================= */
let feat20Inited = false;
function initFeat20(){
  if(feat20Inited) return;
  if(!Array.isArray(panes) || panes.length !== 4 || !panes[0].featTabs) return;
  feat20Inited = true;
  const bmBtn = document.getElementById('feat-bm-btn');
  if(bmBtn) bmBtn.onclick = ()=>showBookmarkPanel();
  wireHover();
  wireTreeContextMenu();
  // Schedule: check every 15s while the app is open.
  setInterval(schedTick, 15000);
  schedTick();
  // Settings panel: inject bookmark-save box + schedule display updates.
  const panel = document.getElementById('settings-panel');
  if(panel){
    new MutationObserver(()=>injectBookmarkSaveBox())
      .observe(panel, {childList:true, subtree:false});
    panel.addEventListener('change', (ev)=>{
      const tab = featTabById.get(panel.dataset.tabId);
      if(!tab) return;
      if(ev.target.dataset && ev.target.dataset.schedDay !== undefined){
        const days = [...panel.querySelectorAll('[data-sched-day]:checked')]
          .map(x=>+x.dataset.schedDay).sort();
        tab.cfg.schedDays = days;
        persistSets();
      }
      if(tab.kind === 'rclone') updateSchedDisplay(tab);
    });
    panel.addEventListener('input', ()=>{
      const tab = featTabById.get(panel.dataset.tabId);
      if(tab && tab.kind === 'rclone') updateSchedDisplay(tab);
    });
  }
  loadFeatBookmarks().catch(()=>{});
}
(function waitFeat20(){
  if(Array.isArray(panes) && panes.length === 4 && panes[0].featTabs) initFeat20();
  else setTimeout(waitFeat20, 50);
})();
window.__feat20 = {nextSchedRun, schedDayMatches, schedParseTime,
  openFeatBookmark, loadFeatBookmarks, runRcloneSchedule};
