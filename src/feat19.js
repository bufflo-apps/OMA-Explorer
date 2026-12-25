'use strict';
/* OMA-Explorer v19 (Bufflo, 2026-12-22 14:33 KST):
   - Main screen is 2x2 = 4 panes. Each pane has its own tab bar; the
     + button adds a tab (local explorer / rclone / TreeSize / Dock /
     backup-restore / network / FTP / SSH) that runs INSIDE that pane.
     The same feature may be opened in several panes at once.
   - Settings (connection info, bookmarks, passwords, rclone source/
     remote, backup folders...) live ONLY in the right settings panel.
     Display (file lists, trees, dock icons) lives in the 2x2 pane tabs.
   - Drag & drop between panes: copy by default, Shift+drop = move
     (local->local). Local->FTP/SSH uploads, FTP/SSH->local downloads,
     local<->rclone copies, local->mounted network folder copies,
     local->Dock registers, local->backup backs up. Unsupported
     combinations show the reason in one line inside the target pane.
   No separate section beside/below, no screen-covering popup: the only
   right-hand area is the settings panel (dialogs/viewer share it). */

const FEAT_KINDS = {
  local:    {icon:'📁', label:'로컬탐색기'},
  rclone:   {icon:'☁', label:'rclone'},
  treesize: {icon:'🌳', label:'TreeSize'},
  dock:     {icon:'🚀', label:'Dock'},
  backup:   {icon:'💾', label:'백업·복원'},
  net:      {icon:'🌐', label:'네트워크'},
  ftp:      {icon:'📡', label:'FTP'},
  ssh:      {icon:'🔑', label:'SSH'},
  buildtest:{icon:'🔨', label:'BuildTest'},
};
let featSeq = 1;
const featTabById = new Map();

/* Audit helpers: numeric clamping, download dir, URL credential
   stripping, connection identity, refresh generation tokens. */
function featClampInt(v, min, max, def){
  const n = Math.round(+v);
  if(!isFinite(n)) return def;
  return Math.max(min, Math.min(max, n));
}
function featNumRange(tab, key){
  switch(key){
    case 'port': return [1, 65535, tab && tab.kind === 'ftp' ? 21 : 22];
    case 'transfers': return [1, 32, 2];
    case 'checkers': return [1, 32, 4];
    case 'cell': return [40, 160, 72];
    case 'conc': return [1, 16, 8];
    case 'memLimit': return [0, 16384, 8192];
    default: return null;
  }
}
function featDownloadDir(cfg){
  const v = cfg && String(cfg.local || '').trim();
  // '~/다운로드' was the old hard-coded default; it may not exist on
  // non-Korean systems. '~/Downloads' is expanded by the backend.
  if(!v || v === '~/다운로드') return '~/Downloads';
  return v;
}
function featStripUrlCreds(url){
  const str = String(url || '');
  try{
    const u = new URL(str);
    if(u.username || u.password){ u.username = ''; u.password = ''; return u.toString(); }
    return str;
  }catch(e){
    return str.replace(/^([a-z][a-z0-9+.-]*:\/\/)[^/@\s]+@/i, '$1');
  }
}
function featConnKey(tab){
  const c = (tab && tab.cfg) || {};
  if(tab && tab.kind === 'rclone') return 'rclone|' + (c.remote || '');
  if(tab && (tab.kind === 'ftp' || tab.kind === 'ssh'))
    return [tab.kind, c.host || '', featClampInt(c.port, 1, 65535, 0),
      c.user || '', c.password || ''].join('|');
  return (tab && tab.kind) || '';
}
function featNextGen(tab, gen){
  return gen !== undefined ? gen : (tab._featGen = (tab._featGen || 0) + 1);
}
function featGenStale(tab, gen){
  return gen !== undefined && gen !== tab._featGen;
}

function featDefaultCfg(kind, pane){
  const cur = (()=>{ try{ return pane.curDir(); }catch(e){ return homePath || ''; } })();
  switch(kind){
    case 'rclone': return {src:cur, remote:'', path:'', mountpoint:'~/rclone-mount',
      transfers:2, checkers:4, bmName:'', local:'~/Downloads',
      schedOn:false, schedTime:'03:00', schedRepeat:'daily',
      schedDays:[1,2,3,4,5], schedMode:'copy', schedLast:'', schedLastFired:''};
    case 'treesize': return {path:cur};
    case 'dock': return {search:'', cell:72, grid:'', showNames:true,
      addInput:'', addName:'', appSearch:'', appGroup:''};
    case 'backup': return {src:cur, dest:'', target:cur};
    case 'net': return {name:'', url:''};
    case 'ftp': return {name:'', host:'', port:21, user:'', password:'',
      path:'/', local:'~/Downloads', conc:8, file:''};
    case 'ssh': return {name:'', host:'', port:22, user:'', password:'',
      path:'~', local:'~/Downloads', conc:8, file:''};
    case 'buildtest': return {sourceDir:'', targetDir:'',
      autoWatch:true, autoKinds:'', memLimit:8192};
    default: return {};
  }
}
function featNewTab(kind, pane, cfg, state){
  const tab = {id:'f'+(featSeq++), kind,
    cfg:Object.assign(featDefaultCfg(kind, pane), cfg || {}),
    state:state || {}, _el:null, _items:null};
  if(tab.cfg.local === '~/다운로드') tab.cfg.local = '~/Downloads';
  for(const key of ['port','transfers','checkers','cell','conc','memLimit']){
    const r = featNumRange(tab, key);
    if(r && tab.cfg[key] !== undefined)
      tab.cfg[key] = featClampInt(tab.cfg[key], r[0], r[1], r[2]);
  }
  featTabById.set(tab.id, tab);
  return tab;
}
// Layout state saved/restored via settings.json (S.sets[i].featTabs).
// Passwords are NOT written into the layout state; they stay in the
// bookmark files (0600) as before and are refilled from a bookmark.
function featSerializeTab(tab){
  const cfg = Object.assign({}, tab.cfg);
  delete cfg.password; delete cfg.file;
  if(tab.kind === 'net' && cfg.url) cfg.url = featStripUrlCreds(cfg.url);
  if(cfg.local === '~/다운로드') cfg.local = '~/Downloads';
  for(const key of ['port','transfers','checkers','cell','conc','memLimit']){
    const r = featNumRange(tab, key);
    if(r && cfg[key] !== undefined)
      cfg[key] = featClampInt(cfg[key], r[0], r[1], r[2]);
  }
  const state = {};
  if(tab.state && tab.state.path) state.path = tab.state.path;
  return {kind:tab.kind, cfg, state};
}
function featRestoreTabs(pane){
  const saved = (Array.isArray(S.sets) && S.sets[pane.idx]) || {};
  let tabs = [];
  if(Array.isArray(saved.featTabs)){
    tabs = saved.featTabs.filter(x=>x && FEAT_KINDS[x.kind])
      .slice(0, 12).map(x=>featNewTab(x.kind, pane, x.cfg, x.state));
  }
  if(!tabs.length) tabs = [featNewTab('local', pane)];
  pane.featTabs = tabs;
  pane.featActive = Math.max(0, Math.min(tabs.length-1, saved.featActive|0));
}

function featActiveTab(pane){ return pane.featTabs[pane.featActive]; }
function featStatus(pane, tab, msg){
  if(tab && tab._el){
    const el = tab._el.querySelector('.feat-status');
    if(el) el.textContent = msg;
  }
  if(pane) pane.q('.status-left') && (pane.q('.status-left').textContent = msg);
}
function featLog(pane, tab, msg){
  featStatus(pane, tab, String(msg).split('\n')[0]);
  const el = document.getElementById('settings-log');
  if(el && el.dataset.tabId === (tab && tab.id))
    el.textContent = capLogText(msg);
}

function renderFeatTabs(pane){
  const bar = pane.root.querySelector('.feat-tabbar');
  if(!bar) return;
  bar.innerHTML =
    `<div class="feat-tabs">` + pane.featTabs.map((tab,i)=>{
      const m = FEAT_KINDS[tab.kind];
      return `<div class="feat-tab ${i===pane.featActive?'on':''}" data-feat-tab="${i}"
        title="${m.label} — 이 창 안에서 실행">
        <span>${m.icon} ${m.label}</span>
        ${pane.featTabs.length>1?`<span class="x" data-feat-close="${i}" title="탭 닫기">✕</span>`:''}
      </div>`;
    }).join('') + `</div>
    <button class="feat-add icon-btn" title="이 창에 탭 추가 (로컬탐색기·rclone·TreeSize·Dock·백업복원·네트워크·FTP·SSH·BuildTest)">＋</button>
    <button class="feat-settings icon-btn" title="설정 (오른쪽 설정 패널)">⚙ 설정</button>`;
  bar.querySelectorAll('[data-feat-tab]').forEach(el=>el.onclick=(ev)=>{
    if(ev.target.dataset.featClose !== undefined) return;
    setActive(pane.idx);
    switchFeatTab(pane, +el.dataset.featTab);
  });
  bar.querySelectorAll('[data-feat-close]').forEach(el=>el.onclick=(ev)=>{
    ev.stopPropagation();
    closeFeatTab(pane, +el.dataset.featClose);
  });
  bar.querySelector('.feat-add').onclick=(ev)=>{
    setActive(pane.idx);
    const items = Object.keys(FEAT_KINDS).map(kind=>[
      `${FEAT_KINDS[kind].icon} ${FEAT_KINDS[kind].label} 탭 추가`,
      ()=>addFeatureTab(pane.idx, kind)]);
    showCtxMenuAt(ev.currentTarget, items);
  };
  bar.querySelector('.feat-settings').onclick=()=>{
    setActive(pane.idx);
    showFeatSettings(pane, featActiveTab(pane));
  };
}

function switchFeatTab(pane, i){
  pane.featActive = Math.max(0, Math.min(pane.featTabs.length-1, i|0));
  const tab = featActiveTab(pane);
  const hadEl = !!tab._el;
  const localView = pane.root.querySelector('.local-view');
  const featView = pane.root.querySelector('.feat-view');
  renderFeatTabs(pane);
  if(tab.kind === 'local'){
    localView.classList.remove('hidden');
    featView.classList.add('hidden');
    pane.applyPaneSize();
  }else{
    localView.classList.add('hidden');
    featView.classList.remove('hidden');
    if(!tab._el){
      tab._el = document.createElement('div');
      tab._el.className = 'feat-pane';
      tab._el.dataset.kind = tab.kind;
      featView.appendChild(tab._el);
      renderFeatView(pane, tab);
    }
    featView.querySelectorAll('.feat-pane').forEach(el=>
      el.classList.toggle('hidden', el !== tab._el));
  }
  // Settings panel follows a tab switch in its own pane (or a close
  // that removed its tab); it never keeps showing a stale tab.
  const panel = document.getElementById('settings-panel');
  if(panel && !panel.classList.contains('hidden') &&
     panel.dataset.tabId && panel.dataset.tabId !== 'bookmarks' &&
     panel.dataset.tabId !== tab.id){
    const panelTab = featTabById.get(panel.dataset.tabId);
    const panelPane = panelTab
      ? panes.find(p=>(p.featTabs || []).includes(panelTab)) : null;
    if(!panelTab || panelPane === pane){
      if(tab.kind === 'local') closePanel(panel);
      else showFeatSettings(pane, tab);
    }
  }
  // Returning to a feature tab refreshes it (dock/net/backup/
  // BuildTest/remote may have changed while another tab showed).
  // TreeSize is excluded: rescanning is explicit there.
  if(hadEl && !tab._suppressSwitchRefresh &&
     ['dock','net','backup','buildtest','ftp','ssh','rclone'].includes(tab.kind))
    refreshFeatView(pane, tab).catch(()=>{});
  tab._suppressSwitchRefresh = false;
  persistSets();
}
function addFeatureTab(paneIdx, kind, cfg){
  const pane = panes[paneIdx];
  if(!pane || !FEAT_KINDS[kind]) return null;
  if(pane.featTabs.length >= 12){ toast('탭은 창마다 최대 12개까지 열 수 있어요'); return null; }
  const tab = featNewTab(kind, pane, cfg);
  pane.featTabs.push(tab);
  setActive(paneIdx);
  switchFeatTab(pane, pane.featTabs.length-1);
  if(kind !== 'local') showFeatSettings(pane, tab);
  persistSets();
  return tab;
}
function closeFeatTab(pane, i){
  const tab = pane.featTabs[i];
  if(!tab || pane.featTabs.length <= 1) return;
  tab._featGen = (tab._featGen || 0) + 1; // cancel in-flight renders
  if(tab._r25ro){ try{ tab._r25ro.disconnect(); }catch(e){} tab._r25ro = null; }
  if(tab._tsJobId) invoke('size_job_cancel', {jobId:tab._tsJobId}).catch(()=>{});
  if(typeof bmEditing !== 'undefined' && bmEditing && bmEditing.tab === tab)
    bmEditing = null;
  if(tab._el) tab._el.remove();
  featTabById.delete(tab.id);
  pane.featTabs.splice(i, 1);
  if(i < pane.featActive) pane.featActive--;
  if(pane.featActive >= pane.featTabs.length)
    pane.featActive = pane.featTabs.length-1;
  // switchFeatTab updates/closes the settings panel if it showed
  // the closed tab, and refreshes the tab that becomes active.
  switchFeatTab(pane, pane.featActive);
  persistSets();
}

/* ---------- feature view inside the pane (display only) ---------- */
function featViewShell(pane, tab, headExtra){
  const m = FEAT_KINDS[tab.kind];
  tab._el.innerHTML = `
    <div class="feat-head">
      <b>${m.icon} ${m.label}</b>
      <span class="feat-path hint"></span>
      <span class="spacer"></span>
      ${headExtra || ''}
      <button class="feat-refresh" title="새로고침">⟳</button>
      <button class="feat-gear" title="설정 (오른쪽 설정 패널)">⚙</button>
    </div>
    <div class="feat-status hint">오른쪽 ⚙ 설정에서 연결 정보를 넣으세요. 파일은 다른 창으로 드래그해 복사(Shift=이동)할 수 있어요.</div>
    <div class="feat-body"></div>`;
  tab._el.querySelector('.feat-gear').onclick=()=>showFeatSettings(pane, tab);
  tab._el.querySelector('.feat-refresh').onclick=()=>refreshFeatView(pane, tab).catch(()=>{});
}
function featSetPath(tab, text){
  const el = tab._el && tab._el.querySelector('.feat-path');
  if(el) el.textContent = text || '';
}
function renderFeatView(pane, tab){
  featViewShell(pane, tab);
  const body = tab._el.querySelector('.feat-body');
  if(tab.kind === 'dock' || tab.kind === 'net' ||
     tab.kind === 'backup' || tab.kind === 'treesize' || tab.kind === 'buildtest'){
    refreshFeatView(pane, tab).catch(()=>{});
  }else{
    body.innerHTML = `<p class="hint">아직 목록이 없어요. 오른쪽 설정 패널에서
      ${tab.kind==='rclone'?'원격을 고르고 “원격 폴더 보기”':'접속 정보를 넣고 “원격 목록”'}을 누르면
      이 창 안에 목록이 나옵니다.</p>`;
  }
}
async function refreshFeatView(pane, tab){
  if(!tab || !tab._el) return;
  const gen = (tab._featGen = (tab._featGen || 0) + 1);
  try{
    if(tab.kind === 'dock') await dockViewRender(pane, tab, gen);
    else if(tab.kind === 'net') await netViewRender(pane, tab, gen);
    else if(tab.kind === 'backup') await backupViewRender(pane, tab, gen);
    else if(tab.kind === 'treesize') await treesizeViewRender(pane, tab, gen);
    else if(tab.kind === 'ftp' || tab.kind === 'ssh') await remoteViewRender(pane, tab, gen);
    else if(tab.kind === 'rclone') await rcloneViewRender(pane, tab, gen);
    else if(tab.kind === 'buildtest' && window.buildtestViewRender) await buildtestViewRender(pane, tab, gen);
  }catch(e){ if(gen === tab._featGen) featStatus(pane, tab, String(e)); }
}

/* Drag source helper: rows in feature panes drag between panes.
   Payload carries no password; the source tab is looked up by id. */
function featDragStart(ev, pane, tab, info){
  dragInfo = Object.assign({set:pane.idx, tabId:tab.id}, info);
  try{
    ev.dataTransfer.setData('text/bufflo-feat', JSON.stringify(
      {kind:info.kind, set:pane.idx, tabId:tab.id,
       paths:info.paths || [], remotePaths:info.remotePaths || [],
       names:info.names || []}));
    ev.dataTransfer.effectAllowed = 'copyMove';
  }catch(e){}
}
function featRowDrag(el, pane, tab, makeInfo){
  el.draggable = true;
  el.addEventListener('dragstart', (ev)=>{
    const info = makeInfo();
    if(!info){ ev.preventDefault(); return; }
    featDragStart(ev, pane, tab, info);
    el.classList.add('dragging');
  });
  el.addEventListener('dragend', ()=>el.classList.remove('dragging'));
}

/* ----- Dock view (icons in pane; settings on the right) ----- */
async function dockViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  const view = await invoke('dock_get_view');
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._dockView = view;
  // Backend config is the truth for cell size / name visibility.
  tab.cfg.cell = featClampInt(view.cell, 40, 160, 72);
  tab.cfg.showNames = !!view.show_names;
  syncSettingsInputs(pane, tab);
  featSetPath(tab, `${view.items.length}개 · ${view.cols}×${view.rows} · ~/.config/cdock/config.json`);
  const q = (tab.cfg.search || '').trim().toLowerCase();
  const bySlot = new Map(view.items.map(i=>[i.slot, i]));
  const cell = Math.max(44, Math.min(view.cell || 72, 96));
  let html = `<div class="dock-grid" style="grid-template-columns:repeat(${view.cols},${cell}px)">`;
  for(let slot=0; slot<view.cols*view.rows; slot++){
    const it = bySlot.get(slot);
    if(!it){
      html += `<div class="dock-cell empty" data-slot="${slot}"
        style="width:${cell}px;height:${cell}px" title="빈 칸: 파일을 놓으면 등록"></div>`;
      continue;
    }
    const match = !q || it.name.toLowerCase().includes(q) ||
      it.target.toLowerCase().includes(q);
    html += `<div class="dock-cell filled" data-slot="${slot}"
      style="width:${cell}px;height:${cell}px${match?'':';opacity:.25'}"
      title="${esc(it.name+'\n'+it.target+'\n클릭: 실행 · 다른 창으로 드래그: 복사')}">
      ${dockIconHTML(it)}${view.show_names?`<div class="dock-name">${esc(it.name)}</div>`:''}</div>`;
  }
  html += `</div><div class="feat-dock-apps"></div>`;
  body.innerHTML = html;
  body.querySelectorAll('.dock-cell').forEach(el=>{
    const slot = +el.dataset.slot, it = bySlot.get(slot);
    el.onclick = async ()=>{ if(!it) return;
      try{ await invoke('dock_launch',{slot}); }
      catch(e){ featStatus(pane, tab, '실행 실패: '+e); } };
    el.oncontextmenu = (e)=>{ e.preventDefault(); e.stopPropagation();
      const items = [];
      if(it){
        items.push(['▶ 실행', async ()=>{ try{ await invoke('dock_launch',{slot}); }
          catch(err){ featStatus(pane, tab, '실행 실패: '+err); } }]);
        items.push(['독에서 제거', async ()=>{
          try{ await invoke('dock_remove',{slot}); refreshFeatView(pane, tab).catch(()=>{}); }
          catch(err){ featStatus(pane, tab, '제거 실패: '+err); } }]);
      }
      if(items.length) showMenu(e.clientX, e.clientY, items);
    };
    if(it) featRowDrag(el, pane, tab, ()=>
      it.target && it.target.startsWith('/')
        ? {kind:'local', paths:[it.target]} : null);
    el.addEventListener('dragover', (e)=>{
      if(dragInfo && dragInfo.kind === 'local'){ e.preventDefault();
        e.dataTransfer.dropEffect = 'copy'; el.classList.add('drop-target'); }
    });
    el.addEventListener('dragleave', ()=>el.classList.remove('drop-target'));
    el.addEventListener('drop', async (e)=>{
      el.classList.remove('drop-target');
      if(dragInfo && dragInfo.kind === 'local' && dragInfo.paths.length){
        e.preventDefault(); e.stopPropagation();
        const slotEl = e.target.closest && e.target.closest('[data-slot]');
        const dropSlot = slotEl ? +slotEl.dataset.slot : slot;
        const paths = dragInfo.paths; dragInfo = null;
        try{ await invoke('dock_add_paths',{paths, slot:dropSlot});
          featStatus(pane, tab, '독에 등록했어요: '+paths.length+'개');
          refreshFeatView(pane, tab).catch(()=>{});
        }catch(err){ featStatus(pane, tab, '독 추가 실패: '+err); }
      }
    });
  });
  featStatus(pane, tab, '클릭하면 실행, 파일·폴더를 여기로 놓으면 등록, 아이콘은 다른 창으로 드래그해 복사할 수 있어요.');
}

/* ----- Network view (mounts in pane) ----- */
async function netViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  const items = await invoke('net_mounts');
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, '연결된 네트워크 드라이브 '+items.length+'개');
  body.innerHTML = items.map((m,i)=>`
    <div class="panel-row feat-row" data-mount="${esc(m.mountpoint)}" data-i="${i}">
      ${panelIconHTML('network','🌐')}
      <span><b>${esc(m.mountpoint)}</b> <small>${esc(m.fstype)} · ${esc(m.source)}</small></span>
      <button data-net-open="${i}">이 창에서 열기</button>
      <button data-net-un="${i}">연결 해제</button>
    </div>`).join('') ||
    '<p class="hint">연결된 네트워크 드라이브가 없어요. 오른쪽 설정에서 주소를 넣고 연결하세요.</p>';
  hydratePanelIcons(body);
  body.querySelectorAll('.feat-row').forEach(el=>{
    const m = items[+el.dataset.i];
    featRowDrag(el, pane, tab, ()=>({kind:'local', paths:[m.mountpoint]}));
  });
  body.querySelectorAll('[data-net-open]').forEach(b=>b.onclick=()=>{
    const m = items[+b.dataset.netOpen];
    if(!addFeatureTab(pane.idx, 'local')) return; // tab limit
    pane.navigate({kind:'dir', path:m.mountpoint});
  });
  body.querySelectorAll('[data-net-un]').forEach(b=>b.onclick=async ()=>{
    const m = items[+b.dataset.netUn];
    try{ featLog(pane, tab, await invoke('net_disconnect',{mountpoint:m.mountpoint}));
      refreshFeatView(pane, tab).catch(()=>{});
    }catch(e){ featStatus(pane, tab, String(e)); }
  });
  featStatus(pane, tab, '마운트 행에 로컬 파일을 놓으면 그 드라이브로 복사(Shift=이동)돼요.');
}

/* ----- Backup view (backup list in pane) ----- */
async function backupViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  if(!tab.cfg.dest){
    body.innerHTML = '<p class="hint">오른쪽 설정에서 백업 저장 폴더를 넣고 “백업 목록”을 누르세요.</p>';
    return;
  }
  const items = await invoke('backup_list',{destDir:tab.cfg.dest});
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, tab.cfg.dest+' · 백업 '+items.length+'개');
  body.innerHTML = items.map((b,i)=>`
    <div class="panel-row feat-row" data-i="${i}">
      ${panelIconHTML('folder','💾')}
      <span><b>${esc(b.name)}</b> <small>${esc(b.path)}</small></span>
      <button data-restore="${i}">복원</button>
    </div>`).join('') || '<p class="hint">백업이 없어요.</p>';
  hydratePanelIcons(body);
  body.querySelectorAll('.feat-row').forEach(el=>{
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, ()=>({kind:'local', paths:[b.path]}));
  });
  body.querySelectorAll('[data-restore]').forEach(btn=>btn.onclick=async ()=>{
    const b = items[+btn.dataset.restore];
    const ok = await confirmModal('복원',
      [b.name+' 을(를) 원래 위치로 복원할까요?',
       '복원 전 현재 상태는 안전백업됩니다.'], '복원');
    if(!ok) return;
    featStatus(pane, tab, '복원 중…');
    try{ featLog(pane, tab, await invoke('backup_restore',
      {backupPath:b.path, targetDir:''}));
    }catch(e){ featStatus(pane, tab, String(e)); }
  });
  featStatus(pane, tab, '로컬 폴더를 여기로 놓으면 백업해요. 백업 행은 다른 창으로 드래그해 복사할 수 있어요.');
}

/* ----- TreeSize view (size tree in pane) ----- */
function featTsNode(n, total, depth, pane, tab){
  const pct = total ? Math.max(0.5, n.size/total*100) : 0;
  const kids = (n.children || []).slice(0, 60);
  const indent = Math.min(depth, 8)*14;
  return `<div class="ts-node" style="margin-left:${indent}px">
    <div class="ts-row feat-row" draggable="true" data-ts-path="${esc(n.path||'')}" data-ts-dir="${n.is_dir?1:0}">
      ${kids.length?'<button class="ts-toggle" type="button">▾</button>':'<span class="ts-toggle-empty"></span>'}
      <span class="ts-name">${panelIconHTML(n.is_dir?'folder':(n.name.split('.').pop()||'file'), n.is_dir?'📁':'📄')}
      <span>${esc(n.name)}</span></span>
      <b class="ts-size">${fmtSize(n.size)}</b>
    </div>
    <div class="ts-bar"><i style="width:${pct}%"></i></div>
    ${kids.length?`<div class="ts-kids">${kids.map(c=>featTsNode(c, n.size, depth+1, pane, tab)).join('')}</div>`:''}
  </div>`;
}
async function treesizeViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  const path = (tab.cfg.path || '').trim();
  if(!path){ body.innerHTML = '<p class="hint">오른쪽 설정에서 폴더를 넣고 스캔하세요.</p>'; return; }
  body.innerHTML = '<p class="hint">스캔 중…</p>';
  const n = await invoke('treesize_scan',{path});
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  featSetPath(tab, n.path+' — '+fmtSize(n.size));
  body.innerHTML = `<div class="ts-tree feat-ts">` +
    (n.children || []).map(c=>featTsNode(c, n.size, 0, pane, tab)).join('') + `</div>`;
  hydratePanelIcons(body);
  body.querySelectorAll('.ts-row[data-ts-path]').forEach(el=>{
    featRowDrag(el, pane, tab, ()=>({kind:'local', paths:[el.dataset.tsPath]}));
    el.addEventListener('click', (e)=>{
      if(e.target.closest('.ts-toggle')){
        const kids = el.closest('.ts-node').querySelector(':scope > .ts-kids');
        if(kids){ kids.classList.toggle('hidden');
          e.target.textContent = kids.classList.contains('hidden') ? '▸' : '▾'; }
        return;
      }
      tab.cfg.path = el.dataset.tsPath;
      featStatus(pane, tab, '선택: '+el.dataset.tsPath+' (설정에서 스캔하면 이 폴더로 들어가요)');
      syncSettingsInputs(pane, tab);
    });
  });
  featStatus(pane, tab, '행은 다른 창으로 드래그해 복사(Shift=이동)할 수 있어요.');
}

/* ----- FTP / SSH view (remote list in pane) ----- */
function remoteConn(tab){
  return {host:tab.cfg.host,
    port:featClampInt(tab.cfg.port, 1, 65535, tab.kind === 'ftp' ? 21 : 22),
    user:tab.cfg.user, password:tab.cfg.password || ''};
}
function remoteJoin(cur, name){
  cur = String(cur || '').replace(/\/$/, '');
  return (cur === '~' ? '~/' : cur + '/') + name;
}
async function remoteViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const kind = tab.kind;
  const body = tab._el.querySelector('.feat-body');
  if(!tab.cfg.host){
    body.innerHTML = '<p class="hint">오른쪽 설정에서 접속 정보를 넣고 “원격 목록”을 누르세요.</p>';
    return;
  }
  body.innerHTML = '<p class="hint">목록 가져오는 중…</p>';
  const items = await invoke(kind+'_list', Object.assign(remoteConn(tab), {path:tab.cfg.path}));
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, `${tab.cfg.user?tab.cfg.user+'@':''}${tab.cfg.host}:${tab.cfg.port} ${tab.cfg.path} · ${items.length}개`);
  body.innerHTML = items.map((b,i)=>`
    <div class="panel-row feat-row" data-i="${i}">
      ${b.is_dir?'':`<input type="checkbox" data-sel="${i}" title="여러 개 골라 드래그/다운로드">`}
      ${panelIconHTML(b.is_dir?'folder':(b.name.split('.').pop()||'file'), b.is_dir?'📁':'📄')}
      <span><b>${esc(b.name)}</b> <small>${esc(b.size||'')}</small></span>
      ${b.is_dir?`<button data-open="${i}">열기</button>`:`<button data-dl="${i}">다운로드</button>`}
    </div>`).join('') || '<p class="hint">비어 있음</p>';
  hydratePanelIcons(body);
  body.querySelectorAll('.feat-row').forEach(el=>{
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, ()=>{
      const checked = [...body.querySelectorAll('[data-sel]:checked')]
        .map(c=>items[+c.dataset.sel]);
      const sel = (!b.is_dir && checked.length && checked.includes(b))
        ? checked : [b];
      return {kind, remotePaths:sel.map(x=>remoteJoin(tab.cfg.path, x.name)),
        names:sel.map(x=>x.name)};
    });
    el.addEventListener('dblclick', ()=>{
      if(b.is_dir){ tab.cfg.path = remoteJoin(tab.cfg.path, b.name);
        syncSettingsInputs(pane, tab); refreshFeatView(pane, tab).catch(()=>{}); }
    });
  });
  body.querySelectorAll('[data-open]').forEach(btn=>btn.onclick=()=>{
    const b = items[+btn.dataset.open];
    tab.cfg.path = remoteJoin(tab.cfg.path, b.name);
    syncSettingsInputs(pane, tab); refreshFeatView(pane, tab).catch(()=>{});
  });
  body.querySelectorAll('[data-dl]').forEach(btn=>btn.onclick=async ()=>{
    const b = items[+btn.dataset.dl];
    featStatus(pane, tab, '다운로드 중…');
    try{ featLog(pane, tab, await invoke(kind+'_download',
      Object.assign(remoteConn(tab),
        {remotePath:remoteJoin(tab.cfg.path, b.name),
         localDir:featDownloadDir(tab.cfg)})));
    }catch(e){ featStatus(pane, tab, String(e)); }
  });
  featStatus(pane, tab, '행을 로컬 창으로 드래그하면 다운로드, 로컬 파일을 여기로 놓으면 업로드돼요. 동시 접속 '+tab.cfg.conc+'개.');
}

/* ----- rclone view (remote list in pane) ----- */
async function rcloneViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  if(!tab.cfg.remote){
    body.innerHTML = '<p class="hint">오른쪽 설정에서 원격을 고르고 “원격 폴더 보기”를 누르세요.</p>';
    return;
  }
  body.innerHTML = '<p class="hint">원격 목록 가져오는 중…</p>';
  const items = await invoke('rc_ls', {remote:tab.cfg.remote, path:tab.cfg.path || ''});
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, tab.cfg.remote+(tab.cfg.path||'')+' · '+items.length+'개');
  body.innerHTML = items.map((b,i)=>`
    <div class="panel-row feat-row" data-i="${i}">
      ${panelIconHTML(b.is_dir?'folder':(b.name.split('.').pop()||'file'), b.is_dir?'📁':'📄')}
      <span><b>${esc(b.name)}</b> <small>${b.is_dir?'폴더':fmtSize(b.size)}</small></span>
      ${b.is_dir?`<button data-open="${i}">열기</button>`:''}
    </div>`).join('') || '<p class="hint">비어 있음</p>';
  hydratePanelIcons(body);
  body.querySelectorAll('.feat-row').forEach(el=>{
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, ()=>({kind:'rclone', names:[b.name]}));
    el.addEventListener('dblclick', ()=>{
      if(b.is_dir){
        tab.cfg.path = (tab.cfg.path||'').replace(/\/?$/, '/') + b.name;
        syncSettingsInputs(pane, tab); refreshFeatView(pane, tab).catch(()=>{});
      }
    });
  });
  body.querySelectorAll('[data-open]').forEach(btn=>btn.onclick=()=>{
    const b = items[+btn.dataset.open];
    tab.cfg.path = (tab.cfg.path||'').replace(/\/?$/, '/') + b.name;
    syncSettingsInputs(pane, tab); refreshFeatView(pane, tab).catch(()=>{});
  });
  featStatus(pane, tab, '행을 로컬 창으로 드래그하면 다운로드, 로컬 파일을 여기로 놓으면 rclone으로 복사돼요.');
}

/* ---------- drop handling between panes ---------- */
function featDropInfo(ev){
  if(dragInfo) return dragInfo;
  try{
    const raw = ev.dataTransfer.getData('text/bufflo-feat');
    if(raw) return JSON.parse(raw);
  }catch(e){}
  try{
    const raw = ev.dataTransfer.getData('text/bufflo-paths');
    if(raw){ const o = JSON.parse(raw);
      if(o && o.paths) return {kind:'local', set:o.set, paths:o.paths}; }
  }catch(e){}
  const paths = externalPaths(ev.dataTransfer);
  if(paths.length) return {kind:'local', set:-1, paths, external:true};
  return null;
}
async function handleDropOnFeature(pane, tab, ev){
  window.__fileJobXY = {x: ev.clientX, y: ev.clientY, at: Date.now()};
  const info = featDropInfo(ev);
  const mv = !!(ev.shiftKey || ev.ctrlKey);
  dragInfo = null;
  if(!info){ featStatus(pane, tab, '놓을 파일이 없어요.'); return; }
  const srcTab = info.tabId ? featTabById.get(info.tabId) : null;
  const no = (msg)=>featStatus(pane, tab, msg);
  try{
    if(tab.kind === 'ftp' || tab.kind === 'ssh'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('여기로는 로컬 파일만 업로드할 수 있어요. '+
          (info.kind==='ftp'||info.kind==='ssh'
            ? '서버끼리 직접 전송은 안 돼요 — 로컬 창을 거쳐 주세요.'
            : '먼저 로컬 창으로 내려받아 주세요.'));
      if(!tab.cfg.host) return no('설정에서 접속 정보를 먼저 넣으세요.');
      featStatus(pane, tab, `동시 ${tab.cfg.conc}개로 ${info.paths.length}개 업로드 중…`);
      featLog(pane, tab, await invoke(tab.kind+'_upload_many',
        Object.assign(remoteConn(tab),
          {localPaths:info.paths, remoteDir:tab.cfg.path,
           concurrency:featClampInt(tab.cfg.conc,1,16,8)})));
      if(mv){
        const ok = await confirmModal('이동',
          ['업로드한 로컬 파일 '+info.paths.length+'개를 휴지통으로 보낼까요?'], '휴지통으로');
        if(ok){ await invoke('trash',{paths:info.paths});
          panes.forEach(p=>{ if(p.visible) p.load(); }); }
      }
      refreshFeatView(pane, tab).catch(()=>{});
      return;
    }
    if(tab.kind === 'rclone'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('여기로는 로컬 파일만 rclone 복사할 수 있어요. 먼저 로컬 창으로 내려받아 주세요.');
      if(!tab.cfg.remote) return no('설정에서 원격을 먼저 고르세요.');
      featStatus(pane, tab, info.paths.length+'개 rclone '+(mv?'이동':'복사')+' 중…');
      featLog(pane, tab, await invoke('rc_copy_paths',
        {paths:info.paths, remote:tab.cfg.remote, path:tab.cfg.path||'', mv}));
      if(mv) panes.forEach(p=>{ if(p.visible) p.load(); });
      refreshFeatView(pane, tab).catch(()=>{});
      return;
    }
    if(tab.kind === 'net'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('여기로는 로컬 파일만 복사할 수 있어요.');
      const row = ev.target.closest && ev.target.closest('[data-mount]');
      if(!row) return no('복사할 마운트 행 위에 놓아 주세요.');
      await transferPaths(info.paths, row.dataset.mount, mv, pane, !!info.external);
      return;
    }
    if(tab.kind === 'backup'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('여기로는 로컬 폴더만 백업할 수 있어요.');
      if(!tab.cfg.dest) tab.cfg.dest = (homePath || '~') + '/bufflo-backup';
      if(window.backupZipWithPopup){
        window.backupZipWithPopup(ev.clientX, ev.clientY, pane, tab,
          info.paths, info.paths.length===1 ? info.paths[0].replace(/\/$/,'').split('/').pop() : 'backup',
          ()=>refreshFeatView(pane, tab).catch(()=>{}));
      }else{
        for(const p of info.paths){
          featStatus(pane, tab, '백업 중: '+p);
          featLog(pane, tab, await invoke('backup_create',
            {src:p, destDir:tab.cfg.dest}));
        }
      }
      if(mv) featStatus(pane, tab, '백업은 복사만 해요. 원본은 그대로 뒀어요.');
      refreshFeatView(pane, tab).catch(()=>{});
      return;
    }
    if(tab.kind === 'dock'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('Dock에는 로컬 파일·폴더·앱만 등록할 수 있어요.');
      const slotEl = ev.target.closest && ev.target.closest('[data-slot]');
      await invoke('dock_add_paths',
        {paths:info.paths, slot:slotEl ? +slotEl.dataset.slot : null});
      featStatus(pane, tab, '독에 등록했어요: '+info.paths.length+'개');
      refreshFeatView(pane, tab).catch(()=>{});
      return;
    }
    if(tab.kind === 'buildtest'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('BuildTest에는 로컬 zip·tar.gz·deb·AppImage 파일만 놓을 수 있어요.');
      if(window.buildtestDropPaths) await buildtestDropPaths(pane, tab, info.paths);
      return;
    }
    if(tab.kind === 'treesize'){
      if(info.kind !== 'local' || !info.paths || !info.paths.length)
        return no('TreeSize는 로컬 폴더만 스캔할 수 있어요.');
      tab.cfg.path = info.paths[0];
      syncSettingsInputs(pane, tab);
      refreshFeatView(pane, tab).catch(()=>{});
      return;
    }
    no('여기에는 놓을 수 없어요.');
  }catch(e){ featStatus(pane, tab, String(e)); }
}
/* Remote/rclone rows dropped onto a local pane list. */
async function handleDropToLocal(pane, destDir, ev){
  window.__fileJobXY = {x: ev.clientX, y: ev.clientY, at: Date.now()};
  const info = featDropInfo(ev);
  const mv = !!(ev.shiftKey || ev.ctrlKey);
  dragInfo = null;
  if(!info) return false;
  const srcTab = info.tabId ? featTabById.get(info.tabId) : null;
  try{
    if(info.kind === 'ftp' || info.kind === 'ssh'){
      if(!srcTab) { toast('원본 접속 정보를 찾지 못했어요.'); return true; }
      toast(`동시 ${srcTab.cfg.conc}개로 ${info.remotePaths.length}개 다운로드 중… → ${destDir}`);
      const out = await invoke(info.kind+'_download_many',
        Object.assign(remoteConn(srcTab),
          {remotePaths:info.remotePaths, localDir:destDir,
           concurrency:featClampInt(srcTab.cfg.conc,1,16,8)}));
      toast(String(out).split('\n')[0] +
        (mv ? ' (원격 파일 삭제는 안 해서 복사로 받았어요)' : ''));
      pane.load();
      return true;
    }
    if(info.kind === 'rclone'){
      if(!srcTab) { toast('원본 rclone 정보를 찾지 못했어요.'); return true; }
      toast(info.names.length+'개 rclone 다운로드 중… → '+destDir);
      const out = await invoke('rc_download_paths',
        {names:info.names, remote:srcTab.cfg.remote,
         path:srcTab.cfg.path||'', localDir:destDir, mv});
      toast(String(out).split('\n')[0]);
      pane.load();
      return true;
    }
  }catch(e){ toast(String(e)); return true; }
  return false;
}

/* ---------- right settings panel (settings only) ---------- */
function settingsField(label, key, value, type, extra){
  return `<label>${label}<input data-cfg="${key}" type="${type||'text'}"
    value="${esc(value===undefined||value===null?'':value)}" ${extra||''}></label>`;
}
function syncSettingsInputs(pane, tab){
  const el = document.getElementById('settings-panel');
  if(!el || el.dataset.tabId !== tab.id) return;
  el.querySelectorAll('[data-cfg]').forEach(inp=>{
    if(document.activeElement !== inp) inp.value = tab.cfg[inp.dataset.cfg] ?? '';
  });
  el.querySelectorAll('[data-cfg-bool]').forEach(inp=>{
    if(document.activeElement !== inp)
      inp.checked = !!tab.cfg[inp.dataset.cfgBool];
  });
}
function showFeatSettings(pane, tab){
  if(!tab) return;
  if(tab.kind === 'local'){ openSettings(); return; }
  const el = showSidePane('settings-panel', true);
  if(!el) return;
  el.dataset.tabId = tab.id;
  const m = FEAT_KINDS[tab.kind];
  const c = tab.cfg;
  let fields = '', buttons = '', extra = '';
  if(tab.kind === 'rclone'){
    fields =
      settingsField('원본 폴더','src',c.src) +
      settingsField('북마크 이름','bmName',c.bmName) +
      `<label>원격<select data-cfg="remote"><option value="">${esc(c.remote||'원격 불러오는 중…')}</option></select></label>` +
      settingsField('대상 경로','path',c.path) +
      settingsField('마운트 위치','mountpoint',c.mountpoint) +
      settingsField('전송 수','transfers',c.transfers,'number','min="1" max="32"') +
      settingsField('검사 수','checkers',c.checkers,'number','min="1" max="32"') +
      `<div class="sched-box">
        <div class="side-head">⏰ 예약 복사 (앱이 켜져 있을 때만 실행)</div>
        <label class="dock-check"><input data-cfg-bool="schedOn" type="checkbox" ${c.schedOn?'checked':''}> 예약 켜기 (기본 꺼짐 — 켠 경우에만 자동 실행)</label>
        <label>시각<input data-cfg="schedTime" type="time" value="${esc(c.schedTime||'03:00')}"></label>
        <label>반복<select data-cfg="schedRepeat">
          ${[['daily','매일'],['weekday','평일 (월~금)'],['weekend','주말 (토·일)'],['custom','요일 선택']]
            .map(([v,l])=>`<option value="${v}" ${(c.schedRepeat||'daily')===v?'selected':''}>${l}</option>`).join('')}
        </select></label>
        <div class="sched-days">${['일','월','화','수','목','금','토'].map((d,i)=>
          `<label><input type="checkbox" data-sched-day="${i}" ${(c.schedDays||[]).includes(i)?'checked':''}>${d}</label>`).join('')}</div>
        <label>방식<select data-cfg="schedMode">
          <option value="copy" ${(c.schedMode||'copy')==='copy'?'selected':''}>복사 (copy — 원격 파일 안 지움)</option>
          <option value="sync" ${c.schedMode==='sync'?'selected':''}>동기화 (sync — 원격에만 있는 파일 삭제됨)</option>
        </select></label>
        <p class="hint" id="sched-next"></p>
        <p class="hint" id="sched-last">${esc(c.schedLast||'마지막 예약 실행: 없음')}</p>
        <p class="hint">원본 폴더 → 원격/대상 경로로 실행해요. 앱을 끄면 예약은 실행되지 않아요 (시스템 타이머 연동 없음).</p>
        <button data-act="sched-now" type="button">예약 방식으로 지금 한 번 실행</button>
      </div>`;
    buttons = `<button data-act="current">현재 폴더를 원본으로</button>
      <button data-act="list">원격 폴더 보기</button>
      <button data-act="dry">사전 테스트</button><button data-act="copy">실제 복사</button>
      <button data-act="status">진행 확인</button><button data-act="stop">중지</button>
      <button data-act="write">쓰기 권한 확인</button><button data-act="check">검증·복구 비교</button>
      <button data-act="mkdir">원격 폴더 만들기</button>
      <button data-act="mount">마운트</button><button data-act="unmount">마운트 해제</button>
      <button data-act="mounts">마운트 목록</button>
      <button data-act="bm-save">⭐ 북마크 저장</button>
      <button data-act="ver">rclone 버전</button>`;
    extra = '<div class="side-head">⭐ rclone 북마크</div><div id="settings-bookmarks"></div>';
  }else if(tab.kind === 'treesize'){
    fields = settingsField('폴더','path',c.path);
    buttons = `<button data-act="current">현재 폴더</button>
      <button data-act="home">홈</button><button data-act="parent">상위 폴더</button>
      <button data-act="scan">스캔</button><button data-act="scan">다시 스캔</button>`;
  }else if(tab.kind === 'dock'){
    fields =
      settingsField('독 안에서 검색','search',c.search) +
      settingsField('칸 크기(px)','cell',c.cell,'number','min="40" max="160" step="4"') +
      settingsField('격자 (예: 8*6)','grid',c.grid) +
      `<label class="dock-check"><input data-cfg-bool="showNames" type="checkbox" ${c.showNames?'checked':''}> 이름 표시</label>` +
      settingsField('앱 이름·명령어·경로','addInput',c.addInput) +
      settingsField('표시 이름 (선택)','addName',c.addName) +
      settingsField('설치된 앱 검색','appSearch',c.appSearch) +
      `<label>분류<select data-cfg="appGroup"><option value="">전체 분류</option></select></label>`;
    buttons = `<button data-act="refresh">↻ 새로고침</button>
      <button data-act="grid">격자 적용</button>
      <button data-act="add">독에 추가</button>
      <button data-act="apps">설치된 앱 목록</button>
      <button data-act="fav">즐겨찾기 가져오기</button>
      <button data-act="all">설치된 앱 모두 등록</button>
      <button data-act="icons">아이콘 자동 찾기</button>`;
    extra = '<div id="settings-dock-apps"></div>';
  }else if(tab.kind === 'backup'){
    fields =
      settingsField('① 백업할 A 폴더','src',c.src) +
      settingsField('② 저장할 B 폴더','dest',c.dest) +
      settingsField('복원할 폴더 (지정 복원용)','target',c.target);
    buttons = `<button data-act="create">③ 압축해서 백업</button>
      <button data-act="list">백업 목록</button>`;
  }else if(tab.kind === 'net'){
    fields =
      settingsField('북마크 이름','name',c.name) +
      settingsField('주소 (smb:// · nfs:// · sftp:// · ftp://)','url',c.url);
    buttons = `<button data-act="connect">연결</button>
      <button data-act="bm-save">⭐ 북마크 저장</button>
      <button data-act="refresh">연결된 드라이브 새로고침</button>`;
    extra = '<div class="side-head">⭐ 네트워크 북마크</div><div id="settings-bookmarks"></div>';
  }else if(tab.kind === 'buildtest'){
    fields =
      settingsField('감지 폴더 (다운로드 등)','sourceDir',c.sourceDir) +
      settingsField('빌드 폴더 (풀어서 빌드할 곳)','targetDir',c.targetDir) +
      `<label class="dock-check"><input data-cfg-bool="autoWatch" type="checkbox" ${c.autoWatch?'checked':''}> 감지 켜기 (10초마다 새 파일 감지만 — 실행은 파일마다 버튼)</label>` +
      settingsField('자동실행 종류 (기본 비움=전부 감지만. 켤 것만 쉼표로: zip,tarball,deb,appimage)','autoKinds',c.autoKinds) +
      `<label>빌드 자식 메모리 상한<select data-cfg="memLimit">
        ${[0,2048,4096,8192,16384].map(n=>`<option value="${n}" ${+c.memLimit===n?'selected':''}>${n===0?'제한 없음':(n/1024)+'GB'}</option>`).join('')}
      </select></label>
      <p class="hint">자동실행은 기본 전부 꺼짐이에요. 위에 적은 종류만 도착 즉시 실행되고, 나머지는 파일마다 붙은 실행 버튼을 눌러야 해요. 웹서비스(deploy.sh)는 베타부터 배포하고 메인 자동 배포는 없어요.</p>`;
    buttons = `<button data-act="bt-apply">설정 적용·감지 새로고침</button>
      <button data-act="bt-scan">지금 감지</button>
      <button data-act="bt-bm-save">⭐ 북마크 저장</button>`;
    extra = '<div class="side-head">⭐ BuildTest 북마크</div><div id="settings-bookmarks"></div>';
  }else if(tab.kind === 'ftp' || tab.kind === 'ssh'){
    const isFtp = tab.kind === 'ftp';
    fields =
      settingsField('북마크 이름','name',c.name) +
      settingsField('주소','host',c.host) +
      settingsField('포트','port',c.port,'number','min="1" max="65535"') +
      settingsField('계정','user',c.user) +
      settingsField('비밀번호 (북마크에 저장)','password',c.password,'password') +
      settingsField('원격 폴더','path',c.path) +
      settingsField('내 폴더 (다운로드 받을 곳)','local',c.local) +
      `<label>올릴 파일 (여러 개는 한 줄에 하나씩)
        <textarea data-cfg="file" rows="3">${esc(c.file||'')}</textarea></label>` +
      `<label>동시 접속 수 (멀티 커넥션)<select data-cfg="conc">
        ${[1,2,4,8,12,16].map(n=>`<option value="${n}" ${+c.conc===n?'selected':''}>동시 ${n}개</option>`).join('')}
      </select></label>`;
    buttons = `${isFtp?'':'<button data-act="test">접속 테스트</button>'}
      <button data-act="list">원격 목록</button>
      <button data-act="dl-many">선택 다운로드 (병렬)</button>
      <button data-act="up">업로드 (병렬)</button>
      <button data-act="bm-save">⭐ 북마크 저장</button>`;
    extra = `<div class="side-head">⭐ ${isFtp?'FTP':'SSH'} 북마크 (비밀번호 저장됨)</div>
      <div id="settings-bookmarks"></div>`;
  }
  el.innerHTML = `
    <div class="bigpanel">
      <div class="bigpanel-head"><b>${m.icon} ${m.label} 설정 — 창 ${pane.idx+1}</b>
        <button class="bp-close">✕ 닫기</button></div>
      <p class="hint">설정은 이 오른쪽 패널에서만 합니다. 목록·트리는 창 ${pane.idx+1} 탭 안에 나옵니다.</p>
      <div class="bp-grid">${fields}</div>
      <div class="bp-btns">${buttons}</div>
      ${extra}
      <pre id="settings-log" class="bp-log" data-tab-id="${tab.id}"></pre>
    </div>`;
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  el.querySelectorAll('[data-cfg]').forEach(inp=>{
    const apply = (final)=>{
      const key = inp.dataset.cfg;
      const range = featNumRange(tab, key);
      if(range){
        // Round while typing; clamp to the valid range on change.
        tab.cfg[key] = final
          ? featClampInt(inp.value, range[0], range[1], range[2])
          : Math.round(+inp.value || 0);
        if(final) inp.value = tab.cfg[key];
      }else if(inp.type === 'number' || key === 'conc'){
        tab.cfg[key] = Math.round(+inp.value || 0);
      }else tab.cfg[key] = inp.value;
      // Connection identity changed: cached remote tree/selection
      // belong to the old connection and must not be reused.
      if(['host','port','user','password','remote'].includes(key)){
        tab._tree21 = null;
        if(tab._r25){ tab._r25.sel.clear(); tab._r25.anchor = null; }
      }
      persistSets();
    };
    inp.addEventListener('input', ()=>apply(false));
    inp.addEventListener('change', async ()=>{
      apply(true);
      if(tab.kind === 'dock' && inp.dataset.cfg === 'search')
        refreshFeatView(pane, tab).catch(()=>{});
      // dock_set_cell only on this explicit cell change, never as a
      // side effect of other dock actions/refreshes.
      if(tab.kind === 'dock' && inp.dataset.cfg === 'cell'){
        try{
          await invoke('dock_set_cell',
            {px:featClampInt(tab.cfg.cell, 40, 160, 72)});
          refreshFeatView(pane, tab).catch(()=>{});
        }catch(e){ featLog(pane, tab, e); }
      }
    });
  });
  el.querySelectorAll('[data-cfg-bool]').forEach(inp=>{
    inp.addEventListener('change', async ()=>{
      tab.cfg[inp.dataset.cfgBool] = inp.checked;
      persistSets();
      if(tab.kind === 'dock'){
        try{ await invoke('dock_set_show_names',{on:inp.checked});
          refreshFeatView(pane, tab).catch(()=>{}); }catch(e){ featLog(pane, tab, e); }
      }
    });
  });
  el.querySelectorAll('[data-act]').forEach(btn=>{
    btn.onclick=()=>featSettingsAction(pane, tab, btn.dataset.act);
  });
  if(tab.kind === 'rclone') loadRcloneSettings(pane, tab, el).catch(()=>{});
  if(tab.kind === 'buildtest' && window.buildtestSettingsLoad)
    buildtestSettingsLoad(pane, tab, el).catch(()=>{});
  if(tab.kind === 'net') loadConnBookmarks(pane, tab, el, 'net').catch(()=>{});
  if(tab.kind === 'ftp' || tab.kind === 'ssh')
    loadConnBookmarks(pane, tab, el, tab.kind).catch(()=>{});
}

async function loadRcloneSettings(pane, tab, el){
  const stillCurrent = ()=>el.isConnected && el.dataset.tabId === tab.id;
  if(window.renderUnifiedBookmarks){
    const box0 = el.querySelector('#settings-bookmarks');
    if(box0) renderUnifiedBookmarks(box0, 'rclone').catch(()=>{});
  }
  const sel = el.querySelector('[data-cfg="remote"]');
  try{
    const remotes = await invoke('rc_remotes');
    if(!stillCurrent() || !sel) return;
    sel.innerHTML = remotes.map(r=>
      `<option value="${esc(r)}" ${r===tab.cfg.remote?'selected':''}>${esc(r)}</option>`).join('')
      || '<option value="">원격 없음 — rclone config 필요</option>';
    if(!tab.cfg.remote && remotes.length) tab.cfg.remote = remotes[0];
  }catch(e){ featLog(pane, tab, e); }
  const box = el.querySelector('#settings-bookmarks');
  if(window.renderUnifiedBookmarks){ /* unified list already rendered */ }
  else try{
    const items = await invoke('rc_bookmarks_load');
    if(!stillCurrent() || !box) return;
    box.innerHTML = (items||[]).map((b,i)=>
      `<button data-bm="${i}">⭐ ${esc(b.name||((b.remote||'')+(b.path||'')))}</button>`).join(' ')
      || '<span class="hint">저장된 북마크 없음</span>';
    box.querySelectorAll('[data-bm]').forEach(btn=>btn.onclick=()=>{
      const b = items[+btn.dataset.bm];
      tab.cfg.src = b.src||''; tab.cfg.path = b.path||'';
      tab.cfg.remote = b.remote||tab.cfg.remote;
      syncSettingsInputs(pane, tab);
      if(sel) sel.value = tab.cfg.remote;
      persistSets();
    });
  }catch(e){}
}
async function loadConnBookmarks(pane, tab, el, kind){
  const box = el.querySelector('#settings-bookmarks');
  if(!box) return;
  if(window.renderUnifiedBookmarks){ renderUnifiedBookmarks(box, kind).catch(()=>{}); return; }
  let items = [];
  try{ items = await invoke('conn_bookmarks_load',{kind}) || []; }
  catch(e){ featLog(pane, tab, e); return; }
  if(!el.isConnected || el.dataset.tabId !== tab.id || !box.isConnected) return;
  tab._bmEdit = -1;
  const label = (b)=> kind === 'net'
    ? `<b>${esc(b.name||b.url)}</b> <small>${esc(b.url||'')}</small>`
    : `<b>${esc(b.name||b.host)}</b> <small>${esc(b.user?b.user+'@':'')}${esc(b.host||'')}:${esc(b.port||'')} ${esc(b.path||'')}</small>`;
  box.innerHTML = items.map((b,i)=>`
    <div class="panel-row">${panelIconHTML('network','🌐')}
      <span>${label(b)}</span>
      <button data-bmgo="${i}">접속</button>
      <button data-bmedit="${i}">수정</button>
      <button data-bmdel="${i}">삭제</button>
    </div>`).join('') || '<span class="hint">저장된 북마크 없음</span>';
  hydratePanelIcons(box);
  const fill = (b)=>{
    if(kind === 'net'){ tab.cfg.name = b.name||''; tab.cfg.url = b.url||''; }
    else{
      tab.cfg.name = b.name||''; tab.cfg.host = b.host||'';
      tab.cfg.port = b.port||(kind==='ftp'?21:22);
      tab.cfg.user = b.user||'';
      tab.cfg.path = b.path||(kind==='ftp'?'/':'~');
      tab.cfg.password = b.password||'';
    }
    syncSettingsInputs(pane, tab); persistSets();
  };
  box.querySelectorAll('[data-bmgo]').forEach(btn=>btn.onclick=()=>{
    fill(items[+btn.dataset.bmgo]);
    featSettingsAction(pane, tab, kind === 'net' ? 'connect' : 'list');
  });
  box.querySelectorAll('[data-bmedit]').forEach(btn=>btn.onclick=()=>{
    tab._bmEdit = +btn.dataset.bmedit;
    fill(items[tab._bmEdit]);
    featLog(pane, tab, '북마크 수정 중: 고치고 ⭐ 북마크 저장을 누르세요');
  });
  box.querySelectorAll('[data-bmdel]').forEach(btn=>btn.onclick=async ()=>{
    const b = items[+btn.dataset.bmdel];
    const ok = await confirmModal('북마크 삭제',
      [(b.name||b.host||b.url||'')+' 북마크를 지울까요?'], '삭제');
    if(!ok) return;
    items.splice(+btn.dataset.bmdel, 1);
    try{ await invoke('conn_bookmarks_save',{kind, items});
      featLog(pane, tab, '북마크 삭제했어요');
      showFeatSettings(pane, tab);
    }catch(e){ featLog(pane, tab, e); }
  });
}

async function featSettingsAction(pane, tab, act){
  const c = tab.cfg;
  const log = (m)=>featLog(pane, tab, m);
  try{
    if(tab.kind === 'rclone'){
      const args = {src:c.src, remote:c.remote, path:c.path||'',
        transfers:featClampInt(c.transfers,1,32,2),
        checkers:featClampInt(c.checkers,1,32,4)};
      if(act==='current'){ c.src = pane.curDir(); syncSettingsInputs(pane, tab); persistSets(); }
      else if(act==='list') await refreshFeatView(pane, tab).catch(()=>{});
      else if(act==='dry') log(await invoke('rc_upload', Object.assign({dryRun:true, mode:'copy'}, args)));
      else if(act==='sched-now' && window.runRcloneSchedule) log(await runRcloneSchedule(pane, tab, true));
      else if(act==='copy') log(await invoke('rc_upload', Object.assign({dryRun:false, mode:'copy'}, args)));
      else if(act==='status') log(await invoke('rc_upload_status'));
      else if(act==='stop') log(await invoke('rc_upload_stop'));
      else if(act==='write') log(await invoke('rc_test_write',{remote:c.remote, path:c.path||''}));
      else if(act==='check') log(await invoke('rc_check',{src:c.src, remote:c.remote, path:c.path||''}));
      else if(act==='mkdir'){ log(await invoke('rc_mkdir',{remote:c.remote, path:c.path||''}));
        refreshFeatView(pane, tab).catch(()=>{}); }
      else if(act==='mount') log(await invoke('rc_mount',
        {remote:c.remote, path:c.path||'', mountpoint:c.mountpoint}));
      else if(act==='unmount') log(await invoke('rc_unmount',{mountpoint:c.mountpoint}));
      else if(act==='mounts') log(await invoke('rc_mounts') || '마운트 없음');
      else if(act==='ver') log(await invoke('rc_version'));
      else if(act==='bm-save' && window.saveFeatBookmarkFromTab){
        log(await saveFeatBookmarkFromTab(pane, tab));
      }
      else if(act==='bm-save'){
        const items = await invoke('rc_bookmarks_load');
        items.push({name:c.bmName||(c.remote+(c.path||'')), src:c.src,
          remote:c.remote, path:c.path||''});
        await invoke('rc_bookmarks_save',{items});
        log('북마크 저장했어요');
        showFeatSettings(pane, tab);
      }
    }else if(tab.kind === 'treesize'){
      if(act==='scan') tab._tsForce = true;
      if(act==='current') c.path = pane.curDir();
      else if(act==='home') c.path = await invoke('home');
      else if(act==='parent' && c.path && c.path !== '/') c.path = parentOf(c.path);
      syncSettingsInputs(pane, tab); persistSets();
      await refreshFeatView(pane, tab).catch(()=>{});
    }else if(tab.kind === 'dock'){
      if(act==='refresh') await refreshFeatView(pane, tab).catch(()=>{});
      else if(act==='grid'){
        await invoke('dock_set_grid',{size:String(c.grid||'').trim()});
        await refreshFeatView(pane, tab).catch(()=>{});
      }else if(act==='add'){
        if(!String(c.addInput||'').trim()){ log('앱 이름, 명령어, 또는 경로를 입력하세요.'); return; }
        await invoke('dock_add_input',
          {input:String(c.addInput).trim(), name:c.addName||'', slot:null});
        c.addInput=''; c.addName=''; syncSettingsInputs(pane, tab);
        await refreshFeatView(pane, tab).catch(()=>{});
      }else if(act==='apps') await dockAppsSettings(pane, tab);
      else if(act==='fav' || act==='all' || act==='icons'){
        if(act==='all'){
          const ok = await confirmModal('설치된 앱 모두 등록',
            ['칸이 모자라면 격자가 커지고, 직전 설정은 config.json.bak로 백업돼요.'], '등록');
          if(!ok) return;
        }
        const cmd = {fav:'dock_import_favorites', all:'dock_import_all_apps',
          icons:'dock_auto_icons'}[act];
        log(await invoke(cmd));
        await refreshFeatView(pane, tab).catch(()=>{});
      }
    }else if(tab.kind === 'backup'){
      if(act==='create'){
        if(!c.dest) c.dest = (homePath || '~') + '/bufflo-backup';
        if(window.backupZipWithPopup){
          window.backupZipWithPopup(innerWidth-380, 120, pane, tab,
            [c.src], '', ()=>refreshFeatView(pane, tab).catch(()=>{}));
          log('창 안 백업 화면 ①②③ 순서로도 할 수 있어요. 진행 팝업에서 확인하세요.');
        }else{
          log('백업 중…');
          log(await invoke('backup_create',{src:c.src, destDir:c.dest}));
          refreshFeatView(pane, tab).catch(()=>{});
        }
      }else if(act==='list') await refreshFeatView(pane, tab).catch(()=>{});
    }else if(tab.kind === 'net'){
      if(act==='connect'){
        log('연결 중…');
        log(await invoke('net_connect',{url:c.url}));
        refreshFeatView(pane, tab).catch(()=>{});
      }else if(act==='refresh') await refreshFeatView(pane, tab).catch(()=>{});
      else if(act==='bm-save' && window.saveFeatBookmarkFromTab){
        if(!String(c.url||'').trim()){ log('주소를 입력하세요'); return; }
        log(await saveFeatBookmarkFromTab(pane, tab));
      }
      else if(act==='bm-save'){
        if(!String(c.url||'').trim()){ log('주소를 입력하세요'); return; }
        const items = await invoke('conn_bookmarks_load',{kind:'net'}) || [];
        const cleanUrl = featStripUrlCreds(c.url);
        const bm = {name:c.name||cleanUrl, url:cleanUrl};
        if(tab._bmEdit>=0 && tab._bmEdit<items.length){ items[tab._bmEdit]=bm; tab._bmEdit=-1; }
        else items.push(bm);
        await invoke('conn_bookmarks_save',{kind:'net', items});
        log('북마크 저장했어요: '+bm.name);
        showFeatSettings(pane, tab);
      }
    }else if(tab.kind === 'buildtest'){
      if(window.buildtestSettingsAction) await buildtestSettingsAction(pane, tab, act);
    }else if(tab.kind === 'ftp' || tab.kind === 'ssh'){
      const kind = tab.kind;
      if(act==='test'){ log('접속 중…'); log(await invoke('ssh_test', remoteConn(tab))); }
      else if(act==='list') await refreshFeatView(pane, tab).catch(()=>{});
      else if(act==='dl-many'){
        const items = tab._items || [];
        const known = new Set(items.map(x=>x.name));
        let names = [];
        if(tab._r25 && tab._r25.sel){
          // Live r25 view: selection state, not DOM checkboxes.
          names = [...tab._r25.sel].filter(n=>known.has(n));
        }else if(tab._el){
          names = [...tab._el.querySelectorAll('[data-sel]:checked')]
            .map(ch=>items[+ch.dataset.sel])
            .filter(Boolean).map(x=>x.name);
        }
        const remotePaths = names.map(n=>remoteJoin(c.path, n));
        if(!remotePaths.length){ log('창 목록에서 다운로드할 파일을 체크하세요'); return; }
        log(`동시 ${c.conc}개로 ${remotePaths.length}개 다운로드 중…`);
        log(await invoke(kind+'_download_many',
          Object.assign(remoteConn(tab),
            {remotePaths, localDir:featDownloadDir(c), concurrency:featClampInt(c.conc,1,16,8)})));
        panes.forEach(p=>{ if(p.visible) p.load(); });
      }else if(act==='up'){
        const localPaths = String(c.file||'').split(/\r?\n/)
          .map(x=>x.trim()).filter(Boolean);
        if(!localPaths.length){ log('올릴 파일 경로를 입력하세요'); return; }
        log(`동시 ${c.conc}개로 ${localPaths.length}개 업로드 중…`);
        log(await invoke(kind+'_upload_many',
          Object.assign(remoteConn(tab),
            {localPaths, remoteDir:c.path, concurrency:featClampInt(c.conc,1,16,8)})));
        refreshFeatView(pane, tab).catch(()=>{});
      }else if(act==='bm-save' && window.saveFeatBookmarkFromTab){
        if(!String(c.host||'').trim()){ log('주소를 입력하세요'); return; }
        log(await saveFeatBookmarkFromTab(pane, tab));
      }else if(act==='bm-save'){
        if(!String(c.host||'').trim()){ log('주소를 입력하세요'); return; }
        const items = await invoke('conn_bookmarks_load',{kind}) || [];
        const bm = {name:c.name||c.host, host:c.host,
          port:+c.port||(kind==='ftp'?21:22), user:c.user, path:c.path,
          password:c.password||''};
        if(tab._bmEdit>=0 && tab._bmEdit<items.length){ items[tab._bmEdit]=bm; tab._bmEdit=-1; }
        else items.push(bm);
        await invoke('conn_bookmarks_save',{kind, items});
        log('북마크 저장했어요: '+bm.name+' (비밀번호도 저장했어요)');
        showFeatSettings(pane, tab);
      }
    }
  }catch(e){ log(e); }
}
async function dockAppsSettings(pane, tab){
  const el = document.getElementById('settings-panel');
  const box = el && el.querySelector('#settings-dock-apps');
  if(!box || el.dataset.tabId !== tab.id) return;
  box.innerHTML = '<p class="hint">설치된 앱을 불러오는 중…</p>';
  const apps = await invoke('dock_list_apps');
  if(!el.isConnected || el.dataset.tabId !== tab.id || !box.isConnected) return;
  const groups = [...new Set(apps.map(a=>a.group))];
  const sel = el.querySelector('[data-cfg="appGroup"]');
  if(sel) sel.innerHTML = '<option value="">전체 분류</option>' +
    groups.map(g=>`<option value="${esc(g)}" ${g===tab.cfg.appGroup?'selected':''}>${esc(g)}</option>`).join('');
  const render = ()=>{
    const q = String(tab.cfg.appSearch||'').trim().toLowerCase();
    const rows = apps.filter(a=>(!tab.cfg.appGroup||a.group===tab.cfg.appGroup) &&
      (!q || a.name.toLowerCase().includes(q) || a.path.toLowerCase().includes(q)));
    box.innerHTML = `<p class="hint">${rows.length}개 / 전체 ${apps.length}개 — 행 클릭: 실행, ＋: 독에 등록</p>` +
      `<div class="dock-app-list">` + rows.slice(0, 200).map(a=>`
        <div class="dock-app-row" data-app="${esc(a.path)}" title="${esc(a.path)}">
          ${dockLetter(a.name)}
          <span class="grow"><b>${esc(a.name)}</b>
          <span class="hint">${esc(a.group)}${a.favorite?' · 즐겨찾기':''}${a.added?' · 등록됨':''}</span></span>
          <button class="small" data-app-add="${esc(a.path)}">＋ 독에 추가</button>
        </div>`).join('') + `</div>`;
    box.querySelectorAll('[data-app]').forEach(row=>{
      row.onclick = async ()=>{
        try{ await invoke('dock_launch_app',{path:row.dataset.app}); }
        catch(e){ featLog(pane, tab, '실행 실패: '+e); }
      };
      // v28: cache icons by path; re-render/search must not refetch 200.
      const iconCache = window._dockIconCache || (window._dockIconCache = new Map());
      const applyIcon = (src)=>{
        if(!src || !row.isConnected) return;
        const letter = row.querySelector('.dock-letter');
        if(letter) letter.outerHTML = `<img src="${src}" alt="">`;
      };
      if(iconCache.has(row.dataset.app)) applyIcon(iconCache.get(row.dataset.app));
      else invoke('dock_app_icon',{path:row.dataset.app}).then(src=>{
        if(iconCache.size > 500) iconCache.delete(iconCache.keys().next().value);
        iconCache.set(row.dataset.app, src || '');
        applyIcon(src);
      }).catch(()=>{});
    });
    box.querySelectorAll('[data-app-add]').forEach(b=>b.onclick=async (e)=>{
      e.stopPropagation();
      try{ await invoke('dock_add_paths',{paths:[b.dataset.appAdd], slot:null});
        refreshFeatView(pane, tab).catch(()=>{});
      }catch(err){ featLog(pane, tab, '독 추가 실패: '+err); }
    });
  };
  render();
  // v28: assignment, not addEventListener — reopening this settings
  // list must not stack another render per keystroke.
  const search = el.querySelector('[data-cfg="appSearch"]');
  if(search) search.oninput = render;
  if(sel) sel.onchange = render;
}

/* ---------- pane wiring: tab bar + drop targets ---------- */
function wireFeatPane(pane){
  // Wrap the existing local explorer in .local-view and put the feature
  // tab bar + feature view in the same pane (no new outer section).
  const localView = document.createElement('div');
  localView.className = 'local-view';
  while(pane.root.firstChild) localView.appendChild(pane.root.firstChild);
  const bar = document.createElement('div');
  bar.className = 'feat-tabbar';
  const featView = document.createElement('div');
  featView.className = 'feat-view hidden';
  pane.root.appendChild(bar);
  pane.root.appendChild(localView);
  pane.root.appendChild(featView);
  featRestoreTabs(pane);
  renderFeatTabs(pane);
  switchFeatTab(pane, pane.featActive);

  // Drop onto the feature view of this pane.
  featView.addEventListener('dragover', (ev)=>{
    if(!dragInfo && !ev.dataTransfer.types.includes('Files')) return;
    ev.preventDefault(); ev.stopPropagation();
    ev.dataTransfer.dropEffect = (ev.shiftKey || ev.ctrlKey) ? 'move' : 'copy';
    featView.classList.add('drop');
    const tab = featActiveTab(pane);
    featStatus(pane, tab,
      ((ev.shiftKey||ev.ctrlKey)?'이동':'복사')+' → '+FEAT_KINDS[tab.kind].label+
      ' (창 '+(pane.idx+1)+')');
  }, true);
  featView.addEventListener('dragleave', ()=>featView.classList.remove('drop'));
  featView.addEventListener('drop', (ev)=>{
    ev.preventDefault(); ev.stopPropagation();
    featView.classList.remove('drop');
    handleDropOnFeature(pane, featActiveTab(pane), ev);
  }, true);

  // Remote/rclone rows dropped onto this pane while its local tab shows:
  // intercept before the local list handlers (they only know local paths).
  pane.root.addEventListener('dragover', (ev)=>{
    if(!dragInfo || dragInfo.kind === 'local' || !dragInfo.kind) return;
    if(featActiveTab(pane).kind !== 'local') return;
    ev.preventDefault(); ev.stopPropagation();
    ev.dataTransfer.dropEffect = 'copy';
    pane.root.classList.add('drop-pane');
    pane.q('.status-left').textContent =
      '다운로드 → '+pane.curDir()+' (창 '+(pane.idx+1)+')';
  }, true);
  pane.root.addEventListener('dragleave', (ev)=>{
    if(!pane.root.contains(ev.relatedTarget))
      pane.root.classList.remove('drop-pane');
  }, true);
  pane.root.addEventListener('drop', (ev)=>{
    if(!dragInfo || dragInfo.kind === 'local' || !dragInfo.kind) return;
    if(featActiveTab(pane).kind !== 'local') return;
    ev.preventDefault(); ev.stopPropagation();
    pane.root.classList.remove('drop-pane');
    if(pane.loc().kind !== 'dir'){ toast(t('zipNoTransfer')); dragInfo=null; return; }
    // Drop on a folder row/sidebar folder downloads into that folder.
    let destDir = pane.loc().path;
    const sideEl = ev.target.closest && ev.target.closest('[data-side]');
    const rowEl = ev.target.closest && ev.target.closest('[data-path]');
    if(sideEl) destDir = sideEl.dataset.side;
    else if(rowEl){
      const entry = pane.entryByPath(rowEl.dataset.path);
      if(entry && entry.is_dir) destDir = entry.path;
    }
    handleDropToLocal(pane, destDir, ev);
  }, true);
  document.addEventListener('dragend', ()=>{
    pane.root.classList.remove('drop-pane');
    featView.classList.remove('drop');
  });
}

let featInited = false;
function initFeat(){
  if(featInited) return;
  if(!Array.isArray(panes) || panes.length !== 4 || !panes[0].root) return;
  featInited = true;
  // Serialize layout state (pane tab composition) with the settings.
  const origSerialize = Pane.prototype.serialize;
  Pane.prototype.serialize = function(){
    const base = origSerialize.call(this);
    if(this.featTabs){
      base.featTabs = this.featTabs.map(featSerializeTab);
      base.featActive = this.featActive;
    }
    return base;
  };
  panes.forEach(wireFeatPane);
  // Top feature buttons now add a tab in the active pane.
  const topMap = {'rc-btn':'rclone','dock-btn':'dock','bk-btn':'backup',
    'ftp-btn':'ftp','ssh-btn':'ssh','net-btn':'net','ts-btn':'treesize'};
  Object.keys(topMap).forEach(id=>{
    const btn = document.getElementById(id);
    if(btn){
      btn.title = FEAT_KINDS[topMap[id]].label+' 탭을 활성 창에 추가';
      btn.onclick = ()=>addFeatureTab(activeSet, topMap[id]);
    }
  });
  persistSets();
}
// Boot in app.js is async; wait until the 4 panes exist.
(function waitFeat(){
  if(Array.isArray(panes) && panes.length === 4 && panes[0].root &&
     panes[0].root.querySelector('.tabbar')) initFeat();
  else setTimeout(waitFeat, 50);
})();
