'use strict';
/* OMA-Explorer v23: BuildTest as the 8th pane-tab feature.
   Core logic is buildtest-core (same as BuffloALL v10 module /
   BuffloBuildTest v11): detect only by default, per-file Run button,
   auto-run only for kinds/rules Bufflo enabled, first-scan summary
   one line, child env cleaned (no AppImage WebKit leak).
   Settings live in the right panel; list/log live in the pane tab.
   BuildTest settings file is shared (~/.local/share/bufflobuildtest/
   settings.json) so existing shortcuts/source bookmarks carry over. */
const BT_LOG_MAX = 150000;
let btSettings = null, btPending = [], btDetected = [], btLogText = '';
let btQueue = Promise.resolve(), btRunning = null, btWatchTimer = null;
let btWatchInFlight = false;
let btMainDeploy = null; // {cwd,label} after a successful beta deploy
const btJobWaiters = new Map();

function btTabs(){
  const out = [];
  panes.forEach(p=>(p.featTabs||[]).forEach(t=>{ if(t.kind==='buildtest') out.push([p,t]); }));
  return out;
}
let btLogTimer = null;
function btLog(msg){
  btLogText += (btLogText ? '\n' : '') + String(msg);
  if(btLogText.length > BT_LOG_MAX){
    const cut = btLogText.indexOf('\n', btLogText.length - BT_LOG_MAX);
    btLogText = cut >= 0 ? btLogText.slice(cut+1) : btLogText.slice(-BT_LOG_MAX);
  }
  // v28: batch DOM writes — one repaint per 150ms, not one full
  // 150k-char rewrite + forced layout per log line.
  if(btLogTimer) return;
  btLogTimer = setTimeout(()=>{
    btLogTimer = null;
    btTabs().forEach(([p,t])=>{
      const el = t._el && t._el.querySelector('.bt-log');
      if(el){ el.textContent = btLogText; el.scrollTop = el.scrollHeight; }
    });
  }, 150);
}
function btStatus(msg){
  btTabs().forEach(([p,t])=>featStatus(p,t,msg));
}
function btNormalizeSettings(v){
  const d = {source_dir:'', target_dir:'', auto_watch:true,
    auto_run_kinds:[], shortcuts:[]};
  const out = Object.assign(d, (v && typeof v === 'object') ? v : {});
  if(typeof out.source_dir !== 'string') out.source_dir = '';
  if(typeof out.target_dir !== 'string') out.target_dir = '';
  if(!Array.isArray(out.auto_run_kinds)) out.auto_run_kinds = [];
  if(!Array.isArray(out.shortcuts)) out.shortcuts = [];
  return out;
}
async function btLoadSettings(tab){
  btSettings = btNormalizeSettings(await invoke('bt_get_settings'));
  if(tab){
    // Bookmark cfg (non-empty) is applied to BuildTest settings;
    // a fresh tab (empty cfg) adopts the saved settings instead.
    if(tab.cfg.sourceDir && !tab._btLoaded){
      btSettings.source_dir = tab.cfg.sourceDir;
      if(tab.cfg.targetDir) btSettings.target_dir = tab.cfg.targetDir;
      btSettings.auto_watch = tab.cfg.autoWatch !== false;
      btSettings.auto_run_kinds = String(tab.cfg.autoKinds||'')
        .split(',').map(x=>x.trim()).filter(Boolean);
      await invoke('bt_save_settings',{settings:btSettings});
      try{ await invoke('bt_set_active_source',{path:btSettings.source_dir}); }catch(e){}
      btSettings = btNormalizeSettings(await invoke('bt_get_settings'));
    }
    tab._btLoaded = true;
    tab.cfg.sourceDir = btSettings.source_dir;
    tab.cfg.targetDir = btSettings.target_dir;
    tab.cfg.autoWatch = btSettings.auto_watch !== false;
    tab.cfg.autoKinds = (btSettings.auto_run_kinds||[]).join(',');
    if(S.child_mem_limit_mb !== undefined) tab.cfg.memLimit = S.child_mem_limit_mb;
  }
  return btSettings;
}
function btKindOf(name){
  const n = String(name).toLowerCase();
  if(n.endsWith('.zip')) return 'zip';
  if(/\.(tar\.gz|tgz|tar\.xz|tar\.bz2|tar\.zst|tar)$/.test(n)) return 'tarball';
  if(n.endsWith('.deb')) return 'deb';
  if(n.endsWith('.appimage')) return 'appimage';
  return 'unknown';
}
function btRunLabel(name){
  const k = btKindOf(name);
  return {zip:'▶ 풀고 실행', tarball:'▶ 풀고 실행', deb:'▶ 설치',
    appimage:'▶ 실행'}[k] || '▶ 실행';
}
async function buildtestViewRender(pane, tab, gen){
  gen = featNextGen(tab, gen);
  await btLoadSettings(tab);
  if(featGenStale(tab, gen) || !tab._el || !tab._el.isConnected) return;
  featSetPath(tab, `${btSettings.source_dir} → ${btSettings.target_dir} · 감지만 기본`);
  const body = tab._el.querySelector('.feat-body');
  let files = [];
  try{
    await invoke('bt_ensure_folder',{path:btSettings.source_dir});
    await invoke('bt_ensure_folder',{path:btSettings.target_dir});
    files = (await invoke('list_dir',{path:btSettings.source_dir, showHidden:false}))
      .filter(e=>!e.is_dir && btKindOf(e.name)!=='unknown')
      .sort((a,b)=>(b.modified||0)-(a.modified||0)).slice(0,100);
  }catch(e){ btLog('✗ '+e); }
  if(featGenStale(tab, gen) || !tab._el.isConnected) return;
  const det = btDetected.map((e,i)=>`
    <div class="panel-row"><span>🆕 <b>${esc(e.name)}</b>
      <small>${esc(btKindOf(e.name))} · 감지됨 — 실행 버튼을 눌러야 실행돼요</small></span>
      <button data-bt-run-det="${i}">${btRunLabel(e.name)}</button></div>`).join('');
  const shortcuts = (btSettings.shortcuts||[]).map(sc=>`
    <div class="panel-row"><span>🔨 <b>${esc(sc.number)}. ${esc(sc.name)}</b>
      <small>${esc(sc.zip_path)}</small></span>
      <button data-bt-run-sc="${sc.id}">▶ 실행</button>
      <button data-bt-del-sc="${sc.id}">삭제</button></div>`).join('');
  const rows = files.map((e,i)=>`
    <div class="panel-row"><span>📦 <b>${esc(e.name)}</b>
      <small>${esc(btKindOf(e.name))}</small></span>
      <button data-bt-run-file="${i}">${btRunLabel(e.name)}</button></div>`).join('');
  body.innerHTML = `
    <div class="bt-bar">
      <button data-bt-scan>⟳ 지금 감지</button>
      <button data-bt-stop ${btRunning?'':'disabled'}>■ 중지</button>
      ${btMainDeploy?`<button data-bt-main>메인 배포 (./deploy.sh)</button>`:''}
      <span class="hint">${btRunning?('실행 중: '+esc(btRunning.label)):'감지만 해요. 실행은 파일마다 버튼을 눌러야 해요.'}</span>
    </div>
    <div class="side-head">로그</div>
    <pre class="bt-log bp-log">${esc(btLogText)}</pre>
    ${det?`<div class="side-head">🆕 감지된 새 파일</div>${det}`:''}
    <div class="side-head">🔨 단축버튼</div>
    ${shortcuts||'<p class="hint">단축버튼 없음 — zip을 이 창으로 드래그하거나 아래 파일 실행을 누르면 생겨요.</p>'}
    <div class="side-head">📦 감지 폴더 파일 (최신 100개)</div>
    ${rows||'<p class="hint">감지 폴더에 zip/tar.gz/deb/AppImage가 없어요. 오른쪽 ⚙ 설정에서 감지 폴더를 바꾸세요.</p>'}
`;
  const logEl = body.querySelector('.bt-log');
  if(logEl) logEl.scrollTop = logEl.scrollHeight;
  body.querySelector('[data-bt-scan]').onclick = ()=>btWatchTick(true).catch(()=>{});
  body.querySelector('[data-bt-stop]').onclick = async ()=>{
    if(!btRunning) return;
    const {id, label} = btRunning;
    try{ await invoke('bt_stop_job',{id}); }catch(e){}
    btLog('■ 중지했어요: '+label);
    btResolveJob(id, -2); // do not wait for a done event that may not come
  };
  const mainBtn = body.querySelector('[data-bt-main]');
  if(mainBtn) mainBtn.onclick = ()=>{
    const d = btMainDeploy; btMainDeploy = null;
    btEnqueue(()=>btRunCommand(d.cwd, './deploy.sh', d.label+' 메인 배포', ''));
  };
  body.querySelectorAll('[data-bt-run-det]').forEach(b=>b.onclick=()=>{
    const e = btDetected[+b.dataset.btRunDet];
    btDetected = btDetected.filter(x=>x.path!==e.path);
    btEnqueue(()=>btRunFile(e.path, e, false));
  });
  body.querySelectorAll('[data-bt-run-file]').forEach(b=>b.onclick=()=>{
    const e = files[+b.dataset.btRunFile];
    btEnqueue(()=>btRunFile(e.path, e, false));
  });
  body.querySelectorAll('[data-bt-run-sc]').forEach(b=>b.onclick=()=>{
    const sc = (btSettings.shortcuts||[]).find(x=>x.id===+b.dataset.btRunSc);
    if(sc) btEnqueue(()=>btRunFile(sc.zip_path, null, false));
  });
  body.querySelectorAll('[data-bt-del-sc]').forEach(b=>b.onclick=async ()=>{
    await invoke('bt_delete_shortcut',{id:+b.dataset.btDelSc});
    btSettings = btNormalizeSettings(await invoke('bt_get_settings'));
    buildtestViewRender(pane, tab).catch(()=>{});
  });
  btEnsureWatcher();
}
function btRefreshAll(){
  btTabs().forEach(([p,t])=>{ if(t._el && !t._el.classList.contains('hidden'))
    buildtestViewRender(p,t).catch(e=>btLog('✗ '+e)); });
}
function btEnqueue(fn){
  btQueue = btQueue.then(fn, fn).catch(e=>btLog('✗ '+e));
  return btQueue;
}
const BT_JOB_TIMEOUT_MS = 30 * 60 * 1000;
function btResolveJob(id, code){
  const w = btJobWaiters.get(id);
  if(!w) return false;
  btJobWaiters.delete(id);
  clearTimeout(w.timer);
  if(btRunning && btRunning.id === id) btRunning = null;
  w.resolve(code);
  return true;
}
function btRunJob(cwd, command, label, launch){
  return new Promise(async (resolve)=>{
    try{
      const id = await invoke(launch?'bt_launch_job':'bt_run_job',{cwd, command, label});
      if(launch){ btLog(`▶ 실행했어요 (분리 실행): ${label}`); resolve(0); return; }
      btRunning = {id, label}; btRefreshAll();
      const timer = setTimeout(()=>{
        btLog('✗ 시간 초과(30분)로 중지해요: '+label);
        invoke('bt_stop_job',{id}).catch(()=>{});
        btResolveJob(id, -3);
      }, BT_JOB_TIMEOUT_MS);
      btJobWaiters.set(id, {resolve, timer});
    }catch(e){ btLog('✗ '+label+': '+e); resolve(-1); }
  });
}
async function btRunCommand(cwd, command, label, launchCommand){
  if(command){
    btLog(`▶ ${label}: ${command}  (cwd: ${cwd})`);
    const code = await btRunJob(cwd, command, label, false);
    btLog(code===0?`✓ 완료: ${label}`:`✗ 실패 (exit ${code}): ${label}`);
    btRefreshAll();
    if(code!==0) return code;
  }
  if(launchCommand){
    btLog(`▶ 앱 실행: ${launchCommand}`);
    await btRunJob(cwd, launchCommand, label, true);
  }
  return 0;
}
async function btRunFile(path, entry, auto){
  const name = path.split('/').pop();
  try{
    if(entry){
      try{ await invoke('bt_mark_processed',{entry}); }
      catch(e){ btLog('ℹ 처리 기록 실패(실행은 계속해요): '+e); }
    }
    const add = await invoke('bt_add_shortcut',{zipPath:path});
    if(add && add.action==='kept_newer')
      btLog(`ℹ 더 오래된 버전을 열었어요. 단축버튼은 최신 ${add.button_name} 그대로 두고, 연 파일을 실행해요.`);
    const prep = await invoke('bt_smart_prepare',{path, mode:'overwrite'});
    (prep.notes||[]).forEach(n=>btLog('ℹ '+n));
    if(prep.needs_confirm && !auto){
      const ok = await confirmModal('설치 확인',
        [name+' 을(를) 설치할까요?', '비밀번호는 시스템 창에서 입력하고 앱은 저장하지 않아요.'], '설치');
      if(!ok){ btLog('설치를 취소했어요: '+name); btRefreshAll(); return; }
    }
    const code = await btRunCommand(prep.cwd, prep.command, name, prep.launch_command);
    if(prep.kind==='web' && code===0 && !auto){
      btMainDeploy = {cwd:prep.cwd, label:name};
      btLog('베타 배포가 끝났어요. 확인 후 탭 위 [메인 배포] 버튼으로 메인 배포하세요. (자동 메인 배포 없음)');
    }
    if(prep.kind==='web' && auto)
      btLog('자동실행은 베타 배포까지만 해요. 메인 배포는 버튼으로 하세요.');
  }catch(e){ btLog('✗ '+name+': '+e); }
  btSettings = btNormalizeSettings(await invoke('bt_get_settings').catch(()=>btSettings));
  btRefreshAll();
}
async function btWatchTick(manual){
  if(btWatchInFlight) return;
  btWatchInFlight = true;
  try{
  if(!btSettings) await btLoadSettings(null);
  btSettings = btNormalizeSettings(btSettings);
  if(btSettings.auto_watch===false && !manual) return;
  try{
    const scan = await invoke('bt_watch_scan',{pending:btPending}) || {};
    btPending = scan.pending || [];
    if(scan.baselined>0)
      btLog(`⏱ 기존 파일 ${scan.baselined}개를 본 것으로 기록했어요. 새 파일은 감지만 하고, 실행은 파일마다 버튼을 눌러야 해요.`);
    for(const e of (scan.ready||[])){
      if(e.auto_run){
        btLog(`🆕 ${e.name} — 자동실행이 켜져 있어 실행해요.`);
        btEnqueue(()=>btRunFile(e.path, e, true));
      }else{
        if(!btDetected.some(x=>x.path===e.path)) btDetected.unshift(e);
        btLog(`🆕 ${e.name} 감지됨 (${btKindOf(e.name)}) — 실행 버튼을 눌러야 실행돼요.`);
        btStatus(`🆕 ${e.name} 감지됨 — BuildTest 탭에서 실행 버튼을 누르세요.`);
      }
    }
    if((scan.ready||[]).length || scan.baselined>0 || manual) btRefreshAll();
  }catch(e){ if(manual) btLog('✗ 감지 실패: '+e); }
  }finally{ btWatchInFlight = false; }
}
function btEnsureWatcher(){
  if(btWatchTimer) return;
  btWatchTimer = setInterval(()=>{ if(btTabs().length) btWatchTick(false).catch(()=>{}); }, 10000);
  btWatchTick(false).catch(()=>{});
}
async function buildtestDropPaths(pane, tab, paths){
  const ok = paths.filter(p=>btKindOf(p.split('/').pop())!=='unknown');
  const bad = paths.length - ok.length;
  for(const p of ok){
    const name = p.split('/').pop();
    if(!btDetected.some(x=>x.path===p))
      btDetected.unshift({name, path:p, is_dir:false, is_zip:false,
        kind:btKindOf(name), size:0, modified:0});
    try{ await invoke('bt_add_shortcut',{zipPath:p}); }catch(e){}
    btLog(`📥 ${name} 을(를) 목록에 넣었어요. 실행 버튼을 눌러야 실행돼요.`);
  }
  if(bad) btLog(`zip/tar.gz/deb/AppImage가 아닌 파일 ${bad}개는 넣지 않았어요.`);
  btSettings = btNormalizeSettings(await invoke('bt_get_settings').catch(()=>btSettings));
  featStatus(pane, tab, ok.length?`${ok.length}개 준비됐어요. 실행 버튼을 누르세요.`:'넣을 수 있는 파일이 없어요.');
  buildtestViewRender(pane, tab).catch(()=>{});
}
async function buildtestSettingsLoad(pane, tab, el){
  await btLoadSettings(tab);
  if(!el.isConnected || el.dataset.tabId !== tab.id) return;
  syncSettingsInputs(pane, tab);
  const box = el.querySelector('#settings-bookmarks');
  if(box && window.renderUnifiedBookmarks)
    renderUnifiedBookmarks(box, 'buildtest').catch(()=>{});
}
async function buildtestSettingsAction(pane, tab, act){
  const c = tab.cfg;
  if(act==='bt-bm-save'){
    await btLoadSettings(tab);
    featLog(pane, tab, await saveFeatBookmarkFromTab(pane, tab));
    return;
  }
  // apply settings from the right panel
  await btLoadSettings(null);
  btSettings = btNormalizeSettings(btSettings);
  btSettings.source_dir = c.sourceDir || btSettings.source_dir;
  btSettings.target_dir = c.targetDir || btSettings.target_dir;
  btSettings.auto_watch = c.autoWatch !== false;
  btSettings.auto_run_kinds = String(c.autoKinds||'')
    .split(',').map(x=>x.trim()).filter(Boolean);
  await invoke('bt_save_settings',{settings:btSettings});
  try{ await invoke('bt_set_active_source',{path:btSettings.source_dir}); }catch(e){}
  await invoke('bt_ensure_folder',{path:btSettings.target_dir});
  S.child_mem_limit_mb = featClampInt(c.memLimit, 0, 16384, 0);
  persistSets();
  btSettings = btNormalizeSettings(await invoke('bt_get_settings'));
  tab._btLoaded = true;
  featLog(pane, tab, `설정 적용했어요: 감지 ${btSettings.source_dir} → 빌드 ${btSettings.target_dir}`+
    (btSettings.auto_run_kinds.length?` · 자동실행: ${btSettings.auto_run_kinds.join(',')}`:' · 자동실행 없음(감지만)'));
  await buildtestViewRender(pane, tab);
  if(act==='bt-scan') await btWatchTick(true);
}
window.buildtestViewRender = buildtestViewRender;
window.buildtestDropPaths = buildtestDropPaths;
window.buildtestSettingsLoad = buildtestSettingsLoad;
window.buildtestSettingsAction = buildtestSettingsAction;
document.addEventListener('DOMContentLoaded', ()=>{
  const btn = document.getElementById('bt-btn');
  if(btn) btn.onclick = ()=>addFeatureTab(activeSet, 'buildtest');
  try{
    listen('bt-job-data', (ev)=>{
      const p = ev.payload || {};
      if(p.line !== undefined) btLog(p.line);
    });
    listen('bt-job-done', (ev)=>{
      const p = ev.payload || {};
      if(!btResolveJob(p.id, p.code) && p.label)
        btLog(`앱 종료: ${p.label} (exit ${p.code})`);
    });
  }catch(e){}
});
