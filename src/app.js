'use strict';
/* DESIGN (Bufflo, 2026-12-22 14:33 KST, v19) — do not break:
   1. Main screen is 2x2 = 4 panes. Each pane has a tab bar; features
      (local/rclone/TreeSize/Dock/backup/network/FTP/SSH) run as tabs
      INSIDE the pane they were assigned to (see feat19.js).
   2. Settings (connection info, bookmarks, passwords, folders) live
      ONLY in the right settings panel. Display lives in pane tabs.
   3. No separate section beside/below, no bottom bar, no screen-
      covering popup. Dialogs/viewer share the right settings panel.
   4. Drag between panes: copy by default, Shift+drop = move. */
const APP_VERSION = '0.31.0';
window.APP_VERSION = APP_VERSION;
const rawInvoke = window.__TAURI__.core.invoke;
// v27: no silent file operations. feat21.js installs fileJobInvoke,
// which wraps copy/move/delete/upload/download/extract/backup/etc in
// a progress/status/completion popup. Everything else passes through.
const invoke = (cmd, args) =>
  (window.fileJobInvoke && !window.__fileJobSuppress)
    ? window.fileJobInvoke(cmd, args || {}, rawInvoke)
    : rawInvoke(cmd, args);
const listen = window.__TAURI__.event.listen;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
// v10 memory limits: render big folders in chunks, cap retained state.
const LIST_CHUNK = 250, HISTORY_MAX = 50, TABS_MAX = 20, TREE_CHILDREN_MAX = 40;
const LOG_MAX_CHARS = 30000;
function capLogText(m){ const s=String(m); return s.length>LOG_MAX_CHARS ? '…(앞부분 생략)\n'+s.slice(-LOG_MAX_CHARS) : s; }
// Pending confirm/prompt resolver: replacing or closing the dialog
// pane must settle it (false) instead of leaving the caller hanging.
let _dialogResolve = null;
function settleDialog(v){
  if(_dialogResolve){ const r = _dialogResolve; _dialogResolve = null; r(v); }
}
function clearViewerState(){
  try{ panes.forEach(p=>{ p.viewer = null; }); }catch(e){}
}
// Feature tabs (feat19.js) run inside the pane; when the active feature
// tab is not the local explorer, app.js must not operate the hidden
// local view (keyboard / mouse-nav / native drop route in feat files).
function featNonLocal(pane){
  try{
    if(!pane || !pane.featTabs || typeof window.featActiveTab !== 'function')
      return false;
    const tab = window.featActiveTab(pane);
    return !!(tab && tab.kind && tab.kind !== 'local');
  }catch(e){ return false; }
}
function closePanel(el){
  if(el.id === 'dialog-panel') settleDialog(false);
  if(el.id === 'viewer-panel') clearViewerState();
  el.classList.add('hidden'); el.innerHTML='';
  if(el.classList.contains('side-pane')){ const sp=document.getElementById('side-panel');
    if(sp) sp.classList.add('hidden');
    document.querySelectorAll('#layoutbar .icon-btn.on').forEach(b=>b.classList.remove('on')); } }
// v11: TreeSize / network drive / SSH / FTP open in a docked side panel
// inside the explorer (not a separate window/modal). One at a time;
// pressing the same top button again, or the panel close button, closes it.
const SIDE_PANES=[['settings-panel',null],['dialog-panel',null],['viewer-panel',null]];
function showSidePane(id, force){
  // Design restriction: only registered panes inside #side-panel may open.
  if(!SIDE_PANES.some(([pid])=>pid===id)) return null;
  const el=document.getElementById(id);
  if(!el || el.parentElement.id!=='side-panel') return null;
  if(!force && !el.classList.contains('hidden') && el.innerHTML){ closePanel(el); return null; }
  // Replacing dialog/viewer content settles/clears the stale owner.
  if(id==='dialog-panel') settleDialog(false);
  if(id==='viewer-panel') clearViewerState();
  for(const [pid,bid] of SIDE_PANES){
    const pane=document.getElementById(pid), btn=document.getElementById(bid);
    if(pid!==id){
      if(pid==='dialog-panel') settleDialog(false);
      if(pid==='viewer-panel') clearViewerState();
      pane.classList.add('hidden'); pane.innerHTML='';
    }
    if(btn) btn.classList.toggle('on', pid===id);
  }
  document.getElementById('side-panel').classList.remove('hidden');
  el.classList.remove('hidden');
  return el;
}

// Design restriction enforcement: strip any separate section / bottom bar /
// screen-covering popup that code tries to add outside #side-panel.
function enforcePanelOnly(){
  const kill=()=>document.querySelectorAll(
    '#modal,#viewer,#dock-bar,.bottom-bar,.separate-section,[data-separate-section]')
    .forEach(el=>el.remove());
  kill();
  new MutationObserver(kill).observe(document.body,{childList:true,subtree:true});
}
document.addEventListener('DOMContentLoaded', enforcePanelOnly);
// Dialogs live in the side panel, never in a screen-covering modal.
function openDialogPane(html){
  const el=showSidePane('dialog-panel', true); if(!el) return null;
  el.innerHTML=html; return el;
}
function closeDialogPane(){ const el=document.getElementById('dialog-panel');
  if(el) closePanel(el); }

const I18N = {
  en: {settings:'Settings',preview:'Preview',terminal:'Terminal',termsync:'Follow folder',deep:'Deep',
    pinned:'Pinned',drives:'Drives',bookmarks:'Bookmarks',network:'Network',tags:'Tags',trash:'Recycle Bin',
    new:'New',newFolder:'New folder',newFile:'New file',cut:'Cut',copy:'Copy',paste:'Paste',rename:'Rename',
    del:'Delete',extract:'Extract',compress:'Compress',open:'Open',copyPath:'Copy path',addBookmark:'Add bookmark',
    name:'Name',tag:'Tag',modified:'Date modified',size:'Size',items:'items',selected:'selected',
    search:'Search',hidden:'Hidden files',list:'List view',grid:'Grid view',refresh:'Refresh',
    notRepo:'Not a git repository',init:'git init',clone:'Clone…',stage:'Stage',unstage:'Unstage',
    commit:'Commit',commitMsg:'Commit message',pull:'Pull',push:'Push',fetch:'Fetch',log:'Recent log',
    changes:'Changes',clean:'Working tree clean',kind:'Kind',path:'Path',folder:'Folder',file:'File',
    zipFolder:'ZIP archive (opens as folder)',image:'Image',extractHere:'Extract here',
    extractAll:'Extract all',openTerminalHere:'Terminal here',theme:'Theme',language:'Language',
    cancel:'Cancel',ok:'OK',close:'Close',cloneUrl:'Repository URL',cloneInto:'Clone into current folder',
    extractTo:'Extract to folder',noPreview:'No preview',empty:'Empty folder',ahead:'ahead',behind:'behind',
    syncNote:'When on, changing folder types cd in the terminal.',termHeight:'Terminal height',
    layout:'Layout',layout11:'1×1 one pane',layout12:'1×2 side by side',layout21:'2×1 stacked',layout22:'2×2 four panes',destSet:'F5/F6 →',
    set:'Set',activeSet:'Active set (click to activate, Tab to switch)',
    copyToOther:'Copy to destination set',moveToOther:'Move to destination set',move:'Move',
    overwrite:'Will overwrite',sameFolder:'Already in that folder',
    needDual:'Switch to 1×2, 2×1 or 2×2 first',zipNoTransfer:'Cannot copy/move into or out of a zip folder. Extract first.',
    noSelection:'Nothing selected',ctrlToggle:'Ctrl toggles copy/move',switchSet:'switch set',
    zipContents:'ZIP contents',extractSelected:'Extract selected',zipEmpty:'Empty zip',
    zipTruncated:'Showing first {n} of {total} entries',extractDest:'Extracts to',
    play:'Play',pause:'Pause',stop:'Stop',playing:'Playing',paused:'Paused',finished:'Finished',
    audioTest:'MP3 test play (one track)',audioInZip:'Extract this mp3 first to play it',
    zipInZip:'Double-click to browse this zip',dropToTerminal:'Drop: insert path into terminal',
    expand:'Expand subfolders',collapse:'Collapse',loading:'Loading…',noSub:'No subfolders',
    treeMore:'…more folders not shown',dropCopyHere:'Drop to copy here',rubberHint:'Drag empty space to select',
    resizeSidebar:'Drag to resize sidebar · double-click to reset',resizePreview:'Drag to resize preview · double-click to reset'},
  ko: {settings:'설정',preview:'미리보기',terminal:'터미널',termsync:'폴더 따라가기',deep:'하위까지',
    pinned:'고정',drives:'드라이브',bookmarks:'북마크',network:'네트워크',tags:'태그',trash:'휴지통',
    new:'새로 만들기',newFolder:'새 폴더',newFile:'새 파일',cut:'잘라내기',copy:'복사',paste:'붙여넣기',rename:'이름변경',
    del:'삭제',extract:'풀기',compress:'압축',open:'열기',copyPath:'경로 복사',addBookmark:'북마크 추가',
    name:'이름',tag:'태그',modified:'수정한 날짜',size:'크기',items:'개 항목',selected:'선택됨',
    search:'검색',hidden:'숨김파일',list:'목록 보기',grid:'그리드 보기',refresh:'새로고침',
    notRepo:'git 저장소가 아닙니다',init:'git init',clone:'복제(Clone)…',stage:'Stage',unstage:'Unstage',
    commit:'커밋',commitMsg:'커밋 메시지',pull:'Pull',push:'Push',fetch:'Fetch',log:'최근 기록',
    changes:'변경 파일',clean:'변경 없음',kind:'종류',path:'경로',folder:'폴더',file:'파일',
    zipFolder:'ZIP 압축 (폴더처럼 열림)',image:'이미지',extractHere:'여기에 풀기',
    extractAll:'전부 풀기',openTerminalHere:'여기서 터미널',theme:'테마',language:'언어',
    cancel:'취소',ok:'확인',close:'닫기',cloneUrl:'저장소 주소',cloneInto:'현재 폴더에 복제',
    extractTo:'풀 폴더',noPreview:'미리보기 없음',empty:'빈 폴더',ahead:'앞섬',behind:'뒤처짐',
    syncNote:'켜면 폴더를 옮길 때 터미널에 cd를 입력합니다.',termHeight:'터미널 높이',
    layout:'배치',layout11:'1×1 한 창',layout12:'1×2 좌우',layout21:'2×1 위아래',layout22:'2×2 네 창',destSet:'F5/F6 목적지',
    set:'창',activeSet:'활성 창 (클릭해서 활성화, Tab 전환)',
    copyToOther:'목적지 창으로 복사',moveToOther:'목적지 창으로 이동',move:'이동',
    overwrite:'덮어씀',sameFolder:'이미 그 폴더에 있습니다',
    needDual:'먼저 1×2, 2×1, 2×2 배치로 바꾸세요',zipNoTransfer:'zip 폴더 안팎으로는 복사/이동할 수 없습니다. 먼저 풀어 주세요.',
    noSelection:'선택한 항목이 없습니다',ctrlToggle:'Ctrl로 복사/이동 전환',switchSet:'창 전환',
    zipContents:'ZIP 내부 목록',extractSelected:'선택 항목 풀기',zipEmpty:'빈 zip입니다',
    zipTruncated:'전체 {total}개 중 처음 {n}개만 표시',extractDest:'풀 위치',
    play:'재생',pause:'일시정지',stop:'정지',playing:'재생 중',paused:'일시정지됨',finished:'재생 끝',
    audioTest:'MP3 재생 테스트 (한 곡)',audioInZip:'재생하려면 이 mp3를 먼저 풀어 주세요',
    zipInZip:'더블클릭하면 이 zip 안으로 들어갑니다',dropToTerminal:'놓으면 터미널에 경로 입력',
    expand:'하위 폴더 펼치기',collapse:'접기',loading:'불러오는 중…',noSub:'하위 폴더 없음',
    treeMore:'…나머지 폴더는 표시하지 않음',dropCopyHere:'놓으면 여기에 복사',rubberHint:'빈 공간을 드래그하면 선택',
    resizeSidebar:'끌어서 왼쪽 창 크기 조절 · 더블클릭하면 기본 너비',resizePreview:'끌어서 미리보기 크기 조절 · 더블클릭하면 기본 너비'},
};
const THEMES = [['black','Black / 블랙'],['dark-green','Dark Green / 다크그린'],
  ['navy','Navy / 곤색'],['dark-gray','Dark Gray / 다크그레이'],['caramel','Cafe Caramel / 카페 카라멜'],
  ['light-gray','Light Gray / 연한그레이'],['slate','Slate Blue / 슬레이트 블루'],
  ['beige','Beige Pink / 베이지핑크'],['lavender','Lavender / 라벤더'],['clean-white','Clean White / 클린 화이트']];

function normalizePath(p){
  if(typeof p !== 'string') return p;
  if(!p) return p;
  const abs = p.startsWith('/');
  const out = [];
  for(const seg of p.split('/')){
    if(!seg || seg === '.') continue;
    if(seg === '..'){
      if(out.length && out[out.length-1] !== '..') out.pop();
      else if(!abs) out.push('..');
    } else out.push(seg);
  }
  const joined = out.join('/');
  return abs ? '/' + joined : (joined || '.');
}
function normalizeLoc(loc){
  if(!loc || typeof loc !== 'object') return loc;
  if(loc.kind === 'zip'){
    let inner = typeof loc.inner === 'string' ? loc.inner : '';
    inner = inner ? normalizePath('/' + inner.replace(/^\/+/, '')).slice(1) : '';
    if(inner === '.') inner = '';
    return {kind:'zip', zip:normalizePath(String(loc.zip || '')), inner};
  }
  return {kind:'dir', path:normalizePath(String(loc.path || '/'))};
}
function locEqual(a, b){
  if(!a || !b) return false;
  a = normalizeLoc(a); b = normalizeLoc(b);
  return a.kind === b.kind && (a.kind === 'zip'
    ? (a.zip === b.zip && a.inner === b.inner) : a.path === b.path);
}
function parentOf(p){ const i = p.replace(/\/+$/,'').lastIndexOf('/'); return i <= 0 ? '/' : p.slice(0,i); }
function baseOf(p){ return p.replace(/\/+$/,'').split('/').pop() || p; }
function fmtSize(n){ n = Number(n);
  if(!Number.isFinite(n) || n === 0) return '—';
  const u=['B','KiB','MiB','GiB','TiB']; let i=0, v = Math.abs(n);
  while(v>=1024 && i<4){ v/=1024; i++; }
  return (n<0?'-':'') + (i? v.toFixed(1): v) + ' ' + u[i]; }
function fmtDate(sec){ if(!sec) return '—'; const d=new Date(sec*1000);
  return d.toLocaleDateString(S.lang==='ko'?'ko-KR':'en-US',{month:'short',day:'numeric'}) + ' ' +
    d.toLocaleTimeString(S.lang==='ko'?'ko-KR':'en-US',{hour:'2-digit',minute:'2-digit'}); }
function toast(msg, ms=3200){ const el=$('#toast'); if(!el) return;
  el.textContent=msg; el.classList.remove('hidden');
  clearTimeout(toast._h); toast._h=setTimeout(()=>el.classList.add('hidden'), ms); }
window.addEventListener('unhandledrejection', (ev)=>{
  try{ toast(String((ev.reason && ev.reason.message) || ev.reason || 'error')); }
  catch(e){}
});
function iconFor(e){
  if(e.is_dir) return '📁';
  if(e.is_zip) return '🗜️';
  if(e.is_image) return '🖼️';
  const m={mp3:'🎵',wav:'🎵',flac:'🎵',ogg:'🎵',mp4:'🎬',mkv:'🎬',avi:'🎬',webm:'🎬',
    pdf:'📕',txt:'📄',md:'📄',rs:'🦀',js:'📜',ts:'📜',py:'🐍',sh:'⌨️',html:'🌐',css:'🎨',
    json:'🧾',toml:'🧾',AppImage:'📦',appimage:'📦',deb:'📦',iso:'💿',docx:'📘',xlsx:'📗',pptx:'📙'};
  return m[e.ext] || '📄';
}

const PLACE_ICON = {home:'🏠',desktop:'🖥️',downloads:'⬇️',documents:'📄',pictures:'🖼️',
  videos:'🎬',music:'🎵',drive:'💽',bookmark:'🔖',trash:'🗑️',network:'🌐',folder:'📁'};
function showCtxMenuAt(anchor, items){
  const r = anchor.getBoundingClientRect();
  showMenu(r.left, r.bottom + 4, items);
}
function showMenu(x, y, items){
  const ctx = $('#ctx');
  ctx.innerHTML = items.map((it,i)=> it==='-' ? '<hr>' :
    `<button data-mi="${i}">${esc(it[0])}</button>`).join('');
  ctx.classList.remove('hidden');
  ctx.style.left = Math.min(x, innerWidth-230) + 'px';
  ctx.style.top = Math.min(y, innerHeight - items.length*36 - 16) + 'px';
  ctx.querySelectorAll('[data-mi]').forEach(el=>el.onclick=()=>{
    ctx.classList.add('hidden');
    const item = items[+el.dataset.mi];
    if(!item || typeof item[1] !== 'function') return;
    try{
      const r = item[1]();
      if(r && typeof r.catch === 'function') r.catch(err=>toast(String(err)));
    }catch(err){ toast(String(err)); }
  });
}
document.addEventListener('click', (ev)=>{ if(!ev.target.closest('#ctx')) $('#ctx').classList.add('hidden'); });
function promptModal(title, initial, onOk){
  return new Promise((resolve)=>{
    const box = openDialogPane(`<h3>${esc(title)}</h3>
      <input type="text" id="modal-input" value="${esc(initial)}">
      <div class="modal-btns"><button id="modal-cancel">${t('cancel')}</button>
      <button id="modal-ok" class="primary">${t('ok')}</button></div>`);
    if(!box){ resolve(false); return; }
    let settled = false;
    const finish = (v)=>{
      if(settled) return; settled = true;
      if(_dialogResolve === finish) _dialogResolve = null;
      resolve(v);
    };
    _dialogResolve = finish;
    const input = $('#modal-input'); input.focus(); input.select();
    const close = (v=false)=>{ finish(v); closeDialogPane(); };
    $('#modal-cancel').onclick = ()=>close(false);
    const ok = async ()=>{ const v = input.value.trim(); if(!v) return; close(true);
      try{ await onOk(v); }catch(err){ toast(String(err)); } };
    $('#modal-ok').onclick = ok;
    input.onkeydown = (ev)=>{ if(ev.key==='Enter') ok(); if(ev.key==='Escape') close(false); };
    box.onkeydown = (ev)=>{ if(ev.key==='Escape') close(false); };
  });
}

// ---------- preview + image this.viewer ----------
// ---------- global state ----------
let S = {theme:'beige', lang:'en', bookmarks:[], layout:'2x2', v19:false, split:0.5, activeSet:0, sets:null, compressLevel:'fast',
  view:'list', showHidden:false, termSync:true, termOpen:true, termHeight:170, rightOpen:true,
  sortKey:'name', sortAsc:true, hoverInfo:true};
// v3 layout grid. Old saved values are migrated, never discarded:
// single/one -> 1x1, dual-h/side -> 1x2, dual-v/stacked -> 2x1.
const LAYOUTS = {'1x1':1, '1x2':2, '2x1':2, '2x2':4};
function normalizeLayout(v){
  const map = {single:'1x1', one:'1x1', 'dual-h':'1x2', side:'1x2',
               'dual-v':'2x1', stacked:'2x1'};
  if(LAYOUTS[v]) return v;
  return map[v] || '1x1';
}
function visibleCount(){ return LAYOUTS[normalizeLayout(S.layout)] || 1; }
function layoutLabel(v){
  return t({'1x1':'layout11','1x2':'layout12','2x1':'layout21','2x2':'layout22'}[normalizeLayout(v)]);
}
const t = (k) => (I18N[S.lang] && I18N[S.lang][k]) || I18N.en[k] || k;
let clipboard = null, placesCache = [], drivesCache = [], homePath = '/';
// One mp3 test track at a time across all sets (native mpv/ffplay).
let currentAudio = null; // {path, paneIdx, timer}
function shellQuote(p){
  // Single-quote for POSIX shells; quotes and newlines are escaped so the
  // inserted text can never execute by itself (no Enter is ever sent).
  return "'" + String(p).replace(/'/g, "'\\''")
    .replace(/\n/g, () => "'$'\\n''").replace(/\r/g, () => "'$'\\r''") + "'";
}
function parseUriList(text){
  const out = [];
  for(const line of String(text||'').split(/\r?\n/)){
    const v = line.trim();
    if(!v || v.startsWith('#')) continue;
    if(v.startsWith('file://')){
      try{ out.push(decodeURIComponent(new URL(v).pathname)); }catch(e){}
    }
  }
  return out;
}
function externalPaths(dt){
  if(!dt) return [];
  let paths = [];
  try{ paths = parseUriList(dt.getData && dt.getData('text/uri-list')); }catch(e){}
  if(!paths.length && dt.files)
    paths = [...dt.files].map(f=>f.path).filter(x=>typeof x==='string' && x);
  return paths;
}
function rectsIntersect(a, b){
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
}
function fmtTime(sec){
  if(sec === null || sec === undefined || !isFinite(sec)) return '--:--';
  sec = Math.max(0, Math.floor(sec));
  return Math.floor(sec/60) + ':' + String(sec%60).padStart(2,'0');
}
const SIDEBAR_DEFAULT = 176, SIDEBAR_MIN = 56, SIDEBAR_MAX = 420;
const RIGHT_DEFAULT = 264, RIGHT_MIN = 180, RIGHT_MAX = 520;
function savedWidth(v, min, max){
  const n = Number(v);
  return Number.isFinite(n) && n > 0 ? Math.round(Math.min(max, Math.max(min, n))) : null;
}
function clampWidth(v, min, max){ return Math.round(Math.min(max, Math.max(min, v))); }
async function stopAudio(){
  if(currentAudio && currentAudio.timer) clearInterval(currentAudio.timer);
  currentAudio = null;
  try{ await invoke('audio_stop'); }catch(e){}
}
function stopAudioForPane(idx){
  if(currentAudio && currentAudio.paneIdx === idx) stopAudio();
}
let panes = [], activeSet = 0, prevActiveSet = null, dragInfo = null;
let panesTermOff = false;
async function saveSettings(){ try{ await invoke('save_settings',{settings:S}); }catch(e){} }
// v28 stabilization: settings inputs fire persistSets() per keystroke;
// coalesce the IPC + file write into one save 400ms after the last
// change. State itself is updated synchronously, only the write waits.
let _persistTimer = null;
function persistSets(){
  // feat19 restores S.sets[i].featTabs and only later wraps serialize()
  // to include them; until then (incl. boot) merge the saved featTabs/
  // featActive forward so persistSets() never wipes them.
  const prevSets = Array.isArray(S.sets) ? S.sets : [];
  S.sets = panes.map((p,i)=>{
    const ser = p.serialize();
    const prev = prevSets[i];
    if(prev && typeof prev === 'object'){
      if(ser.featTabs === undefined && prev.featTabs !== undefined)
        ser.featTabs = prev.featTabs;
      if(ser.featActive === undefined && prev.featActive !== undefined)
        ser.featActive = prev.featActive;
    }
    return ser;
  });
  S.activeSet = activeSet;
  if(_persistTimer) clearTimeout(_persistTimer);
  _persistTimer = setTimeout(()=>{ _persistTimer = null; saveSettings(); }, 400);
}
function flushPersistSets(){
  if(_persistTimer){ clearTimeout(_persistTimer); _persistTimer = null; saveSettings(); }
}
window.addEventListener('beforeunload', flushPersistSets);
function renderAllSidebars(){ panes.forEach(p=>{ if(p.visible) p.renderSidebar(); }); }
function setActive(i){
  i = Math.max(0, Math.min(visibleCount()-1, i|0));
  if(i === activeSet){
    panes.forEach((p,j)=>p.root.classList.toggle('active', j===i));
    return;
  }
  prevActiveSet = activeSet;
  activeSet = i;
  panes.forEach((p,j)=>p.root.classList.toggle('active', j===i));
  panes.forEach(p=>{ if(p.visible) p.renderStatus(p._shown.length); });
  persistSets();
}
// F5/F6 destination: the set that was active just before this one;
// if there is none (or it is hidden now), the next visible set.
function destIndex(fromIdx){
  const n = visibleCount();
  if(n < 2) return null;
  if(prevActiveSet !== null && prevActiveSet !== fromIdx && prevActiveSet < n)
    return prevActiveSet;
  return (fromIdx + 1) % n;
}
function confirmModal(title, lines, okLabel){
  return new Promise((resolve)=>{
    const box = openDialogPane(`<h3>${esc(title)}</h3>` +
      lines.map(l=>`<p style="margin:4px 0;word-break:break-all">${esc(l)}</p>`).join('') +
      `<div class="modal-btns"><button id="cf-cancel">${t('cancel')}</button>
       <button id="cf-ok" class="primary">${esc(okLabel || t('ok'))}</button></div>`);
    if(!box){ resolve(false); return; }
    let settled = false;
    const finish = (v)=>{
      if(settled) return; settled = true;
      if(_dialogResolve === finish) _dialogResolve = null;
      resolve(v);
    };
    _dialogResolve = finish;
    const done = (v)=>{ finish(v); closeDialogPane(); };
    $('#cf-cancel').onclick = ()=>done(false);
    $('#cf-ok').onclick = ()=>done(true);
    box.onkeydown = (ev)=>{ if(ev.key === 'Escape') done(false); };
    const okBtn = $('#cf-ok'); if(okBtn) okBtn.focus();
  });
}
// Copy/move between sets (or within): overwrite only after confirm.
async function transferPaths(paths, destDir, mv, destPane, allowSame=false){
  const restoreStatus = ()=>{
    if(destPane && destPane.visible) destPane.renderStatus(destPane._shown.length);
  };
  destDir = normalizePath(String(destDir || ''));
  paths = (paths || []).map(p=>normalizePath(String(p)));
  // Never copy/move a folder into itself or its own descendant.
  const invalid = paths.filter(p=>
    destDir === p || destDir.startsWith(p.replace(/\/+$/,'') + '/'));
  if(invalid.length){
    toast(S.lang==='ko'
      ? '폴더를 자기 자신이나 하위 폴더로 복사/이동할 수 없습니다: ' + invalid.join(', ')
      : 'Cannot copy/move a folder into itself or a subfolder: ' + invalid.join(', '));
    restoreStatus();
    return false;
  }
  if(mv || !allowSame) paths = paths.filter(p=>parentOf(p)!==destDir);
  if(!paths.length){ toast(t('sameFolder')); restoreStatus(); return false; }
  // Same basename from several source folders would collide in dest.
  const byName = new Map();
  for(const p of paths){
    const n = baseOf(p);
    byName.set(n, (byName.get(n) || 0) + 1);
  }
  const dupNames = [...byName].filter(([,c])=>c > 1).map(([n])=>n);
  let conflicts = [];
  try{
    const destEntries = await invoke('list_dir',{path:destDir, showHidden:true});
    const names = new Set(destEntries.map(e=>e.name));
    conflicts = [...new Set(paths.map(baseOf).filter(n=>names.has(n)))];
  }catch(e){ toast(String(e)); restoreStatus(); return false; }
  const lines = [`${paths.length} ${t('items')} → ${destDir}`];
  if(dupNames.length) lines.push((S.lang==='ko'
    ? '⚠ 같은 이름이 여러 원본에서 옵니다 (서로 덮어쓸 수 있어요): '
    : '⚠ Same name from multiple sources (they may overwrite each other): ')
    + dupNames.join(', '));
  if(conflicts.length) lines.push(t('overwrite') + ': ' + conflicts.join(', '));
  const ok = await confirmModal(mv ? t('moveToOther') : t('copyToOther'), lines,
    mv ? t('move') : t('copy'));
  if(!ok){ restoreStatus(); return false; }
  try{
    await invoke('copy_move_overwrite',{paths, destDir, mv,
      overwrite:conflicts.length>0 || dupNames.length>0});
    panes.forEach(p=>{ if(p.visible) p.load(); });
    toast(`${mv?t('move'):t('copy')}: ${paths.length} → ${destDir}`);
    return true;
  }catch(err){ toast(String(err)); restoreStatus(); return false; }
}

function paneTemplate(idx){
  return `
  <div class="tabbar">
    <div class="tabs"></div>
    <button class="tab-add icon-btn" title="New tab (Ctrl+T)">＋</button>
  </div>
  <div class="navbar">
    <button class="nav-back icon-btn" title="Back">←</button>
    <button class="nav-fwd icon-btn" title="Forward">→</button>
    <button class="nav-up icon-btn" title="Up">↑</button>
    <button class="nav-reload icon-btn" title="Reload">⟳</button>
    <div class="crumbs" title="Path"></div>
    <input class="path-input hidden" spellcheck="false">
    <input class="search" spellcheck="false" placeholder="${t('search')}">
    <label class="search-deep-wrap" title="Search subfolders"><input type="checkbox" class="search-deep"> <span>${t('deep')}</span></label>
    <button class="preview-toggle icon-btn wide" title="미리보기 열기/닫기">👁 미리보기</button>
  </div>
  <div class="main">
    <aside class="sidebar">
      <div class="side-scroll"></div>
      <button class="settings-btn side-item">⚙ <span>${t('settings')}</span></button>
    </aside>
    <div class="pane-resizer sidebar-resizer" role="separator" aria-orientation="vertical" tabindex="0" title="${t('resizeSidebar')}"></div>
    <section class="center">
      <div class="toolbar"></div>
      <div class="list-head"></div>
      <div class="list-wrap"><div class="list"></div></div>
      <div class="statusbar"><span class="status-left"></span><span class="spacer"></span><span class="status-git"></span></div>
    </section>
    <div class="pane-resizer right-resizer" role="separator" aria-orientation="vertical" tabindex="0" title="${t('resizePreview')}"></div>
    <aside class="right">
      <div class="right-tabs">
        <button data-rtab="preview" class="rtab on">${t('preview')}</button>
        <button data-rtab="git" class="rtab">Git</button>
        <span class="spacer"></span>
        <button class="right-close icon-btn" title="Hide panel">›</button>
      </div>
      <div class="preview-pane"></div>
      <div class="git-pane hidden"></div>
    </aside>
    <button class="right-open hidden" title="Show panel">‹</button>
  </div>
  <div class="term-wrap">
    <div class="term-resize"></div>
    <div class="term-bar">
      <span>${t('terminal')}</span>
      <label title="cd when folder changes"><input type="checkbox" class="term-sync"> <span>${t('termsync')}</span></label>
      <span class="spacer"></span>
      <button class="term-restart icon-btn" title="Restart shell">⟳</button>
      <button class="term-toggle icon-btn" title="Hide terminal (Ctrl+\`)">▾</button>
    </div>
    <div class="term"></div>
  </div>`;
}

function termTheme(){
  const cs=getComputedStyle(document.documentElement);
  const v=(n,f)=> (cs.getPropertyValue(n)||'').trim() || f;
  return {background:v('--panel','#fdf8f3'), foreground:v('--text','#4a3830'),
    cursor:v('--accent','#c47b58'), selectionBackground:v('--sel','#f3ddd0')};
}
class Pane {
  constructor(idx, root, saved){
    this.idx = idx; this.root = root; this.visible = idx===0; this.loaded = false;
    this._initialLoad = true; this._ro = null; this._termStarting = false;
    this.entries = []; this.selected = new Set(); this.gitState = null;
    this.term = null; this.termId = null; this.termCwd = null;
    this.thumbObserver = null; this.viewer = null; this._anchor = null;
    this._previewSeq = 0; this._zipPreviewSel = null; this._termPromise = null;
    this._searchSeq = 0; this._gitSeq = 0; this._gitRenderSeq = 0;
    this._gitCommitMsg = null; // {dir, msg} preserved across renderGit
    this._shown = []; this._rendered = 0; this._entryMap = new Map(); this._listObserver = null;
    // Left tree (v5): expanded folders are kept per set and saved;
    // children are lazy-loaded folder-by-folder, never a full scan.
    this.treeExpanded = new Set();
    this.treeChildren = new Map(); // path -> {items:[{name,path}], truncated, error}
    this._treeLoading = new Set();
    this._treeAutoDone = false;
    const sv = (saved && typeof saved==='object') ? saved : {};
    if(Array.isArray(sv.treeExpanded))
      // v28: expanded count must not exceed the children cache, or
      // evicted-but-expanded folders re-queue loads forever.
      this.treeExpanded = new Set(sv.treeExpanded.filter(x=>typeof x==='string' && x.trim()).slice(-TREE_CHILDREN_MAX));
    const d = {view:S.view, showHidden:S.showHidden, sortKey:S.sortKey, sortAsc:S.sortAsc,
      rightOpen:S.rightOpen, termOpen:S.termOpen, termHeight:S.termHeight, termSync:S.termSync};
    this.view = sv.view==='grid' ? 'grid' : 'list';
    this.showHidden = typeof sv.showHidden==='boolean' ? sv.showHidden : !!d.showHidden;
    this.sortKey = ['name','tag','modified','size'].includes(sv.sortKey) ? sv.sortKey : 'name';
    this.sortAsc = typeof sv.sortAsc==='boolean' ? sv.sortAsc : true;
    this.rightOpen = typeof sv.rightOpen==='boolean' ? sv.rightOpen : true;
    this.termOpen = typeof sv.termOpen==='boolean' ? sv.termOpen : !!d.termOpen;
    this.termSync = typeof sv.termSync==='boolean' ? sv.termSync : true;
    const th = Number(sv.termHeight);
    this.termHeight = Number.isFinite(th) ? Math.min(560, Math.max(80, th)) : 170;
    this.termHeightCustom = sv.termHeightCustom === true;
    // v6: preferred panel widths are per set. null means the responsive
    // default for the current set width (so v5 settings keep their old
    // look). A saved width is only clamped for display in a narrow set;
    // the preferred value itself is not overwritten by that clamp.
    this.sidebarWidth = savedWidth(sv.sidebarWidth, SIDEBAR_MIN, SIDEBAR_MAX);
    this.rightWidth = savedWidth(sv.rightWidth, RIGHT_MIN, RIGHT_MAX);
    this._effectiveSidebarWidth = SIDEBAR_DEFAULT;
    this._effectiveRightWidth = RIGHT_DEFAULT;
    // Any empty/broken saved location falls back to the home folder, so a
    // set can never come up blank: sidebar, toolbar, breadcrumb and list
    // always render (the v2 Set 1 blank-screen bug).
    const homeLoc = {kind:'dir', path:homePath || '/'};
    const cleanLoc = (l)=>{
      if(!l || typeof l!=='object') return null;
      if(l.kind==='zip' && typeof l.zip==='string' && l.zip.trim())
        return normalizeLoc({kind:'zip', zip:l.zip,
          inner:typeof l.inner==='string' ? l.inner : ''});
      if(typeof l.path==='string' && l.path.trim())
        return normalizeLoc({kind:'dir', path:l.path});
      return null;
    };
    const rawTabs = Array.isArray(sv.tabs) ? sv.tabs.slice(-TABS_MAX) : [];
    this.tabs = rawTabs.map(tb=>{
      const loc = cleanLoc(tb && tb.loc);
      if(!loc) return null;
      let history = (Array.isArray(tb.history) ? tb.history : []).map(cleanLoc).filter(Boolean).slice(-HISTORY_MAX);
      history = history.filter((h,i)=>i===0 || !locEqual(h, history[i-1]));
      if(!history.length) history = [loc];
      const hi = Math.max(0, Math.min(history.length-1, tb.hi|0));
      return {loc, history, hi};
    }).filter(Boolean);
    if(!this.tabs.length) this.tabs = [{loc:homeLoc, history:[homeLoc], hi:0}];
    this.activeTab = Math.max(0, Math.min(this.tabs.length-1, sv.activeTab|0));
    root.innerHTML = paneTemplate(idx);
    this.wire();
  }
  q(sel){ return this.root.querySelector(sel); }
  tab(){ return this.tabs[this.activeTab]; }
  loc(){ return this.tab().loc; }
  curDir(){ const l=this.loc(); return l.kind==='dir' ? l.path : parentOf(l.zip); }
  serialize(){
    return {tabs:this.tabs, activeTab:this.activeTab, view:this.view, showHidden:this.showHidden,
      sortKey:this.sortKey, sortAsc:this.sortAsc, rightOpen:this.rightOpen,
      termOpen:this.termOpen, termHeight:this.termHeight,
      termHeightCustom:this.termHeightCustom, termSync:this.termSync,
      sidebarWidth:this.sidebarWidth, rightWidth:this.rightWidth,
      treeExpanded:[...this.treeExpanded]};
  }
  destPane(){ const i = destIndex(this.idx); return i===null ? null : panes[i]; }
  async copyMoveToOther(mv){
    if(visibleCount() < 2){ toast(t('needDual')); return; }
    if(this.loc().kind!=='dir'){ toast(t('zipNoTransfer')); return; }
    const other = this.destPane();
    if(!other){ toast(t('needDual')); return; }
    if(other.loc().kind!=='dir'){ toast(t('zipNoTransfer')); return; }
    if(!this.selected.size){ toast(t('noSelection')); return; }
    const ok = await transferPaths([...this.selected], other.loc().path, mv, other);
    if(mv && ok) this.selected.clear();
  }
  wire(){
    const root = this.root;
    if(window.ResizeObserver){
      this._ro = new ResizeObserver(()=>this.applyPaneSize());
      this._ro.observe(root);
    }
    root.addEventListener('mousedown', ()=>setActive(this.idx), true);
    root.addEventListener('focusin', ()=>setActive(this.idx));
    this.q('.tab-add').onclick = ()=>{ setActive(this.idx); this.newTab({kind:'dir', path:this.curDir()}); };
    this.q('.nav-back').onclick = ()=>this.goBack();
    this.q('.nav-fwd').onclick = ()=>this.goForward();
    this.q('.nav-up').onclick = ()=>{
      const l = this.loc();
      if(l.kind==='zip'){
        if(l.inner) this.navigate({kind:'zip', zip:l.zip, inner:parentOf('/'+l.inner).slice(1)});
        else this.navigate({kind:'dir', path:parentOf(l.zip)});
      } else if(l.path !== '/') this.navigate({kind:'dir', path:parentOf(l.path)});
    };
    this.q('.nav-reload').onclick = ()=>this.load();
    this.q('.crumbs').onclick = (ev)=>{
      if(ev.target.closest('.crumb')) return;
      const input = this.q('.path-input'), crumbs = this.q('.crumbs');
      input.value = this.loc().kind==='dir' ? this.loc().path : this.loc().zip;
      crumbs.classList.add('hidden'); input.classList.remove('hidden');
      input.focus(); input.select();
      const done = (go)=>{
        input.classList.add('hidden'); crumbs.classList.remove('hidden');
        if(!go) return;
        const p = input.value.trim().replace(/^~(?=\/|$)/, homePath);
        if(/\.(zip|jar|war)$/i.test(p)) this.navigate({kind:'zip', zip:p, inner:''});
        else if(p) this.navigate({kind:'dir', path:p});
      };
      input.onkeydown = (e)=>{ if(e.key==='Enter') done(true); if(e.key==='Escape') done(false); };
      input.onblur = ()=>done(false);
    };
    let searchTimer = null;
    const runSearch = async ()=>{
      const seq = ++this._searchSeq;
      const q = this.q('.search').value.trim();
      const deep = this.q('.search-deep').checked;
      const loc = this.loc();
      if(q && deep && loc.kind==='dir'){
        try{
          const found = await invoke('search',
            {root:loc.path, query:q, showHidden:this.showHidden});
          // Stale result: query/deep/location moved on while searching.
          if(seq !== this._searchSeq) return;
          if(this.q('.search').value.trim() !== q) return;
          if(!this.q('.search-deep').checked) return;
          if(!locEqual(this.loc(), loc)) return;
          this.entries = found; this._deepResults = true;
          this._entryMap = new Map(this.entries.map(e=>[e.path,e]));
          this.selected.clear(); this._anchor = null;
          this.renderList(); this.renderPreview();
        }catch(err){ if(seq === this._searchSeq) toast(String(err)); }
      } else if(!q) this.load();
      else if(!deep && this._deepResults) this.load(); // restore folder, filter locally
      else this.renderList();
    };
    this.q('.search').oninput = ()=>{
      clearTimeout(searchTimer);
      searchTimer = setTimeout(runSearch, 220);
    };
    this.q('.search-deep').onchange = ()=>{
      clearTimeout(searchTimer);
      this._searchSeq++; // invalidate any in-flight deep search
      runSearch();
    };
    this.q('.settings-btn').onclick = openSettings;
    this.wirePaneResizers();
    root.querySelectorAll('.rtab').forEach(el=>el.onclick=()=>this.switchRTab(el.dataset.rtab));
    this.q('.right-close').onclick = ()=>{ this.rightOpen=false; stopAudioForPane(this.idx); persistSets(); this.applyRight(); };
    this.q('.preview-toggle').onclick = ()=>{ this.rightOpen=!this.rightOpen;
      if(!this.rightOpen) stopAudioForPane(this.idx);
      persistSets(); this.applyRight(); if(this.rightOpen) this.renderPreview(); };
    this.q('.right-open').onclick = ()=>{ this.rightOpen=true; persistSets(); this.applyRight(); this.renderPreview(); };
    this.q('.term-toggle').onclick = ()=>{ this.termOpen=!this.termOpen; persistSets(); this.applyTerm(); };
    this.q('.term-restart').onclick = ()=>this.startTerm(this.curDir());
    this.q('.term-sync').onchange = (e)=>{ this.termSync=e.target.checked; persistSets(); };
    const resize = this.q('.term-resize');
    resize.onmousedown = (ev)=>{
      const startY = ev.clientY, startH = this.termHeight;
      const move = (e)=>{
        const paneH = this.root.clientHeight || 600;
        this.termHeight = Math.min(Math.max(120, paneH*0.45),
          Math.max(80, startH + (startY - e.clientY)));
        this.termHeightCustom = true;
        this.applyTermHeight(); this.fitTerm(); };
      const up = ()=>{ removeEventListener('mousemove', move); removeEventListener('mouseup', up); persistSets(); };
      addEventListener('mousemove', move); addEventListener('mouseup', up);
    };
    const termWrap = this.q('.term-wrap');
    termWrap.ondragover = (ev)=>{
      if(!dragInfo) return;
      ev.preventDefault(); ev.stopPropagation();
      ev.dataTransfer.dropEffect = 'copy';
      termWrap.classList.add('drop');
      this.q('.status-left').textContent = t('dropToTerminal') + ': ' + dragInfo.paths.length + ' ' + t('items');
    };
    termWrap.ondragleave = ()=>{ termWrap.classList.remove('drop'); this.renderStatus(this._shown.length); };
    termWrap.ondrop = (ev)=>{
      ev.preventDefault(); ev.stopPropagation();
      termWrap.classList.remove('drop');
      let info = dragInfo;
      if(!info){
        try{ info = JSON.parse(ev.dataTransfer.getData('text/bufflo-paths') || 'null'); }catch(e){}
      }
      dragInfo = null;
      if(!info || !info.paths || !info.paths.length) return;
      if(info.inZip){ toast(t('zipNoTransfer')); return; }
      this.insertPathsToTerminal(info.paths);
    };
    const wrap = this.q('.list-wrap');
    wrap.ondragover = (ev)=>{
      if(this.loc().kind!=='dir') return;
      this.dragOverDest(ev, this.loc().path, wrap);
    };
    wrap.ondragleave = (ev)=>{
      if(ev.relatedTarget && wrap.contains(ev.relatedTarget)) return;
      wrap.classList.remove('drop'); this.renderStatus(this._shown.length); };
    wrap.ondrop = (ev)=>{ wrap.classList.remove('drop');
      if(this.loc().kind==='dir') this.dropOnto(ev, this.loc().path);
      else toast(t('zipNoTransfer')); };
    this.wireRubberBand(wrap);
    wrap.oncontextmenu = (ev)=>{
      if(ev.target.closest('[data-path]')) return;
      ev.preventDefault();
      const inZip = this.loc().kind==='zip';
      const menuDir = inZip ? null : this.loc().path;
      const items = [];
      if(!inZip){
        items.push([t('newFolder'), ()=>promptModal(t('newFolder'),'New Folder',async(name)=>{
          await invoke('create_folder',{parent:menuDir,name}); this.load(); })]);
        items.push([t('newFile'), ()=>promptModal(t('newFile'),'new.txt',async(name)=>{
          await invoke('create_file',{parent:menuDir,name}); this.load(); })]);
        if(clipboard){ const clip = clipboard;
          items.push([t('paste'), async ()=>{
            try{
              await invoke('copy_move',{paths:clip.paths,destDir:menuDir,mv:clip.mv});
              if(clip.mv && clipboard === clip) clipboard=null;
              this.load();
            }catch(err){ toast(String(err)); }
          }]);
        }
        const dest = this.destPane();
        if(dest && dest.loc().kind==='dir'){
          items.push([`${t('copyToOther')} ${t('set')} ${dest.idx+1} (F5)`, ()=>this.copyMoveToOther(false)]);
          items.push([`${t('moveToOther')} ${t('set')} ${dest.idx+1} (F6)`, ()=>this.copyMoveToOther(true)]);
        }
        items.push([t('addBookmark'), ()=>{
          if(!S.bookmarks.includes(menuDir)){ S.bookmarks.push(menuDir); persistSets(); renderAllSidebars(); } }]);
        items.push([t('openTerminalHere'), ()=>{ this.termOpen=true; this.applyTerm(); this.termCd(menuDir,true); }]);
      } else items.push([t('extractAll'), ()=>this.extractSelected()]);
      items.push([t('refresh'), ()=>this.load()]);
      showMenu(ev.clientX, ev.clientY, items);
    };
  }
  defaultSidebarWidth(paneW){
    if(paneW < 540) return 50;
    if(paneW < 700) return 112;
    if(paneW < 900) return 140;
    return SIDEBAR_DEFAULT;
  }
  defaultRightWidth(paneW){
    if(paneW < 540) return 150;
    if(paneW < 700) return 172;
    if(paneW < 900) return 208;
    return RIGHT_DEFAULT;
  }
  // Resolve preferred widths against this set's actual width. The file
  // list keeps a usable minimum first; only the displayed widths shrink
  // in 1x2/2x2, while the saved preferences survive for a wider layout.
  paneWidths(){
    const paneW = this.root.clientWidth || 1100;
    let sidebar = this.sidebarWidth ?? this.defaultSidebarWidth(paneW);
    let right = this.rightOpen
      ? (this.rightWidth ?? this.defaultRightWidth(paneW)) : 0;
    const handles = this.rightOpen ? 12 : 6;
    const centerMin = paneW < 620 ? 220 : 300;
    const room = Math.max(0, paneW - handles - centerMin);
    if(sidebar + right > room){
      // Shrink preview first, then sidebar, but never below icon width
      // unless the set itself is too small to honour even that.
      let excess = sidebar + right - room;
      const rightFloor = this.rightOpen ? Math.min(132, right) : 0;
      const rightCut = Math.min(excess, Math.max(0, right - rightFloor));
      right -= rightCut; excess -= rightCut;
      const sidebarCut = Math.min(excess, Math.max(0, sidebar - 50));
      sidebar -= sidebarCut; excess -= sidebarCut;
      if(excess > 0 && right > 0){ const cut = Math.min(excess, right); right -= cut; excess -= cut; }
      if(excess > 0) sidebar = Math.max(0, sidebar - excess);
    }
    return {sidebar:Math.round(sidebar), right:Math.round(right), paneW};
  }
  applyPaneWidths(){
    const {sidebar, right} = this.paneWidths();
    this._effectiveSidebarWidth = sidebar;
    this._effectiveRightWidth = right;
    this.root.style.setProperty('--sidebar-width', sidebar + 'px');
    this.root.style.setProperty('--right-width', right + 'px');
    this.root.classList.toggle('sidebar-compact', sidebar < 96);
    const sideHandle = this.q('.sidebar-resizer');
    if(sideHandle){
      sideHandle.title = t('resizeSidebar');
      sideHandle.setAttribute('aria-valuenow', String(sidebar));
    }
    const rightHandle = this.q('.right-resizer');
    if(rightHandle){
      rightHandle.title = t('resizePreview');
      rightHandle.setAttribute('aria-valuenow', String(right));
      rightHandle.classList.toggle('hidden', !this.rightOpen);
    }
  }
  maxSidebarWidth(){
    const paneW = this.root.clientWidth || 1100;
    const right = this.rightOpen ? this._effectiveRightWidth : 0;
    const centerMin = paneW < 620 ? 220 : 300;
    return Math.max(SIDEBAR_MIN,
      Math.min(SIDEBAR_MAX, paneW - right - centerMin - (this.rightOpen ? 12 : 6)));
  }
  maxRightWidth(){
    const paneW = this.root.clientWidth || 1100;
    const centerMin = paneW < 620 ? 220 : 300;
    return Math.max(RIGHT_MIN,
      Math.min(RIGHT_MAX, paneW - this._effectiveSidebarWidth - centerMin - 12));
  }
  wirePaneResizers(){
    const wire = (selector, kind)=>{
      const handle = this.q(selector);
      if(!handle) return;
      handle.addEventListener('pointerdown', (ev)=>{
        if(ev.button !== undefined && ev.button !== 0) return;
        ev.preventDefault(); ev.stopPropagation();
        setActive(this.idx);
        const startX = ev.clientX;
        const startWidth = kind === 'sidebar'
          ? this._effectiveSidebarWidth : this._effectiveRightWidth;
        handle.classList.add('dragging');
        document.body.classList.add('pane-resizing');
        try{ handle.setPointerCapture(ev.pointerId); }catch(e){}
        const move = (e)=>{
          const delta = e.clientX - startX;
          if(kind === 'sidebar')
            this.sidebarWidth = clampWidth(startWidth + delta, SIDEBAR_MIN, this.maxSidebarWidth());
          else
            this.rightWidth = clampWidth(startWidth - delta, RIGHT_MIN, this.maxRightWidth());
          this.applyPaneWidths();
          this.applyPaneSize();
        };
        const up = ()=>{
          handle.removeEventListener('pointermove', move);
          handle.removeEventListener('pointerup', up);
          handle.removeEventListener('pointercancel', up);
          handle.classList.remove('dragging');
          document.body.classList.remove('pane-resizing');
          persistSets();
        };
        handle.addEventListener('pointermove', move);
        handle.addEventListener('pointerup', up);
        handle.addEventListener('pointercancel', up);
      });
      handle.addEventListener('dblclick', (ev)=>{
        ev.preventDefault(); ev.stopPropagation();
        setActive(this.idx);
        if(kind === 'sidebar') this.sidebarWidth = null;
        else this.rightWidth = null;
        this.applyPaneWidths(); this.applyPaneSize(); persistSets();
      });
      handle.addEventListener('keydown', (ev)=>{
        if(ev.key !== 'ArrowLeft' && ev.key !== 'ArrowRight') return;
        ev.preventDefault(); ev.stopPropagation();
        const step = (ev.shiftKey ? 24 : 8) * (ev.key === 'ArrowRight' ? 1 : -1);
        if(kind === 'sidebar')
          this.sidebarWidth = clampWidth(this._effectiveSidebarWidth + step,
            SIDEBAR_MIN, this.maxSidebarWidth());
        else
          this.rightWidth = clampWidth(this._effectiveRightWidth - step,
            RIGHT_MIN, this.maxRightWidth());
        this.applyPaneWidths(); this.applyPaneSize(); persistSets();
      });
    };
    wire('.sidebar-resizer', 'sidebar');
    wire('.right-resizer', 'right');
  }
  goBack(){ const tb=this.tab();
    while(tb.hi>0 && locEqual(tb.history[tb.hi-1], tb.loc)) tb.hi--;
    if(tb.hi>0){ tb.hi--; this.navigate(tb.history[tb.hi], false); } }
  goForward(){ const tb=this.tab();
    while(tb.hi<tb.history.length-1 && locEqual(tb.history[tb.hi+1], tb.loc)) tb.hi++;
    if(tb.hi<tb.history.length-1){ tb.hi++; this.navigate(tb.history[tb.hi], false); } }
  handleKey(ev){
    if(featNonLocal(this)) return;
    if(ev.ctrlKey && ev.key.toLowerCase()==='t'){ ev.preventDefault(); this.newTab({kind:'dir',path:this.curDir()}); }
    else if(ev.key==='F5' && visibleCount()>1){ ev.preventDefault(); this.copyMoveToOther(false); }
    else if(ev.key==='F6' && visibleCount()>1){ ev.preventDefault(); this.copyMoveToOther(true); }
    else if(ev.key==='F5'){ this.load(); }
    else if(ev.ctrlKey && ev.key.toLowerCase()==='c' && this.selected.size && this.loc().kind==='dir'){
      clipboard={paths:[...this.selected],mv:false}; panes.forEach(p=>p.renderToolbar()); }
    else if(ev.ctrlKey && ev.key.toLowerCase()==='x' && this.selected.size && this.loc().kind==='dir'){
      clipboard={paths:[...this.selected],mv:true}; panes.forEach(p=>p.renderToolbar()); }
    else if(ev.ctrlKey && ev.key.toLowerCase()==='v' && clipboard && this.loc().kind==='dir'){
      const clip = clipboard, destDir = this.loc().path;
      invoke('copy_move',{paths:clip.paths,destDir,mv:clip.mv})
        .then(()=>{ if(clip.mv && clipboard === clip) clipboard=null; this.load(); })
        .catch(err=>toast(String(err))); }
    else if(ev.ctrlKey && ev.key.toLowerCase()==='a'){ ev.preventDefault();
      this.selected = new Set(this._shown.map(e=>e.path));
      if(!this._anchor || !this.selected.has(this._anchor))
        this._anchor = this._shown.length ? this._shown[0].path : null;
      this.syncSelectionClasses(); this.renderStatus(this._shown.length);
      this.renderToolbar(); this.renderPreview(); }
    else if(ev.ctrlKey && ev.key.toLowerCase()==='h'){ this.showHidden=!this.showHidden; persistSets(); this.load(); }
    else if(ev.key==='Delete' && this.selected.size && this.loc().kind==='dir'){
      invoke('trash',{paths:[...this.selected]}).then(()=>{ this.selected.clear(); this.load(); })
        .catch(err=>toast(String(err))); }
    else if(ev.key==='F2' && this.selected.size===1 && this.loc().kind==='dir'){
      const p=[...this.selected][0];
      promptModal(t('rename'), baseOf(p), async(name)=>{
        await invoke('rename',{path:p,newName:name}); this.load(); }); }
    else if(ev.altKey && ev.key==='ArrowLeft') this.q('.nav-back').click();
    else if(ev.altKey && ev.key==='ArrowRight') this.q('.nav-fwd').click();
    else if(ev.altKey && ev.key==='ArrowUp') this.q('.nav-up').click();
  }
  navigate(newLoc, push=true){
    newLoc = normalizeLoc(newLoc);
    const tb = this.tab();
    if(locEqual(tb.loc, newLoc)){
      // Already there: no duplicate history, keep selection/search.
      tb.loc = newLoc;
      if(!push) persistSets();
      return;
    }
    if(push){
      tb.history = tb.history.slice(0, tb.hi+1);
      if(!tb.history.length || !locEqual(tb.history[tb.history.length-1], newLoc))
        tb.history.push(newLoc);
      if(tb.history.length>HISTORY_MAX)
        tb.history.splice(0, tb.history.length-HISTORY_MAX);
      tb.hi = tb.history.length-1;
    }
    tb.loc = newLoc;
    this.selected.clear(); this._anchor = null; this._deepResults = false;
    this._searchSeq++;
    stopAudioForPane(this.idx);
    if(this.viewer) this.closeViewer();
    this.q('.search').value='';
    this.renderTabs(); this.load(); persistSets();
    if(this.termSync && newLoc.kind==='dir') this.termCd(newLoc.path);
  }
  newTab(l){
    l = normalizeLoc(l);
    if(this.tabs.length>=TABS_MAX){ toast('탭은 최대 '+TABS_MAX+'개까지 열 수 있어요'); return; }
    this.tabs.push({loc:l, history:[l], hi:0});
    this.activeTab = this.tabs.length-1;
    this.selected.clear(); this._anchor = null; this._deepResults = false;
    this._searchSeq++; stopAudioForPane(this.idx);
    if(this.viewer) this.closeViewer();
    this.renderTabs(); this.load(); persistSets();
  }
  renderTabs(){
    this.q('.tabs').innerHTML = this.tabs.map((tb,i)=>{
      const label = tb.loc.kind==='zip' ? baseOf(tb.loc.zip) : (baseOf(tb.loc.path) || '/');
      return `<div class="tab ${i===this.activeTab?'on':''}" data-tab="${i}" title="${esc(tb.loc.kind==='zip'?tb.loc.zip:tb.loc.path)}">
        <span>${tb.loc.kind==='zip'?'🗜️':'📁'} ${esc(label)}</span>
        ${this.tabs.length>1?`<span class="x" data-close="${i}">✕</span>`:''}</div>`;
    }).join('');
    this.root.querySelectorAll('[data-tab]').forEach(el=>el.onclick=(ev)=>{
      if(ev.target.dataset.close !== undefined) return;
      const i = +el.dataset.tab;
      if(i === this.activeTab) return; // active tab: no reload/clear
      this.activeTab = i;
      this.selected.clear(); this._anchor = null; this._deepResults = false;
      this._searchSeq++; stopAudioForPane(this.idx);
      if(this.viewer) this.closeViewer();
      this.renderTabs(); this.load(); persistSets();
    });
    this.root.querySelectorAll('[data-close]').forEach(el=>el.onclick=(ev)=>{
      ev.stopPropagation();
      const closeIdx = +el.dataset.close;
      if(this.tabs.length <= 1) return;
      const wasActive = closeIdx === this.activeTab;
      this.tabs.splice(closeIdx,1);
      if(closeIdx < this.activeTab) this.activeTab--;
      else if(wasActive)
        this.activeTab = Math.min(this.activeTab, this.tabs.length-1);
      if(wasActive){
        this.selected.clear(); this._anchor = null; this._deepResults = false;
        this._searchSeq++; stopAudioForPane(this.idx);
        if(this.viewer) this.closeViewer();
        this.renderTabs(); this.load();
      } else this.renderTabs();
      persistSets();
    });
  }
  renderCrumbs(){
    const l = this.loc(); let html = '';
    const dirPath = l.kind==='dir' ? l.path : parentOf(l.zip);
    const parts = dirPath.split('/').filter(Boolean);
    html += `<span class="crumb" data-crumb="/">🏠 /</span>`;
    let acc = '';
    for(const part of parts){ acc += '/' + part;
      html += `<span class="crumb-sep">›</span><span class="crumb" data-crumb="${esc(acc)}">${esc(part)}</span>`; }
    if(l.kind==='zip'){
      html += `<span class="crumb-sep">›</span><span class="crumb zip" data-zipcrumb="">🗜️ ${esc(baseOf(l.zip))}</span>`;
      let innerAcc = '';
      for(const part of l.inner.split('/').filter(Boolean)){ innerAcc += (innerAcc?'/':'') + part;
        html += `<span class="crumb-sep">›</span><span class="crumb zip" data-zipcrumb="${esc(innerAcc)}">${esc(part)}</span>`; }
    }
    this.q('.crumbs').innerHTML = html;
    this.root.querySelectorAll('[data-crumb]').forEach(el=>el.onclick=()=>this.navigate({kind:'dir',path:el.dataset.crumb}));
    this.root.querySelectorAll('[data-zipcrumb]').forEach(el=>el.onclick=()=>
      this.navigate({kind:'zip', zip:l.zip, inner:el.dataset.zipcrumb}));
  }

  // ---------- left tree (v5): subfolders open inside the sidebar ----------
  treeRoots(){
    const roots = [];
    const homePlaces = placesCache.filter(x=>x.kind==='home');
    (homePlaces.length ? homePlaces : [{name:'Home', path:homePath || '/'}])
      .forEach(x=>roots.push(x.path));
    placesCache.filter(x=>x.kind!=='home').forEach(x=>roots.push(x.path));
    roots.push(homePath + '/.local/share/Trash/files');
    drivesCache.forEach(x=>roots.push(x.path));
    S.bookmarks.forEach(b=>roots.push(b));
    roots.push('/run/user');
    return roots;
  }
  trimTreeChildren(keep){
    // Evict collapsed folders first; evicting an expanded folder makes
    // the next render queue its load again (v28 cycle fix).
    while(this.treeChildren.size > TREE_CHILDREN_MAX){
      let victim = null;
      for(const k of this.treeChildren.keys()){
        if(k !== keep && !this.treeExpanded.has(k)){ victim = k; break; }
      }
      if(victim === null){
        for(const k of this.treeChildren.keys()){ if(k !== keep){ victim = k; break; } }
      }
      if(victim === null) break;
      this.treeChildren.delete(victim);
    }
  }
  async loadTreeChildren(path){
    if(this._treeLoading.has(path)) return;
    this._treeLoading.add(path);
    try{
      const entries = await invoke('list_dir',{path, showHidden:this.showHidden});
      const dirs = entries.filter(e=>e.is_dir)
        .sort((a,b)=>a.name.localeCompare(b.name, undefined, {numeric:true}));
      this.treeChildren.delete(path);
      this.treeChildren.set(path, {
        items: dirs.slice(0,500).map(e=>({name:e.name, path:e.path})),
        truncated: dirs.length > 500, error:null});
      this.trimTreeChildren(path);
    }catch(err){
      this.treeChildren.delete(path); this.treeChildren.set(path, {items:[], truncated:false, error:String(err)}); this.trimTreeChildren(path);
    }finally{
      this._treeLoading.delete(path);
      if(this.visible) this.renderSidebar();
    }
  }
  trimTreeExpanded(keep){
    // v28: cap expanded folders at the children-cache size; expanding
    // one more collapses the oldest expanded folder instead of
    // letting render/load evict and re-queue each other forever.
    while(this.treeExpanded.size > TREE_CHILDREN_MAX){
      const oldest = this.treeExpanded.values().next().value;
      if(oldest === keep) break;
      this.treeExpanded.delete(oldest);
    }
  }
  toggleTree(path){
    if(this.treeExpanded.has(path)) this.treeExpanded.delete(path);
    else{
      this.treeExpanded.delete(path); this.treeExpanded.add(path);
      this.trimTreeExpanded(path);
      // Re-read on every expand so new/renamed folders show up;
      // the cached children (if any) render immediately meanwhile.
      this.loadTreeChildren(path);
    }
    persistSets();
    this.renderSidebar();
  }
  // First load only: open the tree down to the restored current folder
  // so it is visible. Later manual collapse/expand is never overridden.
  async ensureTreeForCurrent(){
    if(this._treeAutoDone) return;
    this._treeAutoDone = true;
    const l = this.loc();
    if(l.kind!=='dir') return;
    const cur = l.path;
    const root = this.treeRoots()
      .filter(r=>cur===r || cur.startsWith(r.replace(/\/+$/,'') + '/'))
      .sort((a,b)=>b.length-a.length)[0];
    if(!root || root===cur) return;
    const chain = [];
    let acc = root.replace(/\/+$/,'') || '/';
    chain.push(acc);
    for(const part of cur.slice(acc==='/'?1:acc.length+1).split('/').filter(Boolean)){
      acc = (acc==='/'?'':acc) + '/' + part;
      if(acc!==cur) chain.push(acc);
    }
    let changed = false;
    for(const path of chain){
      if(!this.treeExpanded.has(path)){ this.treeExpanded.add(path); this.trimTreeExpanded(path); changed = true; }
      if(!this.treeChildren.has(path)) await this.loadTreeChildren(path);
    }
    if(changed){ persistSets(); this.renderSidebar(); }
  }
  sideNode(item, kind, extra='', depth=0){
    const l = this.loc();
    const cur = l.kind==='dir' ? l.path : null;
    const expanded = this.treeExpanded.has(item.path);
    let html = `<div class="side-node" style="--depth:${depth}">
      <div class="side-row">
        <button class="tree-toggle" data-tree-toggle="${esc(item.path)}"
          title="${expanded?t('collapse'):t('expand')}" aria-expanded="${expanded}">${expanded?'▾':'▸'}</button>
        <button class="side-item ${cur===item.path?'on':''}" data-side="${esc(item.path)}" title="${esc(item.path)}">
          <span class="side-ic">${PLACE_ICON[kind]||'📁'}</span><span class="side-label">${esc(item.name)}</span>${extra}</button>
      </div>`;
    if(expanded){
      const kids = this.treeChildren.get(item.path);
      html += `<div class="side-children">`;
      if(!kids){
        html += `<div class="side-note dim">${t('loading')}</div>`;
        // Restored expanded state: lazy-load once, after this render.
        queueMicrotask(()=>{ if(this.treeExpanded.has(item.path)) this.loadTreeChildren(item.path); });
      } else if(kids.error){
        html += `<div class="side-note err">${esc(kids.error)}</div>`;
      } else if(!kids.items.length){
        html += `<div class="side-note dim">${t('noSub')}</div>`;
      } else {
        html += kids.items.map(k=>depth<12
          ? this.sideNode(k,'folder','',depth+1)
          : `<div class="side-note dim">${t('treeMore')}</div>`).join('');
        if(kids.truncated) html += `<div class="side-note dim">${t('treeMore')}</div>`;
      }
      html += `</div>`;
    }
    return html + `</div>`;
  }
  renderSidebar(){
    let html = '';
    const homePlaces = placesCache.filter(p=>p.kind==='home');
    html += (homePlaces.length ? homePlaces : [{name:'Home', path:homePath || '/'}])
      .map(p=>this.sideNode(p,'home')).join('');
    html += `<div class="side-head">${t('pinned')}</div>`;
    html += placesCache.filter(p=>p.kind!=='home').map(p=>this.sideNode(p,p.kind)).join('');
    html += this.sideNode({name:t('trash'), path:homePath+'/.local/share/Trash/files'},'trash');
    html += `<div class="side-head">${t('drives')}</div>`;
    html += drivesCache.map(p=>this.sideNode(p,'drive')).join('');
    html += `<div class="side-head">${t('bookmarks')}<button class="bm-add" title="${t('addBookmark')}">＋</button></div>`;
    html += S.bookmarks.map((b,i)=>this.sideNode({name:baseOf(b)||b, path:b},'bookmark',
      `<span class="del" data-bmdel="${i}" title="✕">✕</span>`)).join('');
    html += `<div class="side-head">${t('network')}</div>`;
    html += this.sideNode({name:t('network'), path:'/run/user'},'network');
    html += `<div class="side-head">${t('tags')}</div>
      <button class="side-item side-git"><span class="side-ic">🏷️</span><span class="side-label">Git</span></button>`;
    this.q('.side-scroll').innerHTML = html;
    this.root.querySelectorAll('[data-tree-toggle]').forEach(el=>{
      el.onclick=(ev)=>{ ev.stopPropagation(); setActive(this.idx); this.toggleTree(el.dataset.treeToggle); };
    });
    this.root.querySelectorAll('[data-side]').forEach(el=>{
      el.onclick=(ev)=>{ if(ev.target.dataset.bmdel!==undefined) return;
        this.navigate({kind:'dir',path:el.dataset.side}); };
      el.ondragover=(ev)=>this.dragOverDest(ev, el.dataset.side, el.closest('.side-row'));
      el.ondragleave=()=>{ const r=el.closest('.side-row'); if(r) r.classList.remove('drop-target');
        this.renderStatus(this._shown.length); };
      el.ondrop=(ev)=>{ const r=el.closest('.side-row'); if(r) r.classList.remove('drop-target');
        this.dropOnto(ev, el.dataset.side); };
    });
    this.root.querySelectorAll('[data-bmdel]').forEach(el=>el.onclick=(ev)=>{
      ev.stopPropagation(); S.bookmarks.splice(+el.dataset.bmdel,1); persistSets(); renderAllSidebars(); });
    const add = this.q('.bm-add'); if(add) add.onclick=()=>{
      if(this.loc().kind!=='dir') return;
      if(!S.bookmarks.includes(this.loc().path)){ S.bookmarks.push(this.loc().path); persistSets(); renderAllSidebars(); } };
    const sg = this.q('.side-git'); if(sg) sg.onclick=()=>{ this.rightOpen=true; this.applyRight(); this.switchRTab('git'); };
  }

  sortedEntries(){
    const arr = [...this.entries];
    const key = this.sortKey, dir = this.sortAsc ? 1 : -1;
    arr.sort((a,b)=>{
      if(a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
      let r = 0;
      if(key==='name') r = a.name.localeCompare(b.name, undefined, {numeric:true});
      else if(key==='size') r = a.size - b.size;
      else if(key==='modified') r = a.modified - b.modified;
      else if(key==='tag') r = this.gitTag(a).localeCompare(this.gitTag(b));
      return r * dir;
    });
    return arr;
  }
  buildGitTagMap(){
    // v28: path -> tag map once per git_status, instead of a linear
    // find() inside every sort comparison and row render.
    this._gitTags = new Map();
    if(!this.gitState || !this.gitState.is_repo) return;
    for(const f of (this.gitState.files || [])){
      const c = f.index !== ' ' && f.index !== '?' ? f.index : f.worktree;
      const tag = c === '?' ? '?' : c;
      const parts = String(f.path).split('/');
      let acc = '';
      for(const part of parts){
        acc = acc ? acc + '/' + part : part;
        if(!this._gitTags.has(acc)) this._gitTags.set(acc, tag);
      }
    }
  }
  gitTag(e){
    if(!this.gitState || !this.gitState.is_repo || this.loc().kind!=='dir') return '';
    const rel = e.path.startsWith(this.gitState.root + '/') ? e.path.slice(this.gitState.root.length+1) : null;
    if(rel === null) return '';
    return (this._gitTags && this._gitTags.get(rel)) || '';
  }
  tagHtml(e){
    const g = this.gitTag(e);
    if(g) return `<span class="tag ${g==='?'?'Q':g}">${g==='?'?'??':g}</span>`;
    if(e.is_zip) return `<span class="tag">zip</span>`;
    return '';
  }
  rowHtml(e){
    if(this.view==='list') return `
        <div class="row ${this.selected.has(e.path)?'sel':''}" data-path="${esc(e.path)}" draggable="true">
          <input type="checkbox" data-check="${esc(e.path)}" ${this.selected.has(e.path)?'checked':''}>
          <span class="name" title="${esc(e.name)}"><span class="ficon">${iconFor(e)}</span><span class="name-text">${esc(e.name)}</span></span>
          <span class="col-tag">${this.tagHtml(e)}</span>
          <span class="meta col-date">${fmtDate(e.modified)}</span>
          <span class="meta col-size">${e.is_dir?'—':fmtSize(e.size)}</span>
        </div>`;
    return `
        <div class="cell ${this.selected.has(e.path)?'sel':''}" data-path="${esc(e.path)}" draggable="true" title="${esc(e.name)}">
          <div class="thumb" ${e.is_image && this.loc().kind==='dir' ? `data-thumb="${esc(e.path)}"` : ''}>${iconFor(e)}</div>
          <div class="cname">${esc(e.name)}</div>
        </div>`;
  }
  renderList(){
    const q = this.q('.search').value.trim().toLowerCase();
    const deep = this.q('.search-deep').checked;
    let shown = this.sortedEntries();
    if(q && (!deep || this.loc().kind==='zip'))
      shown = shown.filter(e=>e.name.toLowerCase().includes(q));
    this._shown = shown; this._rendered = 0;
    if(this._anchor && !shown.some(e=>e.path===this._anchor)) this._anchor = null;
    const head = this.q('.list-head');
    if(this.view==='list'){
      head.classList.remove('hidden');
      head.innerHTML = `<span></span>` +
        [['name',t('name'),'col-name'],['tag',t('tag'),'col-tag'],
         ['modified',t('modified'),'col-date'],['size',t('size'),'col-size']]
        .map(([k,label,cls])=>`<span class="${cls}" data-sort="${k}">${label}${this.sortKey===k?(this.sortAsc?' ▴':' ▾'):''}</span>`).join('');
      head.querySelectorAll('[data-sort]').forEach(el=>el.onclick=()=>{
        if(this.sortKey===el.dataset.sort) this.sortAsc=!this.sortAsc;
        else { this.sortKey=el.dataset.sort; this.sortAsc=true; }
        persistSets(); this.renderList(); });
    } else head.classList.add('hidden');
    const list = this.q('.list');
    list.className = this.view==='grid' ? 'list grid' : 'list';
    if(this._listObserver){ this._listObserver.disconnect(); this._listObserver=null; }
    if(this.thumbObserver){ this.thumbObserver.disconnect(); this.thumbObserver=null; }
    if(!shown.length){ list.innerHTML = `<div class="dim" style="padding:26px">${t('empty')}</div>`; }
    else {
      list.innerHTML = '';
      this.appendListChunk();
      if(this._rendered < shown.length){
        const more = document.createElement('div');
        more.className = 'list-more dim';
        more.textContent = `${this._rendered} / ${shown.length} — 스크롤하면 더 보여요`;
        list.appendChild(more);
        if(window.IntersectionObserver){
          this._listObserver = new IntersectionObserver((obs)=>{
            if(obs.some(o=>o.isIntersecting)) this.appendListChunk();
          }, {root:this.q('.list-wrap'), rootMargin:'600px'});
          this._listObserver.observe(more);
        } else more.onclick = ()=>this.appendListChunk();
      }
    }
    this.renderStatus(shown.length);
  }
  appendListChunk(){
    const list = this.q('.list');
    const more = list.querySelector('.list-more');
    const next = this._shown.slice(this._rendered, this._rendered + LIST_CHUNK);
    if(!next.length){ if(more) more.remove(); return; }
    const tpl = document.createElement('template');
    tpl.innerHTML = next.map(e=>this.rowHtml(e)).join('');
    const nodes = [...tpl.content.children];
    nodes.forEach(n=> more ? list.insertBefore(n, more) : list.appendChild(n));
    this._rendered += next.length;
    this.bindRows(this._shown, nodes);
    if(this.view==='grid') this.observeThumbs(nodes);
    if(more){
      if(this._rendered >= this._shown.length){
        if(this._listObserver){ this._listObserver.disconnect(); this._listObserver=null; }
        more.remove();
      } else more.textContent = `${this._rendered} / ${this._shown.length} — 스크롤하면 더 보여요`;
    }
  }
  observeThumbs(nodes){
    if(!window.IntersectionObserver) return;
    if(!this.thumbObserver){
      this.thumbObserver = new IntersectionObserver((obs)=>{
        for(const o of obs){ if(!o.isIntersecting) continue;
          const el = o.target; this.thumbObserver.unobserve(el);
          invoke('thumbnail',{path:el.dataset.thumb, size:192})
            .then(url=>{ if(el.isConnected) el.innerHTML = `<img src="${url}" alt="">`; })
            .catch(()=>{});
        }
      }, {root: this.q('.list-wrap'), rootMargin:'300px'});
    }
    (nodes || [this.root]).forEach(n=>n.querySelectorAll('[data-thumb]').forEach(el=>this.thumbObserver.observe(el)));
  }
  renderStatus(shownCount){
    if(shownCount === undefined) shownCount = this._shown.length;
    const selEntries = this.entries.filter(e=>this.selected.has(e.path));
    const selSize = selEntries.reduce((a,e)=>a+(e.is_dir?0:e.size),0);
    const dest = this.destPane();
    this.q('.status-left').textContent =
      `${shownCount} ${t('items')}` +
      (selEntries.length ? ` · ${selEntries.length} ${t('selected')} · ${fmtSize(selSize)}` : '') +
      (dest ? ` · ${t('destSet')} ${t('set')} ${dest.idx+1}` : '');
    this.q('.status-git').textContent = this.gitState && this.gitState.is_repo
      ? `⎇ ${this.gitState.branch || 'HEAD'}${this.gitState.ahead?` ↑${this.gitState.ahead}`:''}${this.gitState.behind?` ↓${this.gitState.behind}`:''}` : '';
  }
  entryByPath(p){ return this._entryMap.get(p); }
  bindRows(shown, nodes){
    (nodes || this.root.querySelectorAll('.list [data-path]')).forEach(el=>{
      const e = this.entryByPath(el.dataset.path); if(!e) return;
      el.onclick = (ev)=>{
        if(ev.target.dataset.check !== undefined) return;
        if(ev.ctrlKey || ev.metaKey){
          this.selected.has(e.path) ? this.selected.delete(e.path) : this.selected.add(e.path);
          this._anchor = e.path;
        } else if(ev.shiftKey && this._anchor){
          const a = shown.findIndex(x=>x.path===this._anchor);
          const b = shown.findIndex(x=>x.path===e.path);
          if(a < 0 || b < 0){ this.selected = new Set([e.path]); this._anchor = e.path; }
          else this.selected = new Set(
            shown.slice(Math.min(a,b), Math.max(a,b)+1).map(x=>x.path));
        } else { this.selected = new Set([e.path]); this._anchor = e.path; }
        // v28: selection only — keep scroll/chunks/thumbnails.
        this.syncSelectionClasses(); this.renderStatus(this._shown.length);
        this.renderToolbar(); this.renderPreview();
      };
      el.ondblclick = ()=>this.openEntry(e);
      el.oncontextmenu = (ev)=>{ ev.preventDefault();
        if(!this.selected.has(e.path)){ this.selected = new Set([e.path]); this._anchor = e.path;
          this.syncSelectionClasses(); this.renderStatus(this._shown.length);
          this.renderToolbar(); this.renderPreview(); }
        this.showCtx(ev.clientX, ev.clientY, e); };
      el.ondragstart = (ev)=>{
        if(!this.selected.has(e.path)){ this.selected = new Set([e.path]); this._anchor = e.path; }
        const inZip = this.loc().kind==='zip';
        dragInfo = {kind:'local', set:this.idx, paths:[...this.selected], inZip};
        ev.dataTransfer.setData('text/bufflo-paths', JSON.stringify(dragInfo));
        if(!inZip) ev.dataTransfer.setData('text/plain', dragInfo.paths.map(shellQuote).join(' ') + ' ');
        setActive(this.idx);
        ev.dataTransfer.effectAllowed = 'copyMove';
      };
      if(e.is_dir && this.loc().kind==='dir'){
        el.ondragover = (ev)=>{ ev.stopPropagation();
          this.dragOverDest(ev, e.path, el); };
        el.ondragleave = ()=>{ el.classList.remove('drop-target');
          this.renderStatus(this._shown.length); };
        el.ondrop = (ev)=>{ ev.stopPropagation(); el.classList.remove('drop-target');
          this.q('.list-wrap').classList.remove('drop');
          this.dropOnto(ev, e.path); };
      }
    });
    (nodes ? nodes.flatMap(n=>[...n.querySelectorAll('[data-check]')]) : this.root.querySelectorAll('[data-check]')).forEach(cb=>cb.onchange=()=>{
      cb.checked ? this.selected.add(cb.dataset.check) : this.selected.delete(cb.dataset.check);
      if(cb.checked) this._anchor = cb.dataset.check;
      this.syncSelectionClasses(); this.renderStatus(this._shown.length);
      this.renderToolbar(); this.renderPreview();
    });
  }
  syncSelectionClasses(){
    this.root.querySelectorAll('.list [data-path]').forEach(el=>
      el.classList.toggle('sel', this.selected.has(el.dataset.path)));
    this.root.querySelectorAll('[data-check]').forEach(cb=>
      cb.checked = this.selected.has(cb.dataset.check));
  }
  // Rubber-band selection (v5): drag on empty list/grid space selects
  // every row/cell the band touches. Dragging a file itself stays
  // drag & drop (rows/cells are draggable, empty space is not).
  // Ctrl (or Shift) adds to the existing selection instead of replacing.
  wireRubberBand(wrap){
    wrap.addEventListener('mousedown', (ev)=>{
      if(ev.button!==0) return;
      if(ev.target.closest('[data-path],input,button,a,select,textarea')) return;
      ev.preventDefault();
      setActive(this.idx);
      const additive = ev.ctrlKey || ev.metaKey || ev.shiftKey;
      const base = additive ? new Set(this.selected) : new Set();
      const startX = ev.clientX, startY = ev.clientY;
      let moved = false;
      const band = document.createElement('div');
      band.className = 'rubber-band hidden';
      wrap.appendChild(band);
      const move = (e)=>{
        if(Math.abs(e.clientX-startX) + Math.abs(e.clientY-startY) < 5 && !moved) return;
        moved = true;
        const wr = wrap.getBoundingClientRect();
        if(e.clientY < wr.top + 24) wrap.scrollTop -= 14;
        else if(e.clientY > wr.bottom - 24) wrap.scrollTop += 14;
        const left = Math.min(startX, e.clientX), right = Math.max(startX, e.clientX);
        const top = Math.min(startY, e.clientY), bottom = Math.max(startY, e.clientY);
        band.classList.remove('hidden');
        band.style.left = (left - wr.left + wrap.scrollLeft) + 'px';
        band.style.top = (top - wr.top + wrap.scrollTop) + 'px';
        band.style.width = (right - left) + 'px';
        band.style.height = (bottom - top) + 'px';
        const bandRect = {left, right, top, bottom};
        const hit = new Set(base);
        this.root.querySelectorAll('.list [data-path]').forEach(el=>{
          if(rectsIntersect(bandRect, el.getBoundingClientRect()))
            hit.add(el.dataset.path);
        });
        this.selected = hit;
        this.syncSelectionClasses();
        this.renderStatus(this._shown.length);
      };
      const up = ()=>{
        removeEventListener('mousemove', move);
        removeEventListener('mouseup', up);
        band.remove();
        if(!moved && !additive){ this.selected.clear(); this._anchor = null; }
        else if(moved){
          const first = this._shown.find(x=>this.selected.has(x.path));
          this._anchor = first ? first.path : null;
        }
        if(moved || !additive){
          this.syncSelectionClasses(); this.renderStatus(this._shown.length);
          this.renderPreview(); this.renderToolbar();
        }
      };
      addEventListener('mousemove', move);
      addEventListener('mouseup', up);
    });
  }
  // Shared dragover for every drop target (list folder, other set,
  // left-tree folder, empty list area): highlight + copy/move status.
  // Rules: same set = move (Ctrl copy), other set = copy (Ctrl move),
  // external app files = copy.
  dragOverDest(ev, destDir, highlightEl){
    const types = ev.dataTransfer ? [...(ev.dataTransfer.types||[])] : [];
    const external = !dragInfo &&
      (types.includes('Files') || types.includes('text/uri-list'));
    if(!dragInfo && !external) return false;
    ev.preventDefault();
    destDir = normalizePath(String(destDir || ''));
    if(dragInfo && dragInfo.paths && dragInfo.paths.some(p=>{
      const src = normalizePath(String(p));
      return destDir === src || destDir.startsWith(src.replace(/\/+$/,'') + '/');
    })){
      ev.dataTransfer.dropEffect = 'none';
      if(highlightEl) highlightEl.classList.remove('drop','drop-target');
      this.q('.status-left').textContent = S.lang==='ko'
        ? '폴더를 자기 자신이나 하위 폴더로 복사/이동할 수 없습니다'
        : 'Cannot copy/move a folder into itself or a subfolder';
      return true;
    }
    if(highlightEl) highlightEl.classList.add(
      highlightEl.classList.contains('list-wrap') ? 'drop' : 'drop-target');
    if(dragInfo && dragInfo.inZip){
      ev.dataTransfer.dropEffect = 'none';
      this.q('.status-left').textContent = t('zipNoTransfer');
      return true;
    }
    const mv = dragInfo ? (dragInfo.set!==this.idx ? (ev.shiftKey||ev.ctrlKey) : !ev.ctrlKey) : false;
    ev.dataTransfer.dropEffect = mv ? 'move' : 'copy';
    const n = dragInfo ? dragInfo.paths.length : '';
    this.q('.status-left').textContent =
      `${mv?t('move'):t('copy')} ${n} ${t('items')} → ${destDir}` +
      (dragInfo ? ` (${t('ctrlToggle')})` : '');
    return true;
  }
  async dropOnto(ev, destDir){
    ev.preventDefault();
    let info = dragInfo;
    if(!info){
      const raw = ev.dataTransfer.getData('text/bufflo-paths');
      if(raw){
        try{ info = JSON.parse(raw); }catch(e){ info = null; }
        if(Array.isArray(info)) info = {set:this.idx, paths:info};
      }
    }
    if(!info || !info.paths || !info.paths.length){
      // Files dragged in from another app: copy them in.
      const paths = externalPaths(ev.dataTransfer);
      if(paths.length) info = {set:-1, paths, external:true};
    }
    if(!info || !info.paths || !info.paths.length){
      this.renderStatus(this._shown.length); return;
    }
    if(info.inZip){
      dragInfo = null; toast(t('zipNoTransfer'));
      this.renderStatus(this._shown.length); return;
    }
    const mv = info.external ? false
      : (info.set!==this.idx ? (ev.shiftKey||ev.ctrlKey) : !ev.ctrlKey);
    dragInfo = null;
    const ok = await transferPaths(info.paths, destDir, mv, this, !!info.external);
    if(!ok) return; // transferPaths restored the status line
    if(mv) panes.forEach(pn=>{ if(pn.visible) pn.load(); });
    // The tree may now have a new subfolder under the drop target.
    this.treeChildren.delete(destDir);
    if(this.treeExpanded.has(destDir)) this.loadTreeChildren(destDir);
  }
  openEntry(e){
    const l = this.loc();
    if(l.kind==='zip'){
      if(e.is_dir) this.navigate({kind:'zip', zip:l.zip, inner:e.path});
      else if(e.is_image) this.openViewer(e);
      else this.renderPreview();
      return;
    }
    if(e.is_dir) this.navigate({kind:'dir', path:e.path});
    else if(e.is_zip) this.navigate({kind:'zip', zip:e.path, inner:''});
    else if(e.is_image) this.openViewer(e);
    else invoke('open_default',{path:e.path}).catch(err=>toast(String(err)));
  }

  pruneSelection(){
    const paths = new Set(this.entries.map(e=>e.path));
    this.selected = new Set([...this.selected].filter(p=>paths.has(p)));
    if(this._anchor && !paths.has(this._anchor)) this._anchor = null;
  }
  async load(){
    this._searchSeq++; this._deepResults = false;
    // Chrome first: breadcrumb, sidebar and toolbar always show, even if
    // the folder read below fails.
    this.renderCrumbs(); this.renderSidebar(); this.renderToolbar();
    this.ensureTreeForCurrent();
    const l = this.loc();
    const seq = (this._loadSeq = (this._loadSeq || 0) + 1);
    let loaded;
    try{
      loaded = l.kind==='dir'
        ? await invoke('list_dir',{path:l.path, showHidden:this.showHidden})
        : await invoke('zip_list',{zipPath:l.zip, inner:l.inner});
      // v28: a slower earlier load must not overwrite a newer folder.
      if(seq !== this._loadSeq) return;
      this.entries = loaded;
    }catch(err){
      if(seq !== this._loadSeq) return;
      this.entries = [];
      const home = homePath || '/';
      if(this._initialLoad && !(l.kind==='dir' && l.path===home)){
        // Saved folder is gone/broken: fall back home instead of blank.
        this.tab().loc = {kind:'dir', path:home};
        this.tab().history = [{kind:'dir', path:home}];
        this.tab().hi = 0;
        this._initialLoad = false;
        toast(String(err));
        this.renderTabs(); persistSets();
        return this.load();
      }
      toast(String(err));
    }
    this._initialLoad = false;
    this.pruneSelection();
    this._entryMap = new Map(this.entries.map(e=>[e.path,e]));
    this._zipPreviewSel = null;
    this.renderList(); this.renderPreview();
    this.refreshGit();
  }
  async refreshGit(){
    const seq = ++this._gitSeq;
    const dir = this.loc().kind==='dir' ? this.loc().path : null;
    if(!dir){ this.gitState = null; this._gitTags = new Map(); this._gitSig = '';
      this.renderStatus(this._shown.length); this.renderGit(); return; }
    let state = null;
    try{ state = await invoke('git_status',{dir}); }catch(e){ state = null; }
    if(seq !== this._gitSeq) return;
    if(this.loc().kind!=='dir' || this.loc().path !== dir) return; // moved on
    this.gitState = state;
    this.buildGitTagMap();
    // v28: load() already rendered the list; only re-render when the
    // visible tags actually changed (first git result included).
    const sig = state && state.is_repo
      ? state.root + '|' + [...this._gitTags].map(([k,v])=>k+':'+v).join(',')
      : '';
    if(sig !== this._gitSig){ this._gitSig = sig; this.renderList(); }
    else this.renderStatus(this._shown.length);
    this.renderGit();
  }
  renderToolbar(){
    const inZip = this.loc().kind==='zip';
    const sel = this.selected.size > 0;
    const btn = (id, ic, label, dis=false, on=false) =>
      `<button class="tool ${on?'on':''}" id="tool-${this.idx}-${id}" ${dis?'disabled':''} title="${label}"><span class="ic">${ic}</span><span class="tool-label">${label}</span></button>`;
    this.q('.toolbar').innerHTML =
      btn('new','＋',t('new'),inZip) +
      btn('cut','✂️',t('cut'),inZip||!sel) + btn('copy','⧉',t('copy'),inZip||!sel) +
      btn('paste','📋',t('paste'),inZip||!clipboard) +
      btn('rename','✏️',t('rename'),inZip||this.selected.size!==1) +
      btn('del','🗑️',t('del'),inZip||!sel) +
      btn('extract','📤',t('extract'), !(inZip || [...this.selected].some(p=>this.entryByPath(p)?.is_zip))) +
      `<span class="spacer"></span>` +
      btn('hidden','👁️',t('hidden'),false,this.showHidden) +
      btn('view-list','☰',t('list'),false,this.view==='list') +
      btn('view-grid','▦',t('grid'),false,this.view==='grid');
    const on = (id, fn)=>{ const el=this.q('#tool-'+this.idx+'-'+id); if(el) el.onclick=fn; };
    on('new', ()=>showCtxMenuAt(this.q('#tool-'+this.idx+'-new'), [
      [t('newFolder'), ()=>promptModal(t('newFolder'), 'New Folder', async (name)=>{
        await invoke('create_folder',{parent:this.loc().path, name}); this.load(); })],
      [t('newFile'), ()=>promptModal(t('newFile'), 'new.txt', async (name)=>{
        await invoke('create_file',{parent:this.loc().path, name}); this.load(); })],
    ]));
    on('cut', ()=>{ clipboard = {paths:[...this.selected], mv:true}; panes.forEach(p=>p.renderToolbar()); });
    on('copy', ()=>{ clipboard = {paths:[...this.selected], mv:false}; panes.forEach(p=>p.renderToolbar()); });
    on('paste', async ()=>{ if(!clipboard) return;
      const clip = clipboard, destDir = this.loc().path;
      try{ await invoke('copy_move',{paths:clip.paths, destDir, mv:clip.mv});
        if(clip.mv && clipboard === clip) clipboard = null; this.load(); }
      catch(err){ toast(String(err)); } });
    on('rename', ()=>{ const p=[...this.selected][0];
      promptModal(t('rename'), baseOf(p), async (name)=>{
        await invoke('rename',{path:p, newName:name}); this.load(); }); });
    on('del', async ()=>{ const paths=[...this.selected];
      try{ await invoke('trash',{paths}); this.selected.clear(); this._anchor=null; this.load(); }
      catch(err){ toast(String(err)); } });
    on('extract', ()=>this.extractSelected());
    on('hidden', ()=>{ this.showHidden=!this.showHidden; persistSets(); this.load(); });
    on('view-list', ()=>{ this.view='list'; persistSets(); this.renderToolbar(); this.renderList(); });
    on('view-grid', ()=>{ this.view='grid'; persistSets(); this.renderToolbar(); this.renderList(); });
  }
  async extractSelected(){
    const l = this.loc();
    try{
      if(l.kind==='zip'){
        const inner = [...this.selected];
        const dest = parentOf(l.zip);
        const written = await invoke('zip_extract',{zipPath:l.zip, innerPaths:inner, destDir:dest});
        toast(`${t('extract')}: ${written.length} → ${dest}`);
        this.navigate({kind:'dir', path:dest});
      } else {
        for(const p of this.selected){
          const e = this.entryByPath(p); if(!e || !e.is_zip) continue;
          const dest = this.loc().path + '/' + baseOf(p).replace(/\.[^.]+$/,'');
          await invoke('zip_extract',{zipPath:p, innerPaths:[], destDir:dest});
          toast(`${t('extract')}: ${dest}`);
        }
        this.load();
      }
    }catch(err){ toast(String(err)); }
  }
  showCtx(x, y, e){
    const inZip = this.loc().kind==='zip';
    const menuDir = inZip ? null : this.loc().path;
    const menuSel = [...this.selected];
    const items = [[t('open'), ()=>this.openEntry(e)]];
    items.push(['📏 크기 보기', ()=>window.showSizePopup && showSizePopup({
      x, y, name:e.name, path:e.path, isDir:e.is_dir,
      knownSize:e.is_dir ? null : e.size})]);
    if(e.is_zip && !inZip) items.push([t('extractHere'), ()=>this.extractSelected()]);
    if(inZip) items.push([t('extract'), ()=>this.extractSelected()]);
    items.push('-');
    if(!inZip){
      items.push([t('cut'), ()=>{ clipboard={paths:menuSel,mv:true}; panes.forEach(p=>p.renderToolbar()); }]);
      items.push([t('copy'), ()=>{ clipboard={paths:menuSel,mv:false}; panes.forEach(p=>p.renderToolbar()); }]);
      items.push([t('compress'), async ()=>{
        const paths = menuSel;
        const dest = menuDir + '/' + (paths.length===1 ? baseOf(paths[0]) : 'archive') + '.zip';
        // Never silently overwrite an existing zip.
        try{
          const existing = await invoke('list_dir',{path:menuDir, showHidden:true});
          if(existing.some(en=>en.name === baseOf(dest))){
            const ok = await confirmModal(t('compress'),
              [t('overwrite') + ': ' + dest], t('ok'));
            if(!ok) return;
          }
        }catch(err){ toast(String(err)); return; }
        if(window.compressWithPopup){ window.compressWithPopup(x, y, this, paths, dest); return; }
        try{ await invoke('zip_create',{destZip:dest, paths}); this.load(); }
        catch(err){ toast(String(err)); } }]);
      items.push([t('rename'), ()=>promptModal(t('rename'), e.name, async (name)=>{
        await invoke('rename',{path:e.path, newName:name}); this.load(); })]);
      items.push([t('del'), async ()=>{
        try{
          await invoke('trash',{paths:menuSel});
          this.selected.clear(); this._anchor = null; this.load();
        }catch(err){ toast(String(err)); }
      }]);
      items.push('-');
      if(e.is_dir) items.push([t('addBookmark'), ()=>{
        if(!S.bookmarks.includes(e.path)){ S.bookmarks.push(e.path); persistSets(); renderAllSidebars(); } }]);
      items.push([t('openTerminalHere'), ()=>{ this.termOpen=true; this.applyTerm();
        this.termCd(e.is_dir ? e.path : this.curDir(), true); }]);
    }
    const dest = this.destPane();
    if(dest && !inZip){
      items.push([`${t('copyToOther')} ${t('set')} ${dest.idx+1} (F5)`, ()=>this.copyMoveToOther(false)]);
      items.push([`${t('moveToOther')} ${t('set')} ${dest.idx+1} (F6)`, ()=>this.copyMoveToOther(true)]);
    }
    const copyPathText = inZip ? this.loc().zip + '!' + e.path : e.path;
    items.push([t('copyPath'), async ()=>{
      try{
        if(!navigator.clipboard || !navigator.clipboard.writeText)
          throw new Error('clipboard unavailable');
        await navigator.clipboard.writeText(copyPathText);
        toast(copyPathText);
      }catch(err){ toast(String(err)); }
    }]);
    showMenu(x, y, items);
  }
  async renderPreview(){
    if(!this.rightOpen) return;
    const pane = this.q('.preview-pane');
    const seq = ++this._previewSeq;
    const sel = [...this.selected].map(p=>this.entryByPath(p)).filter(Boolean);
    const l = this.loc();
    const mp3Path = (sel.length===1 && l.kind==='dir' && sel[0].ext==='mp3') ? sel[0].path : null;
    // Selecting anything else (or navigating away) stops the test track.
    if(currentAudio && currentAudio.path !== mp3Path) await stopAudio();
    if(seq !== this._previewSeq) return;
    if(sel.length !== 1){
      pane.innerHTML = `<div class="dim">${sel.length ? sel.length + ' ' + t('selected') : t('noPreview')}</div>`;
      return;
    }
    const e = sel[0];
    let media = `<div style="font-size:64px;text-align:center;padding:16px">${iconFor(e)}</div>`;
    pane.innerHTML = media + `<h3 style="word-break:break-all">${esc(e.name)}</h3>
      <div class="kv">
        <b>${t('kind')}</b><span>${e.is_dir?t('folder'):e.is_zip?t('zipFolder'):e.is_image?t('image'):t('file')}</span>
        <b>${t('size')}</b><span>${e.is_dir?'—':fmtSize(e.size)}</span>
        <b>${t('modified')}</b><span>${fmtDate(e.modified)}</span>
        <b>${t('path')}</b><span style="word-break:break-all">${esc(l.kind==='zip'?l.zip+'!'+e.path:e.path)}</span>
      </div><div class="preview-extra"></div>`;
    const extra = this.q('.preview-extra');
    if(e.is_zip && l.kind==='dir'){
      await this.renderZipPreview(e, extra, seq);
    } else if(e.is_zip && l.kind==='zip'){
      extra.innerHTML = `<p class="dim">${t('zipInZip')}</p>`;
    } else if(e.ext==='mp3' && l.kind==='dir'){
      this.renderAudioPreview(e, extra);
    } else if(e.ext==='mp3' && l.kind==='zip'){
      extra.innerHTML = `<p class="dim">${t('audioInZip')}</p>`;
    } else if(e.is_image){
      try{
        const url = l.kind==='zip'
          ? await invoke('zip_image_preview',{zipPath:l.zip, inner:e.path, max:900})
          : await invoke('image_preview',{path:e.path, max:900});
        if(seq !== this._previewSeq || [...this.selected][0] !== e.path) return;
        pane.querySelector('div').outerHTML = `<img class="big preview-img" src="${url}" alt="">`;
        this.q('.preview-img').onclick = ()=>this.openViewer(e);
      }catch(err){ if(seq === this._previewSeq) extra.innerHTML = `<p class="err">${esc(String(err))}</p>`; }
    } else if(!e.is_dir && e.size < 2*1024*1024){
      try{
        const text = l.kind==='zip'
          ? await invoke('zip_text_preview',{zipPath:l.zip, inner:e.path})
          : await invoke('text_preview',{path:e.path});
        if(seq === this._previewSeq && [...this.selected][0] === e.path)
          extra.innerHTML = `<pre>${esc(text.slice(0,8000))}</pre>`;
      }catch(_){ /* binary: no text preview */ }
    }
  }
  // ZIP selected in the list: show the whole inside (folders + sizes)
  // here in Preview and extract picked entries or everything, without
  // entering the zip. Same no-overwrite extraction as everywhere else.
  async renderZipPreview(e, extra, seq){
    const dest = this.loc().path + '/' + baseOf(e.path).replace(/\.[^.]+$/,'');
    extra.innerHTML = `<div class="zip-preview">
      <div class="zip-preview-head"><b>${t('zipContents')}</b></div>
      <div class="dim">${t('extractDest')}: ${esc(dest)}</div>
      <div class="zip-preview-actions">
        <button class="zip-extract-sel" disabled>${t('extractSelected')}</button>
        <button class="zip-extract-all">${t('extractAll')}</button>
      </div>
      <div class="zip-preview-list dim">…</div>
      <div class="zip-preview-msg"></div>
    </div>`;
    if(!this._zipPreviewSel || this._zipPreviewSel.zip !== e.path)
      this._zipPreviewSel = {zip:e.path, paths:new Set()};
    const picked = this._zipPreviewSel.paths;
    const listEl = extra.querySelector('.zip-preview-list');
    const msgEl = extra.querySelector('.zip-preview-msg');
    const selBtn = extra.querySelector('.zip-extract-sel');
    const syncBtn = ()=>{
      selBtn.disabled = picked.size===0;
      selBtn.textContent = t('extractSelected') + (picked.size ? ` (${picked.size})` : '');
    };
    const doExtract = async (innerPaths)=>{
      msgEl.innerHTML = '';
      try{
        const written = await invoke('zip_extract',{zipPath:e.path, innerPaths, destDir:dest});
        toast(`${t('extract')}: ${written.length} → ${dest}`);
        this.load();
      }catch(err){ msgEl.innerHTML = `<p class="err">${esc(String(err))}</p>`; }
    };
    selBtn.onclick = ()=>doExtract([...picked]);
    extra.querySelector('.zip-extract-all').onclick = ()=>doExtract([]);
    let preview;
    try{
      preview = await invoke('zip_entries',{zipPath:e.path});
    }catch(err){
      if(seq === this._previewSeq) listEl.innerHTML = `<p class="err">${esc(String(err))}</p>`;
      return;
    }
    if(seq !== this._previewSeq || [...this.selected][0] !== e.path) return;
    if(!preview.entries.length){
      listEl.innerHTML = `<div class="dim">${t('zipEmpty')}</div>`;
      return;
    }
    listEl.classList.remove('dim');
    listEl.innerHTML = preview.entries.map(en=>{
      const depth = en.path.split('/').length - 1;
      return `<label class="zip-row" style="padding-left:${6 + depth*16}px" title="${esc(en.path)}">
        <input type="checkbox" data-zip-pick="${esc(en.path)}" ${picked.has(en.path)?'checked':''}>
        <span class="zip-row-ic">${iconFor(en)}</span>
        <span class="zip-row-name">${esc(en.name)}</span>
        <span class="zip-row-size">${fmtSize(en.size)}</span>
      </label>`;
    }).join('') + (preview.truncated
      ? `<div class="dim">${t('zipTruncated').replace('{n}', preview.entries.length).replace('{total}', preview.total)}</div>`
      : '');
    listEl.querySelectorAll('[data-zip-pick]').forEach(cb=>cb.onchange=()=>{
      cb.checked ? picked.add(cb.dataset.zipPick) : picked.delete(cb.dataset.zipPick);
      syncBtn();
    });
    syncBtn();
  }
  // MP3 selected: one-track test play in Preview (native mpv/ffplay).
  renderAudioPreview(e, extra){
    extra.innerHTML = `<div class="audio-preview">
      <div class="audio-head"><b>${t('audioTest')}</b></div>
      <div class="audio-controls">
        <button class="audio-play" title="${t('play')}">▶ ${t('play')}</button>
        <button class="audio-stop" title="${t('stop')}" disabled>■ ${t('stop')}</button>
      </div>
      <div class="audio-bar"><div class="audio-fill"></div></div>
      <div class="audio-meta"><span class="audio-time">0:00 / --:--</span>
        <span class="audio-state dim"></span></div>
      <div class="audio-msg"></div>
    </div>`;
    const playBtn = extra.querySelector('.audio-play');
    const stopBtn = extra.querySelector('.audio-stop');
    const fill = extra.querySelector('.audio-fill');
    const timeEl = extra.querySelector('.audio-time');
    const stateEl = extra.querySelector('.audio-state');
    const msgEl = extra.querySelector('.audio-msg');
    const show = (st)=>{
      if(!st){
        fill.style.width = '0%'; timeEl.textContent = '0:00 / --:--';
        stateEl.textContent = ''; stopBtn.disabled = true;
        playBtn.innerHTML = `▶ ${t('play')}`;
        return;
      }
      const pct = st.duration ? Math.min(100, st.position / st.duration * 100) : 0;
      fill.style.width = pct + '%';
      timeEl.textContent = `${fmtTime(st.position)} / ${fmtTime(st.duration)}`;
      stateEl.textContent = (st.finished ? t('finished') : st.paused ? t('paused') : t('playing'))
        + (st.player ? ` · ${st.player}` : '');
      stopBtn.disabled = st.finished;
      playBtn.innerHTML = st.playing ? `⏸ ${t('pause')}` : `▶ ${t('play')}`;
    };
    const poll = ()=>{
      if(currentAudio && currentAudio.timer) clearInterval(currentAudio.timer);
      const timer = setInterval(async ()=>{
        if(!currentAudio || currentAudio.path !== e.path){ clearInterval(timer); return; }
        let st = null;
        try{ st = await invoke('audio_status'); }catch(err){}
        if(!document.body.contains(extra)){ clearInterval(timer); return; }
        if(!st || st.path !== e.path){ clearInterval(timer); show(null); return; }
        show(st);
        if(st.finished){
          clearInterval(timer);
          if(currentAudio && currentAudio.path === e.path) currentAudio = null;
        }
      }, 500);
      if(currentAudio) currentAudio.timer = timer;
    };
    playBtn.onclick = async ()=>{
      msgEl.innerHTML = '';
      try{
        if(currentAudio && currentAudio.path === e.path){
          const st = await invoke('audio_toggle_pause');
          show(st); poll();
        } else {
          await stopAudio();
          currentAudio = {path:e.path, paneIdx:this.idx, timer:null};
          const st = await invoke('audio_play',{path:e.path});
          show(st); poll();
        }
      }catch(err){
        // No mpv/ffplay, codec or audio-device failure: say why here.
        if(currentAudio && currentAudio.path === e.path) currentAudio = null;
        show(null);
        msgEl.innerHTML = `<p class="err">${esc(String(err))}</p>`;
      }
    };
    stopBtn.onclick = async ()=>{ await stopAudio(); show(null); };
    // Re-rendered while this track is playing: keep showing its progress.
    if(currentAudio && currentAudio.path === e.path){
      invoke('audio_status').then(st=>{ if(st && st.path===e.path){ show(st); poll(); } })
        .catch(()=>{});
    } else show(null);
  }
  async openViewer(e){
    const loc = this.loc(); // captured: draw must not follow later navigation
    const imgs = this.entries.filter(x=>x.is_image);
    let idx = Math.max(0, imgs.findIndex(x=>x.path===e.path));
    let zoom = 1, rot = 0;
    const v = showSidePane('viewer-panel', true); if(!v) return;
    let drawSeq = 0;
    const applyZoom = ()=>{
      // v28: zoom/rotate only transforms the loaded <img>; it must not
      // re-render the viewer or re-request the 2400px preview per tick.
      const img = $('#viewer-img');
      if(img) img.style.transform = `scale(${zoom}) rotate(${rot}deg)`;
      const pct = $('#v-pct'); if(pct) pct.textContent = Math.round(zoom*100) + '%';
    };
    const token = {};
    const draw = async ()=>{
      if(!this.viewer || this.viewer._token !== token) return;
      const seq = ++drawSeq;
      const cur = imgs[idx];
      if(!cur) return;
      v.innerHTML = `<div id="viewer-bar">
          <button id="v-prev" title="←">‹</button><span>${esc(cur.name)} (${idx+1}/${imgs.length})</span>
          <button id="v-next" title="→">›</button><span class="spacer"></span>
          <button id="v-zout" title="−">－</button><span id="v-pct">${Math.round(zoom*100)}%</span>
          <button id="v-zin" title="+">＋</button>
          <button id="v-rot" title="Rotate">⟳</button>
          <button id="v-close" title="Esc">✕</button></div>
        <div id="viewer-img-wrap"><img id="viewer-img" alt=""></div>`;
      $('#v-prev').onclick = ()=>{ idx=(idx-1+imgs.length)%imgs.length; zoom=1; rot=0; draw(); };
      $('#v-next').onclick = ()=>{ idx=(idx+1)%imgs.length; zoom=1; rot=0; draw(); };
      $('#v-zin').onclick = ()=>{ zoom=Math.min(zoom*1.25,8); applyZoom(); };
      $('#v-zout').onclick = ()=>{ zoom=Math.max(zoom/1.25,0.1); applyZoom(); };
      $('#v-rot').onclick = ()=>{ rot=(rot+90)%360; applyZoom(); };
      $('#v-close').onclick = ()=>this.closeViewer();
      $('#viewer-img-wrap').onwheel = (ev)=>{ ev.preventDefault();
        zoom = Math.min(8, Math.max(0.1, zoom * (ev.deltaY<0?1.12:0.89))); applyZoom(); };
      try{
        const url = loc.kind==='zip'
          ? await invoke('zip_image_preview',{zipPath:loc.zip, inner:cur.path, max:2400})
          : await invoke('image_preview',{path:cur.path, max:2400});
        if(seq !== drawSeq) return;
        if(!this.viewer || this.viewer._token !== token) return;
        const img = $('#viewer-img'); if(!img) return;
        img.src = url;
        applyZoom();
      }catch(err){ if(seq === drawSeq && this.viewer && this.viewer._token === token) toast(String(err)); }
    };
    this.viewer = {_token:token, draw, prev:()=>{idx=(idx-1+imgs.length)%imgs.length;zoom=1;rot=0;draw();},
              next:()=>{idx=(idx+1)%imgs.length;zoom=1;rot=0;draw();}};
    draw();
  }
  closeViewer(){ const v=$('#viewer-panel'); if(v) closePanel(v); this.viewer = null; }

  // ---------- git panel ----------
  switchRTab(name){
    this.root.querySelectorAll('.rtab').forEach(el=>el.classList.toggle('on', el.dataset.rtab===name));
    this.q('.preview-pane').classList.toggle('hidden', name!=='preview');
    this.q('.git-pane').classList.toggle('hidden', name!=='git');
    if(name==='git'){ stopAudioForPane(this.idx); this.renderGit(); }
    else if(name==='preview') this.renderPreview();
  }
  async renderGit(){
    const pane = this.q('.git-pane');
    const seq = ++this._gitRenderSeq;
    const dir = this.loc().kind==='dir' ? this.loc().path : null;
    // Preserve an unsent commit message across re-renders of same dir.
    const prevTa = this.q('.commit-msg');
    if(prevTa && this._gitCommitMsg && this._gitCommitMsg.dir === dir)
      this._gitCommitMsg.msg = prevTa.value;
    const stillCurrent = ()=>
      seq === this._gitRenderSeq && this.loc().kind==='dir' &&
      this.loc().path === dir;
    if(!dir){ pane.innerHTML = `<div class="dim">${t('notRepo')} (zip)</div>`; return; }
    if(!this.gitState || !this.gitState.is_repo){
      pane.innerHTML = `<div class="git-head">Git</div><p class="dim">${t('notRepo')}</p>
        <div class="git-actions">
          <button class="git-init">${t('init')}</button>
          <button class="git-clone">${t('clone')}</button>
        </div><div class="git-msg"></div>`;
      const msgEl = pane.querySelector('.git-msg');
      pane.querySelector('.git-init').onclick = async ()=>{
        try{ await invoke('git_init',{dir}); if(stillCurrent()) this.refreshGit(); }
        catch(err){ if(msgEl.isConnected)
          msgEl.innerHTML = `<p class="err">${esc(String(err))}</p>`; } };
      pane.querySelector('.git-clone').onclick = ()=>
        promptModal(t('cloneUrl'), 'https://github.com/', async (url)=>{
          toast(t('clone') + '…', 60000);
          const out = await invoke('git_clone',{url, destParent:dir});
          toast(out || t('clone'));
          if(this.loc().kind==='dir' && this.loc().path === dir) this.load();
        });
      return;
    }
    const g = this.gitState;
    const fileRow = (f)=>{
      const c = f.index!==' ' && f.index!=='?' ? f.index : f.worktree;
      const staged = f.index!==' ' && f.index!=='?';
      return `<div class="gfile" data-gfile="${esc(f.path)}" data-staged="${staged?1:0}">
        <span class="tag ${c==='?'?'Q':c}">${c==='?'?'??':c}</span>
        <span class="gp" title="${esc(f.path)}">${esc(f.path)}</span>
        <button data-gact="${staged?'unstage':'stage'}" data-gpath="${esc(f.path)}"
          title="${staged?t('unstage'):t('stage')}">${staged?'−':'+'}</button></div>`;
    };
    pane.innerHTML = `
      <div class="git-head">⎇ ${esc(g.branch || 'HEAD')}
        ${g.ahead?`<span class="dim">↑${g.ahead} ${t('ahead')}</span>`:''}
        ${g.behind?`<span class="dim">↓${g.behind} ${t('behind')}</span>`:''}</div>
      <div class="dim" style="word-break:break-all">${esc(g.root)}</div>
      <div class="git-actions">
        <button data-gsync="fetch">${t('fetch')}</button>
        <button data-gsync="pull">${t('pull')}</button>
        <button data-gsync="push">${t('push')}</button>
        <button class="git-refresh">${t('refresh')}</button>
        <button class="git-clone2">${t('clone')}</button>
      </div>
      <div class="git-head">${t('changes')} (${g.files.length})</div>
      ${g.files.length ? g.files.map(fileRow).join('') : `<p class="dim">${t('clean')}</p>`}
      <div class="git-diff hidden"></div>
      <textarea class="commit-msg" placeholder="${t('commitMsg')}"></textarea>
      <div class="git-actions"><button class="git-commit primary">${t('commit')}</button></div>
      <div class="git-msg"></div>
      <div class="git-head">${t('log')}</div><div class="git-log dim">…</div>`;
    const msgEl = pane.querySelector('.git-msg');
    const msg = (text, isErr)=>{
      if(msgEl && msgEl.isConnected)
        msgEl.innerHTML = `<p class="${isErr?'err':'dim'}">${esc(text)}</p>`;
    };
    const ta = pane.querySelector('.commit-msg');
    if(this._gitCommitMsg && this._gitCommitMsg.dir === dir)
      ta.value = this._gitCommitMsg.msg || '';
    ta.oninput = ()=>{ this._gitCommitMsg = {dir, msg:ta.value}; };
    pane.querySelectorAll('[data-gsync]').forEach(el=>el.onclick=async ()=>{
      const op = el.dataset.gsync;
      msg(op + '…');
      try{ const out = await invoke('git_sync',{dir, op});
        msg(out || 'OK'); if(stillCurrent()) this.refreshGit(); }
      catch(err){ msg(String(err), true); } });
    pane.querySelector('.git-refresh').onclick = ()=>this.refreshGit();
    pane.querySelector('.git-clone2').onclick = ()=>
      promptModal(t('cloneUrl'), 'https://github.com/', async (url)=>{
        const out = await invoke('git_clone',{url, destParent:dir});
        toast(out || t('clone'));
        if(this.loc().kind==='dir' && this.loc().path === dir) this.load();
      });
    pane.querySelectorAll('[data-gact]').forEach(el=>el.onclick=async (ev)=>{
      ev.stopPropagation();
      const file = el.dataset.gpath, act = el.dataset.gact;
      try{
        if(act==='stage') await invoke('git_stage',{dir, files:[file]});
        else await invoke('git_unstage',{dir, files:[file]});
        if(stillCurrent()) this.refreshGit();
      }catch(err){ msg(String(err), true); } });
    pane.querySelectorAll('[data-gfile]').forEach(el=>el.onclick=async ()=>{
      const diffEl = pane.querySelector('.git-diff');
      const file = el.dataset.gfile, staged = el.dataset.staged==='1';
      try{
        const diff = await invoke('git_diff',{dir, file, staged});
        if(!stillCurrent() || !diffEl.isConnected) return;
        diffEl.classList.remove('hidden');
        diffEl.innerHTML = esc(diff || '(no diff)').split('\n').map(line=>
          line.startsWith('+') && !line.startsWith('+++') ? `<span class="add">${line}</span>` :
          line.startsWith('-') && !line.startsWith('---') ? `<span class="del">${line}</span>` : line
        ).join('\n');
      }catch(err){ msg(String(err), true); } });
    pane.querySelector('.git-commit').onclick = async ()=>{
      const message = ta.value;
      try{ const out = await invoke('git_commit',{dir, message});
        this._gitCommitMsg = {dir, msg:''}; ta.value = '';
        msg(out || 'committed');
        if(stillCurrent()) this.refreshGit(); }
      catch(err){ msg(String(err), true); } };
    try{
      const log = await invoke('git_log',{dir, limit:15});
      if(!stillCurrent()) return;
      const logEl = pane.querySelector('.git-log');
      if(logEl && logEl.isConnected) logEl.innerHTML = log.map(l=>
        `<div class="log-row"><span class="lh">${esc(l.hash)}</span> ${esc(l.subject)}
         <div class="dim">${esc(l.date)} · ${esc(l.author)}</div></div>`).join('') || '—';
    }catch(_){
      if(!stillCurrent()) return;
      const logEl = pane.querySelector('.git-log');
      if(logEl && logEl.isConnected) logEl.textContent='—';
    }
  }

  // ---------- terminal (xterm.js + real PTY shell) ----------
  applyPaneSize(){
    const w = this.root.clientWidth;
    if(!w) return;
    this.root.classList.toggle('pane-narrow', w < 900);
    this.root.classList.toggle('pane-tiny', w < 700);
    this.root.classList.toggle('pane-mini', w < 540);
    this.applyPaneWidths();
    const center = this.q('.center');
    const cw = center ? center.clientWidth : w;
    if(center){
      center.classList.toggle('col-narrow', cw < 560);
      center.classList.toggle('col-tiny', cw < 460);
      center.classList.toggle('col-mini', cw < 370);
    }
    if(this.visible && this.termOpen){ this.applyTermHeight(); this.fitTerm(); }
  }
  termEffectiveHeight(){
    const paneH = this.root.clientHeight || 0;
    if(!paneH) return Math.min(this.termHeight, 200);
    // Default (never dragged) height stays within ~25% of the set;
    // a height the user dragged to is kept, capped at 45% so the file
    // list can never be squeezed out like in the v2 stacked screenshot.
    const cap = this.termHeightCustom ? paneH*0.45 : paneH*0.25;
    return Math.max(70, Math.min(this.termHeight, cap));
  }
  applyTermHeight(){
    const el = this.q('.term');
    if(el) el.style.height = this.termEffectiveHeight() + 'px';
  }
  fitTerm(){
    if(!this.term || !this.visible || !this.termOpen) return;
    const el = this.q('.term');
    if(!el || !el.clientWidth || !el.clientHeight) return;
    const cols = Math.max(20, Math.floor(el.clientWidth / 8.4));
    const rows = Math.max(4, Math.floor(el.clientHeight / 17));
    this.term.resize(cols, rows);
    if(this.termId) invoke('term_resize',{id:this.termId, cols, rows}).catch(()=>{});
  }
  startTerm(cwd){
    if(this._termPromise) return this._termPromise;
    this._termStarting = true;
    this._termPromise = (async ()=>{
      try{ await this._startTerm(cwd); }
      finally { this._termStarting = false; this._termPromise = null; }
    })();
    return this._termPromise;
  }
  // Drop files onto this set's terminal: insert the full quoted paths
  // into the shell input only. No Enter is sent, nothing executes.
  async insertPathsToTerminal(paths){
    paths = (paths || []).filter(x=>typeof x==='string' && x);
    if(!paths.length) return;
    setActive(this.idx);
    if(!this.termOpen){ this.termOpen = true; persistSets(); this.applyTerm(); }
    if(!this.termId) await this.startTerm(this.curDir());
    if(!this.termId){ toast('terminal start failed'); return; }
    const text = paths.map(shellQuote).join(' ') + ' ';
    try{
      await invoke('term_write',{id:this.termId, data:text});
      if(this.term) this.term.focus();
    }catch(err){ toast(String(err)); }
  }
  async _startTerm(cwd){
    if(!window.Terminal){ toast('xterm.js load failed'); return; }
    if(!this.term){
      this.term = new Terminal({fontSize:13, fontFamily:'"JetBrains Mono","Noto Sans Mono",monospace',
        theme:termTheme(), scrollback:1000});
      this.term.open(this.q('.term'));
      this.term.onData((data)=>{ if(this.termId) invoke('term_write',{id:this.termId, data}).catch(()=>{}); });
    }
    if(this.termId){ await invoke('term_kill',{id:this.termId}).catch(()=>{}); this.termId = null; }
    this.term.reset();
    const el = this.q('.term');
    const cols = Math.max(20, Math.floor(el.clientWidth / 8.4));
    const rows = Math.max(4, Math.floor(el.clientHeight / 17));
    this.term.resize(cols, rows);
    try{
      this.termId = await invoke('term_spawn',{cwd, cols, rows});
      this.termCwd = cwd;
    }catch(err){ this.term.writeln('\r\n[terminal start failed: ' + err + ']'); }
  }
  termCd(path, force=false){
    if(!this.termId || !this.termOpen) return;
    if(!force && path === this.termCwd) return;
    this.termCwd = path;
    invoke('term_write',{id:this.termId, data:`cd ${shellQuote(path)}\n`}).catch(()=>{});
  }
  applyTerm(){
    // The terminal bar always stays visible so a collapsed terminal can
    // be reopened with its button, not only Ctrl+`.
    this.q('.term').classList.toggle('hidden', !this.termOpen);
    this.q('.term-resize').classList.toggle('hidden', !this.termOpen);
    const toggle = this.q('.term-toggle');
    toggle.textContent = this.termOpen ? '▾' : '▸';
    toggle.title = this.termOpen ? 'Hide terminal (Ctrl+`)' : 'Show terminal (Ctrl+`)';
    this.applyTermHeight();
    this.q('.term-sync').checked = this.termSync;
    if(this.visible && this.termOpen && !this.termId) this.startTerm(this.curDir());
    else if(this.visible && this.termOpen){
      setTimeout(()=>this.fitTerm(), 30);
      // Folder may have changed while the terminal was collapsed
      // (termCd is a no-op then); catch up on reopen.
      if(this.termSync && this.termCwd !== this.curDir())
        this.termCd(this.curDir());
    }
  }
  releaseMemory(){
    stopAudioForPane(this.idx);
    if(this.viewer) this.viewer = null;
    this.entries = []; this._shown = []; this._rendered = 0;
    this._entryMap.clear(); this.gitState = null; this._zipPreviewSel = null;
    this.treeChildren.clear();
    if(this._listObserver){ this._listObserver.disconnect(); this._listObserver=null; }
    if(this.thumbObserver){ this.thumbObserver.disconnect(); this.thumbObserver=null; }
    const list=this.q('.list'); if(list) list.innerHTML='';
    const prev=this.q('.preview-pane'); if(prev) prev.innerHTML='';
    const git=this.q('.git-pane'); if(git) git.innerHTML='';
    this.loaded = false;
  }
  applyRight(){
    this.q('.right').classList.toggle('hidden', !this.rightOpen);
    this.q('.right-open').classList.toggle('hidden', this.rightOpen);
    const tg=this.q('.preview-toggle');
    if(tg){ tg.classList.toggle('on', this.rightOpen); tg.title=this.rightOpen?'미리보기 닫기':'미리보기 열기'; }
    if(!this.rightOpen){
      stopAudioForPane(this.idx);
      const prev=this.q('.preview-pane'); if(prev) prev.innerHTML='';
      this._zipPreviewSel=null;
    }
    this.applyPaneWidths();
  }
}

// ---------- layout ----------
function applyLayout(){
  S.layout = normalizeLayout(S.layout);
  const n = visibleCount();
  const sets = $('#sets');
  sets.className = 'layout-' + S.layout;
  panes.forEach((p,i)=>{
    const was = p.visible;
    p.visible = i < n;
    p.root.classList.toggle('hidden', !p.visible);
    p.root.style.flex = '';
    if(was && !p.visible) p.releaseMemory();
  });
  document.querySelectorAll('[data-layout]').forEach(el=>{
    el.classList.toggle('on', el.dataset.layout===S.layout);
    el.title = layoutLabel(el.dataset.layout);
  });
  if(activeSet >= n) activeSet = 0;
  if(prevActiveSet !== null && prevActiveSet >= n) prevActiveSet = null;
  panes.forEach((p,j)=>p.root.classList.toggle('active', j===activeSet));
  // Every visible set loads, including Set 1 (v2 only ever loaded Set 2
  // from here, which is why Set 1 stayed blank after the boot crash).
  panes.forEach(p=>{
    if(p.visible && !p.loaded){ p.loaded = true; p.load(); }
  });
  requestAnimationFrame(()=>panes.forEach(p=>{
    if(p.visible){ p.applyPaneSize(); p.applyTerm(); }
  }));
}
let _seenTwoRowLayout = false;
function setLayout(layout){
  S.layout = normalizeLayout(layout);
  // First entry into a two-row layout starts with terminals collapsed
  // so the file lists keep their height; later layout switches
  // preserve each pane's terminal choice.
  const twoRow = S.layout==='2x1' || S.layout==='2x2';
  if(twoRow && !_seenTwoRowLayout)
    panes.forEach(p=>{ p.termOpen = false; });
  if(twoRow) _seenTwoRowLayout = true;
  persistSets();
  applyLayout();
  toast(layoutLabel(S.layout));
}

// ---------- settings ----------
function applyTheme(){ document.documentElement.dataset.theme = S.theme; $('#theme-sel').value = S.theme;
  const th=termTheme(); panes.forEach(p=>{ if(p.term) p.term.options.theme = th; }); }
function applyLang(){
  document.documentElement.lang = S.lang;
  $('#lang-btn').textContent = S.lang==='ko' ? 'English' : '한국어';
  $('#layout-label').textContent = t('layout');
  document.querySelectorAll('[data-layout]').forEach(el=>{
    el.textContent = el.dataset.layout.replace('x','×');
    el.title = layoutLabel(el.dataset.layout);
  });
  panes.forEach((p,i)=>{
    p.q('.search').placeholder = t('search');
    if(!p.visible) return;
    p.applyPaneWidths();
    p.renderSidebar(); p.renderToolbar(); p.renderList(); p.renderPreview(); p.renderGit();
  });
}
function openSettings(){
  const box = openDialogPane(`<h3>${t('settings')}</h3>
    <label>${t('layout')}<br><select id="set-layout" style="width:100%">
      ${['1x1','1x2','2x1','2x2'].map(v=>
        `<option value="${v}" ${S.layout===v?'selected':''}>${layoutLabel(v)}</option>`).join('')}
    </select></label>
    <label>${t('theme')}<br><select id="set-theme" style="width:100%">
      ${THEMES.map(([v,label])=>`<option value="${v}" ${S.theme===v?'selected':''}>${label}</option>`).join('')}
    </select></label>
    <label>${t('language')}<br><select id="set-lang" style="width:100%">
      <option value="en" ${S.lang==='en'?'selected':''}>English</option>
      <option value="ko" ${S.lang==='ko'?'selected':''}>한국어</option></select></label>
    <label>압축 속도<br><select id="set-compress" style="width:100%">
      <option value="fast" ${S.compressLevel!=='normal'&&S.compressLevel!=='max'?'selected':''}>빠름 (기본, mp3·jpg 등은 무압축으로 바로 넣음)</option>
      <option value="normal" ${S.compressLevel==='normal'?'selected':''}>보통</option>
      <option value="max" ${S.compressLevel==='max'?'selected':''}>최대 (느림, 가장 작게)</option>
    </select></label>
    <label><input type="checkbox" id="set-hover" ${S.hoverInfo!==false?'checked':''}> 파일 마우스 오버 정보 팝업</label>
    <p class="dim">F5 ${t('copyToOther')} · F6 ${t('moveToOther')} · Tab ${t('switchSet')}</p>
    <div class="modal-btns"><button id="set-close" class="primary">${t('close')}</button></div>`);
  if(!box) return;
  $('#set-layout').onchange = (e)=>setLayout(e.target.value);
  $('#set-theme').onchange = (e)=>{ S.theme=e.target.value; applyTheme(); persistSets(); };
  $('#set-lang').onchange = (e)=>{ S.lang=e.target.value; persistSets(); applyLang(); openSettings(); };
  $('#set-compress').onchange = (e)=>{ S.compressLevel=e.target.value; persistSets(); };
  $('#set-hover').onchange = (e)=>{ S.hoverInfo=e.target.checked; persistSets(); if(!S.hoverInfo && window.hideHoverInfo) hideHoverInfo(); };
  $('#set-close').onclick = ()=>closeDialogPane();
}

function initGlobal(){
  $('#theme-sel').innerHTML = THEMES.map(([v,label])=>`<option value="${v}">${label.split(' / ')[0]}</option>`).join('');
  $('#theme-sel').onchange = (e)=>{ S.theme=e.target.value; applyTheme(); persistSets(); };
  const nwb=$('#new-window-btn'); if(nwb) nwb.onclick=async()=>{ try{ await invoke('open_new_window'); }catch(e){ toast(String(e)); } };
  $('#lang-btn').onclick = ()=>{ S.lang = S.lang==='ko'?'en':'ko'; persistSets(); applyLang(); };
  document.querySelectorAll('[data-layout]').forEach(el=>
    el.onclick = ()=>setLayout(el.dataset.layout));
  addEventListener('resize', ()=>panes.forEach(p=>{
    if(p.visible){ p.applyPaneSize(); p.fitTerm(); } }));
  document.addEventListener('dragend', ()=>{ dragInfo = null; });
  let lastMouseNav = {button:-1, at:0};
  const mouseNav = (ev)=>{
    if(ev.button !== 3 && ev.button !== 4) return;
    // Never steal the buttons from the terminal, inputs or dialogs.
    if(ev.target.closest('input,textarea,select,[contenteditable],.term,#dialog-panel,#viewer-panel,#ctx')) return;
    const setEl = ev.target.closest('.pane-set');
    const pane = setEl ? panes[+setEl.dataset.set] : panes[activeSet];
    if(!pane || !pane.visible) return;
    if(featNonLocal(pane)) return; // feature tab routes its own nav
    ev.preventDefault(); ev.stopPropagation();
    const now = Date.now();
    if(lastMouseNav.button === ev.button && now - lastMouseNav.at < 350) return;
    lastMouseNav = {button:ev.button, at:now};
    setActive(pane.idx);
    if(ev.button === 3) pane.goBack(); else pane.goForward();
  };
  document.addEventListener('mousedown', mouseNav, true);
  document.addEventListener('auxclick', mouseNav, true);
  document.addEventListener('keydown', (ev)=>{
    const pane = panes[activeSet];
    if(!pane) return;
    const ae = document.activeElement;
    const typing = !!ae && (/INPUT|TEXTAREA|SELECT/.test(ae.tagName)
      || ae.isContentEditable || (ae.closest && ae.closest('.term')));
    if(ev.key==='Escape'){
      closeDialogPane(); // settles confirm/prompt as false
      pane.closeViewer(); $('#ctx').classList.add('hidden'); return;
    }
    if(featNonLocal(pane)) return; // feature tab routes its own keys
    if(_dialogResolve) return; // confirm/prompt pending: no local ops behind it
    if(!typing && pane.viewer && ev.key==='ArrowLeft'){ pane.viewer.prev(); return; }
    if(!typing && pane.viewer && ev.key==='ArrowRight'){ pane.viewer.next(); return; }
    if(ev.ctrlKey && ev.key==='`'){ ev.preventDefault();
      pane.termOpen=!pane.termOpen; persistSets(); pane.applyTerm(); return; }
    if(typing) return;
    if(ev.key==='Tab' && visibleCount()>1){
      ev.preventDefault();
      const n = visibleCount();
      setActive((activeSet + (ev.shiftKey ? n-1 : 1)) % n);
      return; }
    pane.handleKey(ev);
  });
  if(window.__TAURI__.webview && window.__TAURI__.webview.getCurrentWebview){
    window.__TAURI__.webview.getCurrentWebview().onDragDropEvent((ev)=>{
      if(ev.payload.type==='drop' && ev.payload.paths.length){
        let pane = panes[activeSet];
        const pos = ev.payload.position;
        const el = pos ? document.elementFromPoint(pos.x, pos.y) : null;
        if(el){
          const setEl = el.closest('.pane-set');
          if(setEl) pane = panes[+setEl.dataset.set];
        }
        if(!pane || featNonLocal(pane)) return; // feature tab routes drops
        if(el && el.closest('.term-wrap')){
          pane.insertPathsToTerminal(ev.payload.paths)
            .catch(err=>toast(String(err)));
          return;
        }
        // Drop onto a list folder or a left-tree folder copies into
        // that folder; anywhere else in the set, into its current folder.
        let destDir = null;
        const sideEl = el && el.closest('[data-side]');
        const rowEl = el && el.closest('[data-path]');
        if(sideEl) destDir = sideEl.dataset.side;
        else if(rowEl && pane.loc().kind==='dir'){
          const entry = pane.entryByPath(rowEl.dataset.path);
          if(entry && entry.is_dir) destDir = entry.path;
        }
        if(!destDir && pane.loc().kind==='dir') destDir = pane.loc().path;
        if(destDir){
          setActive(pane.idx);
          transferPaths(ev.payload.paths, destDir, false, pane, true)
            .catch(err=>toast(String(err)));
        } else toast(t('zipNoTransfer'));
      }
    }).catch(()=>{});
  }
  listen('open-path', (ev)=>{
    const p = String(ev.payload);
    const pane = panes[activeSet];
    if(/\.(zip|jar|war)$/i.test(p)) pane.navigate({kind:'zip', zip:p, inner:''});
    else pane.navigate({kind:'dir', path:p});
  }).catch(()=>{});
  listen('pty-data', (ev)=>{
    const {id, data} = ev.payload;
    const pane = panes.find(p=>p.termId===id);
    if(!pane || !pane.term) return;
    const bytes = Uint8Array.from(atob(data), (c)=>c.charCodeAt(0));
    pane.term.write(bytes);
  }).catch(()=>{});
}

(async function boot(){
  try{
    const saved = await invoke('load_settings');
    if(saved && typeof saved==='object' && !Array.isArray(saved)) S = {...S, ...saved};
  }catch(e){}
  // Sanitize whatever was saved; broken values fall back, valid ones
  // (theme, language, bookmarks, tabs) are kept as they were.
  S.layout = normalizeLayout(S.layout);
  // v19 first run: main screen becomes 2x2 (Bufflo 2026-12-22 14:33),
  // terminals/previews start folded so the four panes keep their height.
  if(S.v19 !== true){ S.layout = '2x2'; S.v19 = true; panesTermOff = true; }
  _seenTwoRowLayout = S.layout==='2x1' || S.layout==='2x2';
  if(!THEMES.some(([v])=>v===S.theme)) S.theme = 'beige';
  if(S.lang!=='ko') S.lang = 'en';
  S.bookmarks = Array.isArray(S.bookmarks)
    ? S.bookmarks.filter(b=>typeof b==='string' && b.trim()) : [];
  homePath = await invoke('home').catch(()=>'/');
  if(typeof homePath!=='string' || !homePath.trim()) homePath = '/';
  placesCache = await invoke('places').catch(()=>[]);
  if(!Array.isArray(placesCache)) placesCache = [];
  drivesCache = await invoke('drives').catch(()=>[]);
  if(!Array.isArray(drivesCache)) drivesCache = [];
  const savedSets = Array.isArray(S.sets) ? S.sets : [];
  panes = [0,1,2,3].map(i=>new Pane(i, document.querySelector(`.pane-set[data-set="${i}"]`),
    savedSets[i] || null));
  if(panesTermOff) panes.forEach(p=>{ p.termOpen = false; p.rightOpen = false; });
  activeSet = Math.max(0, Math.min(visibleCount()-1, S.activeSet|0));
  prevActiveSet = null;
  initGlobal();
  applyTheme();
  // One pane failing to render must never stop the others from loading.
  panes.forEach(p=>{ try{ p.renderTabs(); p.applyRight(); }catch(e){} });
  try{ applyLang(); }catch(e){}
  applyLayout();
  persistSets();
})().catch(err=>{
  try{ toast(String((err && err.message) || err)); }catch(e){}
  if(window.console) console.error(err);
});

// ---- rclone + TreeSize panels (attached from original programs) ----
// (fmtSize is defined once near the top: '—' for 0, KiB/MiB units;
// legacy panels below call that same function.)
function panelHTML(title,body){return `<div class="bigpanel"><div class="bigpanel-head"><b>${title}</b><button class="bp-close">✕ 닫기</button></div>${body}</div>`;}
async function openRclone(){
  const el=showSidePane('rc-panel'); if(!el) return;
  // v16: every rclone input (source, remote, path, mount, bookmark,
  // transfers) is typed and run inside this right side panel only.
  el.innerHTML=panelHTML('☁ rclone — 전송 · 마운트 · 북마크 · 검증',`
  <div class="bp-grid">
   <label>원본 폴더 <input id="rc-src" placeholder="/home/.../폴더"></label>
   <label>북마크 이름 <input id="rc-bm-name" placeholder="비우면 원격+경로"></label>
   <label>원격 <select id="rc-remote"></select></label>
   <label>대상 경로 <input id="rc-path" placeholder="Backup/"></label>
   <label>마운트 위치 <input id="rc-mountpoint" placeholder="~/rclone-mount"></label>
   <label>전송 수 <input id="rc-transfers" type="number" value="2" min="1" max="32"></label>
   <label>검사 수 <input id="rc-checkers" type="number" value="4" min="1" max="32"></label>
  </div>
  <div class="bp-btns">
   <button id="rc-current">현재 폴더를 원본으로</button><button id="rc-dry">사전 테스트</button><button id="rc-copy">실제 복사</button>
   <button id="rc-status">진행 확인</button><button id="rc-stop">중지</button>
   <button id="rc-write">쓰기 권한 확인</button><button id="rc-check">검증·복구 비교</button>
   <button id="rc-lsd">원격 폴더 보기</button><button id="rc-mkdir">원격 폴더 만들기</button>
   <button id="rc-mount">마운트</button><button id="rc-unmount">마운트 해제</button><button id="rc-mounts">마운트 목록</button>
   <button id="rc-bm-save">북마크 저장</button><button id="rc-ver">rclone 버전</button>
  </div>
  <div id="rc-bookmarks"></div><pre id="rc-log" class="bp-log"></pre>`);
  const log=m=>{document.getElementById('rc-log').textContent=capLogText(m);};
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  const val=id=>document.getElementById(id).value.trim();
  try{const remotes=await invoke('rc_remotes');document.getElementById('rc-remote').innerHTML=remotes.map(r=>`<option>${r}</option>`).join('')||'<option value="">원격 없음 — rclone config 필요</option>';}catch(e){log(e);}
  async function bookmarks(){try{const items=await invoke('rc_bookmarks_load');
    document.getElementById('rc-bookmarks').innerHTML=items.map((b,i)=>`<button data-bm="${i}">⭐ ${b.name||b.remote+b.path}</button>`).join(' ');
    el.querySelectorAll('[data-bm]').forEach(btn=>btn.onclick=()=>{const b=items[+btn.dataset.bm];
      document.getElementById('rc-src').value=b.src||'';document.getElementById('rc-path').value=b.path||'';
      const sel=document.getElementById('rc-remote');[...sel.options].forEach(o=>{if(o.value===b.remote)sel.value=b.remote;});});
  }catch(e){}}
  bookmarks();
  const on=(id,fn)=>document.getElementById(id).onclick=async()=>{try{log(await fn());}catch(e){log(e);}};
  on('rc-dry',()=>invoke('rc_upload',{src:val('rc-src'),remote:val('rc-remote'),path:val('rc-path'),dryRun:true,mode:'copy',transfers:+val('rc-transfers')||2,checkers:+val('rc-checkers')||4}));
  on('rc-copy',()=>invoke('rc_upload',{src:val('rc-src'),remote:val('rc-remote'),path:val('rc-path'),dryRun:false,mode:'copy',transfers:+val('rc-transfers')||2,checkers:+val('rc-checkers')||4}));
  on('rc-status',()=>invoke('rc_upload_status'));
  on('rc-stop',()=>invoke('rc_upload_stop'));
  on('rc-write',()=>invoke('rc_test_write',{remote:val('rc-remote'),path:val('rc-path')}));
  on('rc-check',()=>invoke('rc_check',{src:val('rc-src'),remote:val('rc-remote'),path:val('rc-path')}));
  on('rc-lsd',()=>invoke('rc_lsd',{remote:val('rc-remote'),path:val('rc-path')}));
  on('rc-mkdir',()=>invoke('rc_mkdir',{remote:val('rc-remote'),path:val('rc-path')}));
  on('rc-mount',()=>invoke('rc_mount',{remote:val('rc-remote'),path:val('rc-path'),mountpoint:val('rc-mountpoint')}));
  on('rc-unmount',()=>invoke('rc_unmount',{mountpoint:val('rc-mountpoint')}));
  on('rc-mounts',()=>invoke('rc_mounts'));
  on('rc-ver',()=>invoke('rc_version'));
  document.getElementById('rc-bm-save').onclick=async()=>{try{
    const items=await invoke('rc_bookmarks_load');
    items.push({name:val('rc-bm-name')||val('rc-remote')+val('rc-path'),src:val('rc-src'),remote:val('rc-remote'),path:val('rc-path')});
    await invoke('rc_bookmarks_save',{items});bookmarks();log('북마크 저장했어요');
  }catch(e){log(e);}};
}
function tsNode(n,total,depth){
  const pct=total?Math.max(0.5,n.size/total*100):0;
  const kids=(n.children||[]).slice(0,60);
  const indent=Math.min(depth,8)*14;
  return `<div class="ts-node" style="margin-left:${indent}px">
    <div class="ts-row">
      ${kids.length?`<button class="ts-toggle" type="button" title="펼치기/접기">▾</button>`:'<span class="ts-toggle-empty"></span>'}
      <button class="ts-name" type="button" data-ts-path="${esc(n.path||'')}" title="${esc(n.path||n.name)}">${panelIconHTML(n.is_dir?'folder':(n.name.split('.').pop()||'file'),n.is_dir?'📁':'📄')} <span>${esc(n.name)}</span></button>
      <b class="ts-size">${fmtSize(n.size)}</b>
    </div>
    <div class="ts-bar"><i style="width:${pct}%"></i></div>
    ${kids.length?`<div class="ts-kids">${kids.map(c=>tsNode(c,n.size,depth+1)).join('')}</div>`:''}
  </div>`;
}
async function openTreeSize(){
  const el=showSidePane('ts-panel'); if(!el) return;
  // v15: TreeSize lives entirely inside the explorer's right side panel:
  // folder choice, scan and the size tree all happen in this panel.
  el.innerHTML=panelHTML('🌳 TreeSize — 폴더 용량 트리',`
  <div class="ts-controls">
    <label class="ts-path-label">폴더 <input id="ts-path" placeholder="/home/..."></label>
    <div class="bp-btns ts-btns">
      <button id="ts-current" type="button">현재 폴더</button>
      <button id="ts-home" type="button">홈</button>
      <button id="ts-parent" type="button">상위 폴더</button>
      <button id="ts-scan" type="button">스캔</button>
      <button id="ts-rescan" type="button">다시 스캔</button>
    </div>
    <div class="hint">트리에서 폴더 이름을 누르면 그 폴더가 선택되고, ▾로 접고 펼칩니다.</div>
  </div>
  <div id="ts-tree" class="ts-tree">폴더를 고르고 스캔을 누르세요.</div>`);
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  const input=document.getElementById('ts-path');
  const tree=document.getElementById('ts-tree');
  const currentPath=()=>{ try{ return panes[activeSet].curDir(); }catch(e){ return ''; } };
  input.value=currentPath();
  if(!input.value){ try{ input.value=await invoke('home'); }catch(e){} }
  const scan=async()=>{
    const path=input.value.trim();
    if(!path){ tree.textContent='폴더 경로를 입력하세요.'; return; }
    tree.textContent='스캔 중…';
    try{
      const n=await invoke('treesize_scan',{path});
      tree.innerHTML=`<div class="ts-root">${panelIconHTML('folder','📁')} <b title="${esc(n.path)}">${esc(n.path)} — ${fmtSize(n.size)}</b></div>`
        +(n.children||[]).map(c=>tsNode(c,n.size,0)).join('');
      hydratePanelIcons(tree);
    }catch(e){ tree.textContent=String(e); }
  };
  document.getElementById('ts-current').onclick=()=>{ input.value=currentPath(); scan(); };
  document.getElementById('ts-home').onclick=async()=>{ try{ input.value=await invoke('home'); }catch(e){} scan(); };
  document.getElementById('ts-parent').onclick=()=>{ const v=input.value.trim(); if(v && v!=='/') input.value=parentOf(v); scan(); };
  document.getElementById('ts-scan').onclick=scan;
  document.getElementById('ts-rescan').onclick=scan;
  input.addEventListener('keydown',e=>{ if(e.key==='Enter') scan(); });
  tree.addEventListener('click',e=>{
    const toggle=e.target.closest('.ts-toggle');
    if(toggle){
      const kids=toggle.closest('.ts-node').querySelector(':scope > .ts-kids');
      if(kids){ kids.classList.toggle('hidden'); toggle.textContent=kids.classList.contains('hidden')?'▸':'▾'; }
      return;
    }
    const name=e.target.closest('[data-ts-path]');
    if(name && name.dataset.tsPath) input.value=name.dataset.tsPath;
  });
}
document.getElementById('rc-btn').onclick=openRclone;
document.getElementById('ts-btn').onclick=openTreeSize;

// ---- dock (original BuffloBox cdock: ~/.config/cdock/config.json shared) ----
let dockView=null, dockApps=null;
const iconCache=new Map();
function panelIconHTML(name,fallback,cls){
  const key=String(name||'file');
  if(!iconCache.has(key)) iconCache.set(key, invoke('panel_icon',{name:key}).catch(()=>null));
  return `<span class="panel-icon ${cls||''}" data-panel-icon="${esc(key)}">${fallback||'📄'}</span>`;
}
function hydratePanelIcons(root){
  (root||document).querySelectorAll('[data-panel-icon]').forEach(async el=>{
    const key=el.dataset.panelIcon;
    if(!iconCache.has(key)) iconCache.set(key, invoke('panel_icon',{name:key}).catch(()=>null));
    const src=await iconCache.get(key);
    if(src && el.isConnected) el.innerHTML=`<img src="${src}" alt="">`;
  });
}
function dockLetter(name){
  const ch=(String(name||'?').trim()[0]||'?').toUpperCase();
  return `<div class="dock-letter">${esc(ch)}</div>`;
}
function dockIconHTML(it){
  return it.icon ? `<img src="${it.icon}" alt="">` : dockLetter(it.name);
}
async function dockBarRender(){
  // v17: no separate dock-bar section beside/below; dock is inside the panel only.
  return;
  try{ dockView=await invoke('dock_get_view'); }catch(e){ return; }
  const bar=document.getElementById('dock-bar'); if(!bar) return;
  const items=[...(dockView.items||[])].sort((a,b)=>a.slot-b.slot);
  bar.style.gridTemplateColumns=`repeat(${Math.max(1,Math.min(items.length||1,dockView.cols||10))}, ${Math.min(dockView.cell||72,72)}px)`;
  bar.innerHTML=items.map(it=>
    `<button class="dock-item" data-dock-slot="${it.slot}" title="${esc(it.name+'\n'+it.target)}">${dockIconHTML(it)}${dockView.show_names?`<span>${esc(it.name)}</span>`:''}</button>`).join('')
    ||'<span class="dock-empty">Dock 비어 있음 — 🚀 Dock 눌러 앱 추가</span>';
  bar.querySelectorAll('[data-dock-slot]').forEach(b=>b.onclick=async()=>{
    try{ await invoke('dock_launch',{slot:+b.dataset.dockSlot}); }
    catch(e){ alert('실행 실패: '+e); }
  });
}
async function loadDock(){
  const status=document.getElementById('dock-status');
  try{
    dockView=await invoke('dock_get_view');
    renderDockGrid();
    dockBarRender();
  }catch(e){ if(status) status.textContent='독 불러오기 실패: '+e; }
}
function renderDockGrid(){
  const box=document.getElementById('dock-grid-box'); if(!box||!dockView) return;
  const q=(document.getElementById('dock-search')?.value||'').trim().toLowerCase();
  document.getElementById('dock-counts').textContent=dockView.items.length+'개 · '+dockView.cols+'×'+dockView.rows;
  document.getElementById('dock-show-names').checked=!!dockView.show_names;
  document.getElementById('dock-cell').value=dockView.cell;
  const gridInput=document.getElementById('dock-grid');
  if(document.activeElement!==gridInput) gridInput.value=dockView.cols+'*'+dockView.rows;
  const bySlot=new Map(dockView.items.map(i=>[i.slot,i]));
  const cell=dockView.cell;
  let html=`<div class="dock-grid" style="grid-template-columns:repeat(${dockView.cols},${cell}px)">`;
  for(let slot=0;slot<dockView.cols*dockView.rows;slot++){
    const it=bySlot.get(slot);
    if(!it){
      html+=`<div class="dock-cell empty" data-dock-slot="${slot}" style="width:${cell}px;height:${cell}px" title="빈 칸: 우클릭으로 등록"></div>`;
      continue;
    }
    const match=!q||it.name.toLowerCase().includes(q)||it.file.toLowerCase().includes(q)||it.target.toLowerCase().includes(q);
    html+=`<div class="dock-cell filled" draggable="true" data-dock-slot="${slot}" style="width:${cell}px;height:${cell}px${match?'':';opacity:.25'}" title="${esc(it.name+'\n'+it.target)}">${dockIconHTML(it)}${dockView.show_names?`<div class="dock-name">${esc(it.name)}</div>`:''}</div>`;
  }
  box.innerHTML=html+'</div>';
  box.querySelectorAll('[data-dock-slot]').forEach(el=>{
    const slot=+el.dataset.dockSlot, it=bySlot.get(slot);
    el.onclick=async()=>{ if(!it) return;
      try{ await invoke('dock_launch',{slot}); }catch(e){ alert('실행 실패: '+e); } };
    el.oncontextmenu=e=>{ e.preventDefault(); e.stopPropagation(); dockCellMenu(e.clientX,e.clientY,slot,it); };
    el.ondragstart=e=>{ if(!it){ e.preventDefault(); return; }
      e.dataTransfer.setData('text/x-dock-slot',String(slot));
      e.dataTransfer.effectAllowed='move'; el.classList.add('dragging'); };
    el.ondragend=()=>el.classList.remove('dragging');
    el.ondragover=e=>{ e.preventDefault(); el.classList.add('drop-target'); };
    el.ondragleave=()=>el.classList.remove('drop-target');
    el.ondrop=async e=>{
      e.preventDefault(); e.stopPropagation(); el.classList.remove('drop-target');
      const from=e.dataTransfer.getData('text/x-dock-slot');
      if(from!==''&&+from!==slot){
        try{ await invoke('dock_swap',{from:+from,to:slot}); await loadDock(); }
        catch(err){ alert('자리 이동 실패: '+err); }
        return;
      }
      const paths=dockDropPaths(e);
      if(paths.length) await dockAddPaths(paths,slot);
    };
  });
}
function dockDropPaths(e){
  const uri=e.dataTransfer.getData('text/uri-list')||'';
  const paths=uri.split(/\r?\n/).map(l=>l.trim()).filter(l=>l&&!l.startsWith('#'))
    .map(l=>{ try{ return decodeURIComponent(new URL(l).pathname); }catch(err){ return l; } });
  if(paths.length) return paths;
  const text=(e.dataTransfer.getData('text/plain')||'').trim();
  return text.startsWith('/')?[text]:[];
}
async function dockAddPaths(paths,slot){
  try{
    await invoke('dock_add_paths',{paths,slot:slot===undefined?null:slot});
    await loadDock();
  }catch(e){ alert('독 추가 실패: '+e); }
}
function dockCellMenu(x,y,slot,it){
  const menu=document.getElementById('ctx');
  const items=[];
  if(it){
    items.push(['▶ 실행',async()=>{ try{ await invoke('dock_launch',{slot}); }catch(e){ alert('실행 실패: '+e); } }]);
    items.push(['✏ 이름 변경…',()=>promptModal('독 표시 이름',it.name,async name=>{
      if(!name.trim()) return;
      try{ await invoke('dock_rename',{slot,name:name.trim()}); await loadDock(); }
      catch(e){ alert('이름 변경 실패: '+e); } })]);
    items.push(['🖼 아이콘 지정…',()=>promptModal('아이콘 이미지 경로 또는 테마 아이콘 이름 (비우면 기본 아이콘)','',async icon=>{
      try{ await invoke('dock_set_icon',{slot,icon:icon.trim()}); await loadDock(); }
      catch(e){ alert('아이콘 지정 실패: '+e); } })]);
    items.push(['독에서 제거',async()=>{
      if(!confirm(`'${it.name}' 을(를) 독에서 제거할까요? 파일 자체는 지워지지 않아요.`)) return;
      try{ await invoke('dock_remove',{slot}); await loadDock(); }
      catch(e){ alert('제거 실패: '+e); } }]);
  }else{
    items.push(['이 칸에 등록…',()=>promptModal('앱 이름, 명령어, 또는 파일·폴더·.desktop 경로','',async input=>{
      if(!input.trim()) return;
      try{ await invoke('dock_add_input',{input:input.trim(),name:'',slot}); await loadDock(); }
      catch(e){ alert('등록 실패: '+e); } })]);
  }
  menu.innerHTML=items.map((it2,i)=>`<button class="ctx-item" data-ctx="${i}">${esc(it2[0])}</button>`).join('');
  menu.style.left=Math.min(x,innerWidth-230)+'px';
  menu.style.top=Math.min(y,innerHeight-40-items.length*32)+'px';
  menu.classList.remove('hidden');
  menu.querySelectorAll('[data-ctx]').forEach(b=>b.onclick=()=>{
    menu.classList.add('hidden'); menu.innerHTML='';
    items[+b.dataset.ctx][1]();
  });
}
document.addEventListener('click',e=>{
  const menu=document.getElementById('ctx');
  if(menu&&!menu.classList.contains('hidden')&&!e.target.closest('#ctx')){
    menu.classList.add('hidden'); menu.innerHTML='';
  }
});
async function dockImport(cmd,label){
  const status=document.getElementById('dock-status');
  status.textContent=label+' 중…';
  try{
    const msg=await invoke(cmd);
    status.textContent=label+' 완료: '+msg;
    dockApps=null;
    await loadDock();
  }catch(e){ status.textContent=label+' 실패: '+e; }
}
async function loadDockApps(){
  const list=document.getElementById('dock-app-list');
  list.innerHTML='<p class="hint">설치된 앱을 불러오는 중…</p>';
  try{
    dockApps=await invoke('dock_list_apps');
    const groups=[...new Set(dockApps.map(a=>a.group))];
    document.getElementById('dock-app-group').innerHTML='<option value="">전체 분류</option>'+
      groups.map(g=>`<option value="${esc(g)}">${esc(g)}</option>`).join('');
    renderDockApps();
  }catch(e){ list.innerHTML='<p class="hint">앱 목록 불러오기 실패: '+esc(String(e))+'</p>'; }
}
function renderDockApps(){
  if(!dockApps) return;
  const q=document.getElementById('dock-app-search').value.trim().toLowerCase();
  const group=document.getElementById('dock-app-group').value;
  const rows=dockApps.filter(a=>(!group||a.group===group)&&
    (!q||a.name.toLowerCase().includes(q)||a.path.toLowerCase().includes(q)));
  document.getElementById('dock-app-counts').textContent=rows.length+'개 / 전체 '+dockApps.length+'개';
  const list=document.getElementById('dock-app-list');
  list.innerHTML=rows.slice(0,400).map(a=>
    `<div class="dock-app-row" data-dock-app="${esc(a.path)}" title="클릭: 바로 실행 · ${esc(a.path)}">${dockLetter(a.name)}<span class="grow"><b>${esc(a.name)}</b> <span class="hint">${esc(a.group)}${a.favorite?' · 즐겨찾기':''}${a.added?' · 등록됨':''}</span></span><button class="small" data-dock-app-add="${esc(a.path)}" title="독에 등록">＋ 독에 추가</button></div>`).join('')
    ||'<p class="hint">조건에 맞는 앱이 없어요.</p>';
  list.querySelectorAll('[data-dock-app]').forEach(row=>{
    row.onclick=async()=>{
      try{ await invoke('dock_launch_app',{path:row.dataset.dockApp}); }
      catch(e){ alert('실행 실패: '+e); }
    };
    invoke('dock_app_icon',{path:row.dataset.dockApp}).then(src=>{
      if(!src||!row.isConnected) return;
      const letter=row.querySelector('.dock-letter');
      if(letter) letter.outerHTML=`<img src="${src}" alt="">`;
    }).catch(()=>{});
  });
  list.querySelectorAll('[data-dock-app-add]').forEach(b=>{
    b.onclick=async e=>{
      e.stopPropagation();
      await dockAddPaths([b.dataset.dockAppAdd],null);
      dockApps=null; loadDockApps();
    };
  });
}
async function openDock(){
  const el=showSidePane('dock-panel'); if(!el) return;
  el.innerHTML=panelHTML('🚀 Dock — 아이콘 독 (cdock)',`
  <h3>아이콘 독 <span id="dock-counts" class="hint"></span></h3>
  <div class="bp-grid">
   <label>독 안에서 검색 <input id="dock-search" placeholder="이름·경로"></label>
   <label>칸 크기(px) <input id="dock-cell" type="number" min="40" max="160" step="4" value="72"></label>
   <label>격자 (예: 8*6) <input id="dock-grid" placeholder="8*6"></label>
  </div>
  <div class="bp-btns">
   <button id="dock-refresh">↻ 새로고침</button>
   <label class="dock-check"><input id="dock-show-names" type="checkbox" checked> 이름 표시</label>
   <button id="dock-grid-apply">격자 적용</button>
  </div>
  <p id="dock-status" class="hint">클릭하면 실행, 드래그하면 자리 이동, 우클릭하면 메뉴예요. 파일·폴더를 여기로 끌어다 놓아도 등록돼요. 설정은 기존 cdock과 같은 ~/.config/cdock/config.json을 공유해요.</p>
  <div id="dock-grid-box" class="dock-grid-box"><p class="hint">아직 불러오지 않았어요.</p></div>
  <h3>등록하기</h3>
  <div class="bp-grid">
   <label>앱 이름·명령어·경로 <input id="dock-add-input" placeholder="firefox, 명령어, 또는 파일·폴더·.desktop 경로"></label>
   <label>표시 이름 (선택) <input id="dock-add-name" placeholder="표시 이름"></label>
  </div>
  <div class="bp-btns"><button id="dock-add-btn">독에 추가</button></div>
  <div id="dock-hits"></div>
  <div class="bp-btns">
   <button id="dock-apps-btn">설치된 앱 목록</button>
   <button id="dock-import-fav">즐겨찾기 가져오기</button>
   <button id="dock-import-all">설치된 앱 모두 등록</button>
   <button id="dock-auto-icons">아이콘 자동 찾기</button>
  </div>
  <div class="bp-grid">
   <label>설치된 앱 검색 <input id="dock-app-search" placeholder="앱 이름"></label>
   <label>분류 <select id="dock-app-group"><option value="">전체 분류</option></select></label>
  </div>
  <p><span id="dock-app-counts" class="hint"></span></p>
  <div id="dock-app-list" class="dock-app-list"><p class="hint">“설치된 앱 목록”을 누르면 여기에 나와요. 행을 클릭하면 바로 실행, ＋를 누르면 독에 등록돼요.</p></div>`);
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  document.getElementById('dock-refresh').onclick=loadDock;
  document.getElementById('dock-search').oninput=renderDockGrid;
  document.getElementById('dock-show-names').onchange=async e=>{
    try{ await invoke('dock_set_show_names',{on:e.target.checked}); await loadDock(); }
    catch(err){ alert('설정 실패: '+err); } };
  document.getElementById('dock-cell').onchange=async e=>{
    try{ await invoke('dock_set_cell',{px:+e.target.value}); await loadDock(); }
    catch(err){ alert('칸 크기 변경 실패: '+err); await loadDock(); } };
  document.getElementById('dock-grid-apply').onclick=async()=>{
    try{ await invoke('dock_set_grid',{size:document.getElementById('dock-grid').value.trim()}); await loadDock(); }
    catch(err){ alert('격자 변경 실패: '+err); } };
  const addFromInput=async()=>{
    const input=document.getElementById('dock-add-input').value.trim();
    if(!input){ alert('앱 이름, 명령어, 또는 경로를 입력해주세요.'); return; }
    try{
      await invoke('dock_add_input',{input,name:document.getElementById('dock-add-name').value.trim(),slot:null});
      document.getElementById('dock-add-input').value='';
      document.getElementById('dock-add-name').value='';
      document.getElementById('dock-hits').innerHTML='';
      await loadDock();
    }catch(err){ alert('독 추가 실패: '+err); }
  };
  document.getElementById('dock-add-btn').onclick=addFromInput;
  let hitTimer=null;
  const addInput=document.getElementById('dock-add-input');
  addInput.onkeydown=e=>{ if(e.key==='Enter') addFromInput(); };
  addInput.oninput=()=>{
    clearTimeout(hitTimer);
    const q=addInput.value.trim();
    if(!q||q.includes('/')){ document.getElementById('dock-hits').innerHTML=''; return; }
    hitTimer=setTimeout(async()=>{
      let hits=[];
      try{ hits=await invoke('dock_search_programs',{query:q}); }catch(e){ hits=[]; }
      const box=document.getElementById('dock-hits');
      box.innerHTML=hits.map((h,i)=>`<button class="dock-hit" data-dock-hit="${i}"><span>${h.app?'🖥':'⌨'}</span><span class="grow">${esc(h.name)}</span><span class="hint">${esc(h.target)}</span></button>`).join('');
      box.querySelectorAll('[data-dock-hit]').forEach(b=>b.onclick=async()=>{
        const h=hits[+b.dataset.dockHit];
        try{
          if(h.app) await invoke('dock_add_paths',{paths:[h.target],slot:null});
          else await invoke('dock_add_input',{input:h.target,name:'',slot:null});
          addInput.value=''; box.innerHTML='';
          await loadDock();
        }catch(err){ alert('독 추가 실패: '+err); }
      });
    },250);
  };
  document.getElementById('dock-apps-btn').onclick=loadDockApps;
  document.getElementById('dock-app-search').oninput=renderDockApps;
  document.getElementById('dock-app-group').onchange=renderDockApps;
  document.getElementById('dock-import-fav').onclick=()=>dockImport('dock_import_favorites','즐겨찾기 가져오기');
  document.getElementById('dock-import-all').onclick=()=>{
    if(!confirm('설치된 앱을 모두 독에 등록할까요? 칸이 모자라면 격자가 커지고, 직전 설정은 config.json.bak로 백업돼요.')) return;
    dockImport('dock_import_all_apps','설치된 앱 모두 등록');
  };
  document.getElementById('dock-auto-icons').onclick=()=>dockImport('dock_auto_icons','아이콘 자동 찾기');
  const gridBox=document.getElementById('dock-grid-box');
  gridBox.ondragover=e=>e.preventDefault();
  gridBox.ondrop=async e=>{
    const paths=dockDropPaths(e);
    if(paths.length&&!e.dataTransfer.getData('text/x-dock-slot')){ e.preventDefault(); await dockAddPaths(paths,null); }
  };
  await loadDock();
}
document.getElementById('dock-btn').onclick=openDock;
dockBarRender();
try{
  listen('tauri://drag-drop',ev=>{
    const pane=document.getElementById('dock-panel');
    if(!pane||pane.classList.contains('hidden')) return;
    const paths=(ev.payload&&ev.payload.paths)||[];
    if(paths.length) dockAddPaths(paths,null);
  });
}catch(e){}

// ---- backup/restore + network drive panels ----
async function openBackup(){
  const el=showSidePane('bk-panel'); if(!el) return;
  el.innerHTML=panelHTML('💾 백업 · 복원',`
  <div class="bp-grid">
   <label>원본 폴더 <input id="bk-src" placeholder="/home/.../폴더"></label>
   <label>백업 저장 폴더 <input id="bk-dest" placeholder="~/백업"></label>
   <label>복원 대상 폴더 <input id="bk-target" placeholder="/home/.../폴더"></label>
  </div>
  <div class="bp-btns"><button id="bk-create">백업하기</button><button id="bk-list">백업 목록</button></div>
  <div id="bk-items"></div><pre id="bk-log" class="bp-log"></pre>`);
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  const log=m=>{document.getElementById('bk-log').textContent=capLogText(m);};
  const val=id=>document.getElementById(id).value.trim();
  try{document.getElementById('bk-src').value=await invoke('home');}catch(e){}
  document.getElementById('bk-create').onclick=async()=>{log('백업 중…');
    try{log(await invoke('backup_create',{src:val('bk-src'),destDir:val('bk-dest')}));}catch(e){log(e);}};
  document.getElementById('bk-list').onclick=async()=>{
    try{const items=await invoke('backup_list',{destDir:val('bk-dest')});
      document.getElementById('bk-items').innerHTML=items.map((b,i)=>`<div>${b.name} <button data-restore="${i}">복원</button></div>`).join('')||'백업 없음';
      el.querySelectorAll('[data-restore]').forEach(btn=>btn.onclick=async()=>{
        const b=items[+btn.dataset.restore];
        if(!confirm(b.name+' 을(를) '+val('bk-target')+' 로 복원할까요? 복원 전 현재 상태는 안전백업됩니다.'))return;
        log('복원 중…');
        try{log(await invoke('backup_restore',{backupPath:b.path,targetDir:val('bk-target')}));}catch(e){log(e);}
      });
    }catch(e){log(e);}};
}
async function openNet(){
  const el=showSidePane('net-panel'); if(!el) return;
  el.innerHTML=panelHTML('🌐 네트워크 드라이브 연결 (SMB · NFS · SFTP)',`
  <div class="bp-grid">
   <label>북마크 이름 <input id="net-name" placeholder="집 NAS"></label>
   <label>주소 <input id="net-url" placeholder="smb://192.168.0.10/공유 또는 nfs://192.168.0.10/경로"></label>
  </div>
  <div class="bp-btns"><button id="net-connect">연결</button><button id="net-save">⭐ 북마크 저장</button><button id="net-refresh">연결된 드라이브 새로고침</button></div>
  <div class="side-head">⭐ 네트워크 북마크</div>
  <div id="net-saved"></div><div id="net-items"></div><pre id="net-log" class="bp-log"></pre>`);
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  const log=m=>{document.getElementById('net-log').textContent=capLogText(m);};
  const val=id=>document.getElementById(id).value.trim();
  let netEdit=-1;
  async function saved(){try{const items=await invoke('conn_bookmarks_load',{kind:'net'});
    document.getElementById('net-saved').innerHTML=(items||[]).map((b,i)=>`<div class="panel-row">${panelIconHTML('network','🌐')} <span><b>${esc(b.name||b.url)}</b> <small>${esc(b.url||'')}</small></span> <button data-netgo="${i}">연결</button><button data-netedit="${i}">수정</button><button data-netdel="${i}">삭제</button></div>`).join('')||'저장된 북마크 없음'; hydratePanelIcons(document.getElementById('net-saved'));
    el.querySelectorAll('[data-netgo]').forEach(btn=>btn.onclick=()=>{const b=items[+btn.dataset.netgo];
      document.getElementById('net-name').value=b.name||''; document.getElementById('net-url').value=b.url||'';
      document.getElementById('net-connect').click();});
    el.querySelectorAll('[data-netedit]').forEach(btn=>btn.onclick=()=>{const b=items[+btn.dataset.netedit]; netEdit=+btn.dataset.netedit;
      document.getElementById('net-name').value=b.name||''; document.getElementById('net-url').value=b.url||'';
      log('북마크 수정 중: 이름·주소를 고치고 ⭐ 북마크 저장을 누르세요');});
    el.querySelectorAll('[data-netdel]').forEach(btn=>btn.onclick=async()=>{const b=items[+btn.dataset.netdel];
      if(!confirm('북마크 삭제: '+(b.name||b.url)))return;
      items.splice(+btn.dataset.netdel,1); netEdit=-1;
      try{await invoke('conn_bookmarks_save',{kind:'net',items}); saved(); log('북마크 삭제했어요');}catch(e){log(e);}});
  }catch(e){log(e);}}
  async function refresh(){try{const items=await invoke('net_mounts');
    document.getElementById('net-items').innerHTML=items.map((m,i)=>`<div class="panel-row">${panelIconHTML('network','🌐')} <span>${esc(m.fstype)} · ${esc(m.source)} → ${esc(m.mountpoint)}</span> <button data-un="${i}">연결 해제</button></div>`).join('')||'연결된 네트워크 드라이브 없음'; hydratePanelIcons(document.getElementById('net-items'));
    el.querySelectorAll('[data-un]').forEach(b=>b.onclick=async()=>{try{log(await invoke('net_disconnect',{mountpoint:items[+b.dataset.un].mountpoint}));refresh();}catch(e){log(e);}});
  }catch(e){log(e);}}
  saved(); refresh();
  document.getElementById('net-connect').onclick=async()=>{log('연결 중…');
    try{log(await invoke('net_connect',{url:val('net-url')}));refresh();}catch(e){log(e);}};
  document.getElementById('net-save').onclick=async()=>{try{
    if(!val('net-url')){log('주소를 입력하세요');return;}
    const items=await invoke('conn_bookmarks_load',{kind:'net'});
    const bm={name:val('net-name')||val('net-url'),url:val('net-url')};
    if(netEdit>=0&&netEdit<items.length){items[netEdit]=bm; netEdit=-1;}else items.push(bm);
    await invoke('conn_bookmarks_save',{kind:'net',items}); saved(); log('북마크 저장했어요: '+bm.name);}catch(e){log(e);}};
  document.getElementById('net-refresh').onclick=refresh;
}
document.getElementById('bk-btn').onclick=openBackup;
document.getElementById('net-btn').onclick=openNet;
// ---- FTP + SSH panels (password saved in bookmark, Bufflo 2026-12-22) ----
function remotePanel(kind){
  const isFtp=kind==='ftp';
  const el=showSidePane(kind+'-panel'); if(!el) return;
  el.innerHTML=panelHTML(isFtp?'📡 FTP 접속':'🔑 SSH 접속',`
  <div class="bp-grid">
   <label>북마크 이름 <input id="${kind}-name" placeholder="${isFtp?'집 FTP':'폰 서버'}"></label>
   <label>주소 <input id="${kind}-host" placeholder="192.168.0.10"></label>
   <label>포트 <input id="${kind}-port" type="number" value="${isFtp?21:22}"></label>
   <label>계정 <input id="${kind}-user" placeholder="${isFtp?'anonymous':''}"></label>
   <label>비밀번호 (북마크에 저장) <input id="${kind}-pw" type="password"></label>
   <label>원격 폴더 <input id="${kind}-path" value="${isFtp?'/':'~'}"></label>
   <label>내 폴더 (다운로드 받을 곳) <input id="${kind}-local" placeholder="~/다운로드"></label>
   <label>올릴 파일 (여러 개는 한 줄에 하나씩) <textarea id="${kind}-file" rows="3" placeholder="/home/.../파일1&#10;/home/.../파일2"></textarea></label>
   <label>동시 접속 수 (멀티 커넥션) <select id="${kind}-conc">${[1,2,4,8,12,16].map(n=>`<option value="${n}"${n===8?' selected':''}>동시 ${n}개</option>`).join('')}</select></label>
  </div>
  <div class="bp-btns">${isFtp?'':'<button id="ssh-test">접속 테스트</button>'}<button id="${kind}-list">원격 목록</button><button id="${kind}-dl-many">선택 다운로드 (병렬)</button><button id="${kind}-up">업로드 (병렬)</button><button id="${kind}-bm-save">⭐ 북마크 저장</button></div>
  <div class="side-head">⭐ ${isFtp?'FTP':'SSH'} 북마크 (비밀번호 저장됨)</div>
  <div id="${kind}-bookmarks"></div>
  <div id="${kind}-items"></div><pre id="${kind}-log" class="bp-log"></pre>`);
  el.querySelector('.bp-close').onclick=()=>closePanel(el);
  const log=m=>{document.getElementById(kind+'-log').textContent=capLogText(m);};
  const val=id=>document.getElementById(id).value.trim();
  const conn=()=>({host:val(kind+'-host'),port:+val(kind+'-port')||0,user:val(kind+'-user'),password:document.getElementById(kind+'-pw').value});
  let bmEdit=-1;
  const fillBm=b=>{document.getElementById(kind+'-name').value=b.name||'';
    document.getElementById(kind+'-host').value=b.host||'';
    document.getElementById(kind+'-port').value=b.port||(isFtp?21:22);
    document.getElementById(kind+'-user').value=b.user||'';
    document.getElementById(kind+'-path').value=b.path||(isFtp?'/':'~');
    document.getElementById(kind+'-pw').value=b.password||'';};
  async function bookmarks(){try{const items=await invoke('conn_bookmarks_load',{kind});
    document.getElementById(kind+'-bookmarks').innerHTML=(items||[]).map((b,i)=>`<div class="panel-row">${panelIconHTML('network',isFtp?'📡':'🔑')} <span><b>${esc(b.name||b.host)}</b> <small>${esc(b.user?b.user+'@':'')}${esc(b.host||'')}:${esc(b.port||'')} ${esc(b.path||'')}</small></span> <button data-bmgo="${i}">접속</button><button data-bmedit="${i}">수정</button><button data-bmdel="${i}">삭제</button></div>`).join('')||'저장된 북마크 없음'; hydratePanelIcons(document.getElementById(kind+'-bookmarks'));
    el.querySelectorAll('[data-bmgo]').forEach(btn=>btn.onclick=()=>{fillBm(items[+btn.dataset.bmgo]);
      document.getElementById(kind+'-list').click();});
    el.querySelectorAll('[data-bmedit]').forEach(btn=>btn.onclick=()=>{bmEdit=+btn.dataset.bmedit; fillBm(items[bmEdit]);
      log('북마크 수정 중: 고치고 ⭐ 북마크 저장을 누르세요');});
    el.querySelectorAll('[data-bmdel]').forEach(btn=>btn.onclick=async()=>{const b=items[+btn.dataset.bmdel];
      if(!confirm('북마크 삭제: '+(b.name||b.host)))return;
      items.splice(+btn.dataset.bmdel,1); bmEdit=-1;
      try{await invoke('conn_bookmarks_save',{kind,items}); bookmarks(); log('북마크 삭제했어요');}catch(e){log(e);}});
  }catch(e){log(e);}}
  bookmarks();
  document.getElementById(kind+'-bm-save').onclick=async()=>{try{
    if(!val(kind+'-host')){log('주소를 입력하세요');return;}
    const items=await invoke('conn_bookmarks_load',{kind});
    const bm={name:val(kind+'-name')||val(kind+'-host'),host:val(kind+'-host'),
      port:+val(kind+'-port')||(isFtp?21:22),user:val(kind+'-user'),path:val(kind+'-path'),password:document.getElementById(kind+'-pw').value};
    if(bmEdit>=0&&bmEdit<items.length){items[bmEdit]=bm; bmEdit=-1;}else items.push(bm);
    await invoke('conn_bookmarks_save',{kind,items}); bookmarks();
    log('북마크 저장했어요: '+bm.name+' (비밀번호도 저장했어요)');}catch(e){log(e);}};
  if(!isFtp)document.getElementById('ssh-test').onclick=async()=>{log('접속 중…');
    try{log(await invoke('ssh_test',conn()));}catch(e){log(e);}};
  let remoteItems=[];
  document.getElementById(kind+'-dl-many').onclick=async()=>{
    const cur=val(kind+'-path').replace(/\/$/,'');
    const remotePaths=[...el.querySelectorAll('[data-sel]:checked')].map(c=>{
      const b=remoteItems[+c.dataset.sel];
      return (cur==='~'?'~/':cur+'/')+b.name;
    });
    if(!remotePaths.length){ log('다운로드할 파일을 체크하세요'); return; }
    const concurrency=+val(kind+'-conc')||8;
    log(`동시 ${concurrency}개로 ${remotePaths.length}개 다운로드 중…`);
    try{log(await invoke(kind+'_download_many',{...conn(),remotePaths,localDir:val(kind+'-local')||'~/다운로드',concurrency}));}catch(e){log(e);}};
  document.getElementById(kind+'-list').onclick=async()=>{log('목록 가져오는 중…');
    try{const items=await invoke(kind+'_list',{...conn(),path:val(kind+'-path')}); remoteItems=items;
      document.getElementById(kind+'-items').innerHTML=items.map((b,i)=>`<div class="panel-row">${b.is_dir?'':`<input type="checkbox" data-sel="${i}">`}${panelIconHTML(b.is_dir?'folder':(b.name.split('.').pop()||'file'),b.is_dir?'📁':'📄')} <span>${esc(b.name)} <small>${esc(b.size)}</small></span> ${b.is_dir?`<button data-open="${i}">열기</button>`:`<button data-dl="${i}">다운로드</button>`}</div>`).join('')||'비어 있음'; hydratePanelIcons(document.getElementById(kind+'-items'));
      log(items.length+'개');
      el.querySelectorAll('[data-open]').forEach(btn=>btn.onclick=()=>{
        const b=items[+btn.dataset.open]; const cur=val(kind+'-path').replace(/\/$/,'');
        document.getElementById(kind+'-path').value=(cur==='~'?'~/':cur+'/')+b.name;
        document.getElementById(kind+'-list').click();});
      el.querySelectorAll('[data-dl]').forEach(btn=>btn.onclick=async()=>{
        const b=items[+btn.dataset.dl]; const cur=val(kind+'-path').replace(/\/$/,'');
        log('다운로드 중…');
        try{log(await invoke(kind+'_download',{...conn(),remotePath:(cur==='~'?'~/':cur+'/')+b.name,localDir:val(kind+'-local')||'~/다운로드'}));}catch(e){log(e);}});
    }catch(e){log(e);}};
  document.getElementById(kind+'-up').onclick=async()=>{
    const localPaths=val(kind+'-file').split(/\r?\n/).map(x=>x.trim()).filter(Boolean);
    if(!localPaths.length){ log('올릴 파일 경로를 입력하세요'); return; }
    const concurrency=+val(kind+'-conc')||8;
    log(`동시 ${concurrency}개로 ${localPaths.length}개 업로드 중…`);
    try{log(await invoke(kind+'_upload_many',{...conn(),localPaths,remoteDir:val(kind+'-path'),concurrency}));}catch(e){log(e);}};
}
document.getElementById('ftp-btn').onclick=()=>remotePanel('ftp');
document.getElementById('ssh-btn').onclick=()=>remotePanel('ssh');

// v10/v11: own memory usage in version corner (backend RSS, 15s, visible only)
async function updateMemory(){
  const el=document.getElementById('version'); if(!el || document.hidden) return;
  try{ const mb=await invoke('memory_usage');
    el.textContent='omaexplorer-v31 · v'+APP_VERSION+' · 메모리 '+mb+'MB';
  }catch(e){}
}
updateMemory(); setInterval(updateMemory, 15000);
document.addEventListener('visibilitychange', updateMemory);
