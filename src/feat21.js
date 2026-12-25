'use strict';
/* v21 (Bufflo 2026-12-22 14:58 KST):
   1. scrollbars never cover close/settings buttons (CSS in style.css)
   2. FTP/SSH/rclone: folder tree (v22: on the LEFT, same as the
      local explorer), list on the right; tree click moves the list
   3. right-click Compress shows a progress popup at that spot
      immediately, with % / elapsed / cancel / result
   4. backup redesigned: ① pick what (A folder / system presets)
      ② pick where (B folder) ③ [압축해서 백업] -> dated zip;
      list below, select -> restore (original place or chosen folder)
   5. current location is expanded + highlighted + scrolled into
      view in the tree (remote tree and local sidebar tree) */

/* ---------- progress popup (compress / backup / restore) ---------- */
const jobPopups = new Map();
let jobSeq = 0;
if (typeof listen === 'function') {
  listen('job-progress', (ev) => {
    const d = ev && ev.payload;
    if (!d) return;
    const pop = jobPopups.get(d.jobId);
    if (pop) pop.update(d.done, d.total, d.name);
  }).catch(() => {});
}
function fmtElapsed(ms) {
  const sec = Math.floor(ms / 1000);
  if (sec < 60) return sec + '초';
  return Math.floor(sec / 60) + '분 ' + (sec % 60) + '초';
}
/* v27 (Bufflo 2026-12-22 15:56 KST): EVERY file operation shows a
   progress popup — start immediately, status while running, completion
   (count + elapsed) or failure reason. No silent operations.
   Popups stack (several at once), small, never cover the screen.
   opts: {detail, cancelable (default true), indeterminate,
          successText(result)->string, onCancel(jobId)} */
function showJobPopup(x, y, title, runFn, opts) {
  opts = opts || {};
  const jobId = 'job' + (++jobSeq) + '-' + Date.now();
  const el = document.createElement('div');
  el.className = 'job-pop';
  el.innerHTML = `
    <div class="job-pop-head"><b>${esc(title)}</b>
      <button class="job-pop-x hidden" title="닫기">✕</button></div>
    <div class="job-pop-detail hint">${esc(opts.detail || '')}</div>
    <div class="job-pop-name hint">시작 중…</div>
    <div class="job-pop-bar${opts.indeterminate ? ' indet' : ''}"><i></i></div>
    <div class="job-pop-meta"><span class="job-pop-pct">${opts.indeterminate ? '처리 중' : '0%'}</span>
      <span class="job-pop-elapsed">0초</span>
      <button class="job-pop-cancel${opts.cancelable === false ? ' hidden' : ''}">취소</button></div>
    <div class="job-pop-result hidden"></div>`;
  document.body.appendChild(el);
  // v28: cap stacked popups (failed ones stay until closed); drop the
  // oldest finished ones beyond 6 so they cannot pile up forever.
  const allPops = [...document.querySelectorAll('.job-pop')];
  if(allPops.length > 6){
    for(const old of allPops.slice(0, allPops.length - 6)){
      if(old !== el && !jobPopups.has(old.dataset.jobId)) old.remove();
    }
  }
  el.dataset.jobId = jobId;
  // Stack: offset each new popup so simultaneous jobs stay visible.
  const stack = document.querySelectorAll('.job-pop').length - 1;
  const W = 340, H = 170;
  const baseX = (x === undefined || x === null) ? innerWidth - W - 16 : x;
  const baseY = (y === undefined || y === null) ? innerHeight - H - 16 : y;
  el.style.left = Math.max(8, Math.min(baseX, innerWidth - W - 8)) + 'px';
  el.style.top = Math.max(8, Math.min(baseY - stack * 18, innerHeight - H - 8)) + 'px';
  el.style.zIndex = 120 + stack;
  const bar = el.querySelector('.job-pop-bar i');
  const pctEl = el.querySelector('.job-pop-pct');
  const nameEl = el.querySelector('.job-pop-name');
  const elapsedEl = el.querySelector('.job-pop-elapsed');
  const resultEl = el.querySelector('.job-pop-result');
  const cancelBtn = el.querySelector('.job-pop-cancel');
  const closeBtn = el.querySelector('.job-pop-x');
  const t0 = Date.now();
  const timer = setInterval(() => {
    elapsedEl.textContent = fmtElapsed(Date.now() - t0);
  }, 500);
  const pop = {
    el,
    update(done, total, name) {
      el.querySelector('.job-pop-bar').classList.remove('indet');
      const pct = total > 0 ? Math.min(100, Math.floor(done * 100 / total)) : 0;
      bar.style.width = pct + '%';
      pctEl.textContent = pct + '%';
      if (name) nameEl.textContent = name;
    },
    setStatus(text) { if (text) nameEl.textContent = text; },
  };
  jobPopups.set(jobId, pop);
  let cancelled = false;
  cancelBtn.onclick = async () => {
    cancelled = true;
    cancelBtn.disabled = true;
    nameEl.textContent = '취소하는 중…';
    // Each backend keeps its own job registry; try all (unknown ids no-op).
    for (const cmd of ['job_cancel', 'rc_job_cancel', 'remote_job_cancel']) {
      try { await rawInvoke(cmd, { jobId }); } catch (e) {}
    }
    if (opts.onCancel) { try { await opts.onCancel(jobId); } catch (e) {} }
  };
  closeBtn.onclick = () => el.remove();
  const promise = (async () => {
    try {
      const out = await runFn(jobId, pop);
      const elapsed = fmtElapsed(Date.now() - t0);
      el.querySelector('.job-pop-bar').classList.remove('indet');
      bar.style.width = '100%';
      pctEl.textContent = '100%';
      nameEl.textContent = '완료 · ' + elapsed;
      elapsedEl.textContent = elapsed;
      resultEl.textContent = opts.successText
        ? opts.successText(out)
        : String(out || '완료했어요').split('\n')[0];
      resultEl.classList.remove('hidden');
      // Stay long enough to read, even for instant jobs.
      setTimeout(() => { if (el.isConnected) el.remove(); }, 6000);
      return out;
    } catch (e) {
      nameEl.textContent = (cancelled || String(e).includes('취소'))
        ? '취소됨 · ' + fmtElapsed(Date.now() - t0)
        : '실패 · ' + fmtElapsed(Date.now() - t0);
      resultEl.textContent = String(e);
      resultEl.classList.add('err');
      resultEl.classList.remove('hidden');
      throw e;
    } finally {
      clearInterval(timer);
      jobPopups.delete(jobId);
      cancelBtn.classList.add('hidden');
      closeBtn.classList.remove('hidden');
    }
  })();
  promise.el = el;
  promise.jobId = jobId;
  promise.catch(()=>{}); // popup already shows failure; no unhandled rejection
  return promise;
}
window.showJobPopup = showJobPopup;
window.runFileJob = function (o) {
  return showJobPopup(o.x, o.y, o.title, o.run, o);
};
function compressMode() {
  return (typeof S !== 'undefined' && S.compressLevel) || 'fast';
}
window.compressWithPopup = function (x, y, pane, paths, dest) {
  return showJobPopup(x, y, '🗜️ 압축 중 — ' + dest.split('/').pop(), async (jobId) => {
    const out = await invoke('zip_create_job',
      { jobId, destZip: dest, paths, mode: compressMode() });
    pane.load();
    return '압축 완료: ' + out;
  }, { detail: paths.length + '개 → ' + dest });
};
window.backupZipWithPopup = function (x, y, pane, tab, srcs, label, onDone) {
  return showJobPopup(x, y, '💾 압축해서 백업 중', async (jobId) => {
    const out = await invoke('backup_create_zip2',
      { jobId, srcs, destDir: tab.cfg.dest, label: label || '', mode: compressMode() });
    featStatus(pane, tab, '백업 완료: ' + out);
    if (onDone) onDone();
    return '백업 완료: ' + out;
  }, { detail: srcs.length + '개 → ' + tab.cfg.dest });
};

/* Central wrapper (app.js invoke): map every file-operation command
   to a popup. Job variants get real progress + cancel; the rest show
   processing status + elapsed + completion/failure. Commands not in
   the map (list/read/preview/settings) pass straight through. */
const FILE_JOB_OPS = {
  copy_move: (a) => ({ title: a.mv ? '📦 이동 중' : '📋 복사 중',
    detail: `${(a.paths || []).length}개 → ${a.destDir}`, job: 'copy_move_job',
    args: { paths: a.paths, destDir: a.destDir, mv: !!a.mv, overwrite: false },
    ok: (r) => `${a.mv ? '이동' : '복사'} 완료: ${(r || []).length}개 → ${a.destDir}` }),
  copy_move_overwrite: (a) => ({ title: a.mv ? '📦 이동 중' : '📋 복사 중',
    detail: `${(a.paths || []).length}개 → ${a.destDir}`, job: 'copy_move_job',
    args: { paths: a.paths, destDir: a.destDir, mv: !!a.mv, overwrite: !!a.overwrite },
    ok: (r) => `${a.mv ? '이동' : '복사'} 완료: ${(r || []).length}개 → ${a.destDir}` }),
  trash: (a) => ({ title: '🗑️ 휴지통으로 보내는 중',
    detail: `${(a.paths || []).length}개`, cancelable: false, indeterminate: true,
    ok: (r) => `휴지통으로 보냈어요: ${(r || a.paths || []).length}개` }),
  zip_extract: (a) => ({ title: '📤 압축 푸는 중',
    detail: `${String(a.zipPath || '').split('/').pop()} → ${a.destDir}`,
    job: 'zip_extract_job',
    args: { zipPath: a.zipPath, innerPaths: a.innerPaths || [], destDir: a.destDir },
    ok: (r) => `풀기 완료: ${(r || []).length}개 파일 → ${a.destDir}` }),
  zip_create: (a) => ({ title: '🗜️ 압축 중',
    detail: `${(a.paths || []).length}개 → ${a.destZip}`, job: 'zip_create_job',
    args: { destZip: a.destZip, paths: a.paths, mode: compressMode() },
    ok: (r) => '압축 완료: ' + r }),
  backup_create: (a) => ({ title: '💾 백업 중', detail: `${a.src} → ${a.destDir}`,
    cancelable: false, indeterminate: true }),
  backup_restore: (a) => ({ title: '💾 복원 중',
    detail: `${String(a.backupPath || '').split('/').pop()} → ${a.targetDir || '원래 위치'}`,
    cancelable: false, indeterminate: true }),
  rc_copy_paths: (a) => ({ title: a.mv ? '☁️ rclone 이동 중' : '☁️ rclone 복사 중',
    detail: `${(a.paths || []).length}개 → ${a.remote}${a.path || ''}`,
    job: 'rc_copy_paths_job',
    args: { paths: a.paths, remote: a.remote, path: a.path || '', mv: !!a.mv } }),
  rc_download_paths: (a) => ({ title: '☁️ rclone 다운로드 중',
    detail: `${(a.names || []).length}개 → ${a.localDir}`,
    job: 'rc_download_paths_job',
    args: { names: a.names, remote: a.remote, path: a.path || '',
            localDir: a.localDir, mv: !!a.mv } }),
  ftp_upload_many: (a) => remoteManySpec('FTP 업로드', a, 'ftp_upload_many_job'),
  ftp_download_many: (a) => remoteManySpec('FTP 다운로드', a, 'ftp_download_many_job'),
  ssh_upload_many: (a) => remoteManySpec('SSH 업로드', a, 'ssh_upload_many_job'),
  ssh_download_many: (a) => remoteManySpec('SSH 다운로드', a, 'ssh_download_many_job'),
  ftp_upload: (a) => ({ title: '⬆️ FTP 업로드 중',
    detail: `${String(a.localPath || '').split('/').pop()} → ${a.host}:${a.remoteDir}`,
    cancelable: false, indeterminate: true }),
  ftp_download: (a) => ({ title: '⬇️ FTP 다운로드 중',
    detail: `${String(a.remotePath || '').split('/').pop()} → ${a.localDir}`,
    cancelable: false, indeterminate: true }),
  ssh_upload: (a) => ({ title: '⬆️ SSH 업로드 중',
    detail: `${String(a.localPath || '').split('/').pop()} → ${a.host}:${a.remoteDir}`,
    cancelable: false, indeterminate: true }),
  ssh_download: (a) => ({ title: '⬇️ SSH 다운로드 중',
    detail: `${String(a.remotePath || '').split('/').pop()} → ${a.localDir}`,
    cancelable: false, indeterminate: true }),
  rename: (a) => ({ title: '✏️ 이름 바꾸는 중',
    detail: `${String(a.path || '').split('/').pop()} → ${a.newName}`,
    cancelable: false, indeterminate: true,
    ok: () => `이름 바꿨어요: ${a.newName}` }),
  create_folder: (a) => ({ title: '📁 폴더 만드는 중',
    detail: `${a.parent}/${a.name}`, cancelable: false, indeterminate: true,
    ok: () => `폴더 만들었어요: ${a.name}` }),
  create_file: (a) => ({ title: '📄 파일 만드는 중',
    detail: `${a.parent}/${a.name}`, cancelable: false, indeterminate: true,
    ok: () => `파일 만들었어요: ${a.name}` }),
  dock_add_paths: (a) => ({ title: '📌 Dock에 등록 중',
    detail: `${(a.paths || []).length}개`, cancelable: false, indeterminate: true,
    ok: () => `Dock에 등록했어요: ${(a.paths || []).length}개` }),
  git_clone: (a) => ({ title: '🌿 git clone 중', detail: `${a.url} → ${a.destParent}`,
    cancelable: false, indeterminate: true }),
  git_sync: (a) => ({ title: `🌿 git ${a.op} 중`, detail: a.dir,
    cancelable: false, indeterminate: true }),
  rc_mkdir: (a) => ({ title: '☁️ rclone 폴더 만드는 중',
    detail: `${a.remote}${a.path}`, cancelable: false, indeterminate: true }),
  rc_mount: (a) => ({ title: '☁️ rclone 마운트 중',
    detail: `${a.remote}${a.path || ''} → ${a.mountpoint}`,
    cancelable: false, indeterminate: true }),
  rc_unmount: (a) => ({ title: '☁️ 마운트 해제 중', detail: a.mountpoint,
    cancelable: false, indeterminate: true }),
  net_connect: (a) => ({ title: '🌐 네트워크 드라이브 연결 중',
    detail: a.share || a.url || '', cancelable: false, indeterminate: true }),
  net_disconnect: (a) => ({ title: '🌐 연결 해제 중', detail: a.mountpoint,
    cancelable: false, indeterminate: true }),
};
function remoteManySpec(label, a, job) {
  const items = a.localPaths || a.remotePaths || [];
  const dest = a.remoteDir || a.localDir || '';
  return { title: `⬆⬇ ${label} 중`,
    detail: `${items.length}개 → ${dest} (동시 ${a.concurrency || 8}개)`,
    job, args: Object.assign({}, a) };
}
window.fileJobInvoke = function (cmd, args, raw) {
  if (cmd === 'rc_upload') {
    // Starts in the background: popup follows it until it really ends.
    const label = args.dryRun ? '☁️ rclone 사전 테스트 중'
      : args.mode === 'sync' ? '☁️ rclone 동기화 중' : '☁️ rclone 복사 중';
    return showJobPopup(undefined, undefined, label, async (jobId, pop) => {
      const started = await raw('rc_upload', args);
      pop.setStatus(String(started).split('\n')[0]);
      for (;;) {
        await new Promise((r) => setTimeout(r, 1000));
        const st = String(await raw('rc_upload_status', {}));
        if (st.startsWith('끝났어요') || st === '실행 중 아님') {
          if (st.includes('exit status: 0') || st === '실행 중 아님')
            return 'rclone 완료: ' + st;
          throw new Error('rclone ' + st);
        }
        pop.setStatus('전송 중… ' + args.src + ' → ' + args.remote + (args.path || ''));
      }
    }, { detail: `${args.src} → ${args.remote}${args.path || ''}`,
         onCancel: async () => { await raw('rc_upload_stop', {}); } });
  }
  const specFn = FILE_JOB_OPS[cmd];
  if (!specFn) return raw(cmd, args);
  const spec = specFn(args);
  const xy = window.__fileJobXY;
  const near = xy && Date.now() - xy.at < 30000 ? xy : {};
  return showJobPopup(spec.x !== undefined ? spec.x : near.x,
    spec.y !== undefined ? spec.y : near.y, spec.title, async (jobId) => {
    if (spec.job) return raw(spec.job, Object.assign({ jobId }, spec.args));
    return raw(cmd, args);
  }, { detail: spec.detail, cancelable: spec.cancelable !== false,
       indeterminate: !!spec.indeterminate,
       successText: spec.ok || ((r) => String(r || '완료했어요').split('\n')[0]) });
};

/* ---------- remote folder tree (left side, like local explorer) ---------- */
function treeRootPath(tab) {
  if (tab.kind === 'rclone') return '';
  return String(tab.cfg.path || '/').startsWith('~') ? '~' : '/';
}
function treeJoin(tab, cur, name) {
  if (tab.kind === 'rclone') return cur ? cur.replace(/\/$/, '') + '/' + name : name;
  return remoteJoin(cur, name);
}
function treeAncestors(tab, cur) {
  const root = treeRootPath(tab);
  if (!cur || cur === root) return [root];
  const out = [root];
  if (tab.kind === 'rclone') {
    let acc = '';
    for (const part of cur.split('/').filter(Boolean)) {
      acc = acc ? acc + '/' + part : part;
      out.push(acc);
    }
  } else if (root === '~') {
    let acc = '~';
    for (const part of cur.replace(/^~\/?/, '').split('/').filter(Boolean)) {
      acc += '/' + part;
      out.push(acc);
    }
  } else {
    let acc = '';
    for (const part of cur.split('/').filter(Boolean)) {
      acc += '/' + part;
      out.push(acc);
    }
  }
  return out;
}
function treeState(tab) {
  const key = featConnKey(tab);
  if (!tab._tree21 || tab._tree21.key !== key)
    tab._tree21 = { key, children: {}, expanded: new Set(), error: '' };
  return tab._tree21;
}
async function treeFetchDirs(pane, tab, path) {
  const st = treeState(tab);
  const key = st.key;
  let items;
  if (tab.kind === 'rclone') {
    items = await invoke('rc_ls', { remote: tab.cfg.remote, path: path || '' });
  } else {
    items = await invoke(tab.kind + '_list',
      Object.assign(remoteConn(tab), { path }));
  }
  if (tab._tree21 !== st || featConnKey(tab) !== key) return []; // cfg changed
  st.children[path] = (items || []).filter((b) => b.is_dir)
    .map((b) => ({ name: b.name, path: treeJoin(tab, path, b.name) }))
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
  return st.children[path];
}
function treeNodeHtml(tab, node, depth) {
  const st = treeState(tab);
  const cur = tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path;
  const expanded = st.expanded.has(node.path);
  const kids = st.children[node.path];
  let html = `<div class="rtree-node" style="margin-left:${Math.min(depth, 10) * 13}px">
    <div class="rtree-row ${cur === node.path ? 'on' : ''}" data-tree-path="${esc(node.path)}">
      <button class="rtree-toggle" data-tree-toggle="${esc(node.path)}"
        title="${expanded ? '접기' : '펼치기'}">${expanded ? '▾' : '▸'}</button>
      <span class="rtree-label" data-tree-go="${esc(node.path)}"
        title="${esc(node.path || '(루트)')}">📁 ${esc(node.name)}</span>
    </div>`;
  if (expanded) {
    if (!kids) html += '<div class="rtree-note dim">불러오는 중…</div>';
    else if (!kids.length) html += '<div class="rtree-note dim">하위 폴더 없음</div>';
    else html += kids.map((k) => treeNodeHtml(tab, k, depth + 1)).join('');
  }
  return html + '</div>';
}
function renderRemoteTree(pane, tab) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  const st = treeState(tab);
  const root = treeRootPath(tab);
  const rootName = tab.kind === 'rclone'
    ? (tab.cfg.remote || '원격') : (root === '~' ? '~ 홈' : '/ 루트');
  box.innerHTML = (st.error ? `<div class="rtree-note err">${esc(st.error)}</div>` : '') +
    treeNodeHtml(tab, { name: rootName, path: root }, 0);
  box.querySelectorAll('[data-tree-toggle]').forEach((btn) => {
    btn.onclick = async (ev) => {
      ev.stopPropagation();
      const path = btn.dataset.treeToggle;
      if (st.expanded.has(path)) st.expanded.delete(path);
      else {
        st.expanded.add(path);
        renderRemoteTree(pane, tab);
        if (!st.children[path]) {
          try { await treeFetchDirs(pane, tab, path); st.error = ''; }
          catch (e) { st.error = '트리 불러오기 실패: ' + e; }
        }
      }
      renderRemoteTree(pane, tab);
      scrollTreeToCurrent(tab);
    };
  });
  box.querySelectorAll('[data-tree-go]').forEach((el) => {
    el.onclick = () => {
      const path = el.dataset.treeGo;
      const cur = tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path;
      if (path === cur) return;
      tab.cfg.path = path;
      syncSettingsInputs(pane, tab);
      persistSets();
      refreshFeatView(pane, tab).catch(()=>{});
    };
  });
}
function scrollTreeToCurrent(tab) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  const cur = box.querySelector('.rtree-row.on');
  if (cur) cur.scrollIntoView({ block: 'nearest' });
}
async function syncRemoteTree(pane, tab) {
  const st = treeState(tab);
  if (st.syncing) { st.syncAgain = true; return; }
  st.syncing = true;
  try {
    const cur = tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path;
    for (const path of treeAncestors(tab, cur)) {
      if (tab._tree21 !== st) return; // connection changed mid-sync
      st.expanded.add(path);
      if (!st.children[path]) {
        try { await treeFetchDirs(pane, tab, path); st.error = ''; }
        catch (e) { st.error = '트리 불러오기 실패: ' + e; break; }
      }
    }
  } finally {
    st.syncing = false;
  }
  if (tab._tree21 !== st || !tab._el || !tab._el.isConnected) return;
  renderRemoteTree(pane, tab);
  scrollTreeToCurrent(tab);
  if (st.syncAgain) { st.syncAgain = false; syncRemoteTree(pane, tab).catch(()=>{}); }
}
function remoteSplitHtml(listHtml) {
  return `<div class="remote-split">
    <div class="remote-tree">
      <div class="remote-tree-head">📂 폴더 트리</div>
      <div class="remote-tree-body"></div>
    </div>
    <div class="remote-list">${listHtml}</div>
  </div>`;
}
function highlightTreePath(tab, path) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  box.querySelectorAll('.rtree-row').forEach((r) =>
    r.classList.toggle('on', r.dataset.treePath === path));
  const cur = box.querySelector('.rtree-row.on');
  if (cur) cur.scrollIntoView({ block: 'nearest' });
}

/* FTP / SSH view: folder tree left, list right — same as local (v22) */
async function remoteViewRender(pane, tab, gen) {
  gen = featNextGen(tab, gen);
  const kind = tab.kind;
  const body = tab._el.querySelector('.feat-body');
  if (!tab.cfg.host) {
    body.innerHTML = '<p class="hint">오른쪽 설정에서 접속 정보를 넣고 “원격 목록”을 누르세요.</p>';
    return;
  }
  body.innerHTML = '<p class="hint">목록 가져오는 중…</p>';
  const items = await invoke(kind + '_list',
    Object.assign(remoteConn(tab), { path: tab.cfg.path }));
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, `${tab.cfg.user ? tab.cfg.user + '@' : ''}${tab.cfg.host}:${tab.cfg.port} ${tab.cfg.path} · ${items.length}개`);
  const root = treeRootPath(tab);
  const parentBtn = tab.cfg.path !== root
    ? '<div class="panel-row"><button data-up="1">⬆ 상위 폴더</button></div>' : '';
  body.innerHTML = remoteSplitHtml(parentBtn + (items.map((b, i) => `
    <div class="panel-row feat-row" data-i="${i}">
      ${b.is_dir ? '' : `<input type="checkbox" data-sel="${i}" title="여러 개 골라 드래그/다운로드">`}
      ${panelIconHTML(b.is_dir ? 'folder' : (b.name.split('.').pop() || 'file'), b.is_dir ? '📁' : '📄')}
      <span><b>${esc(b.name)}</b> <small>${esc(b.size || '')}</small></span>
      ${b.is_dir ? `<button data-open="${i}">열기</button>` : `<button data-dl="${i}">다운로드</button>`}
    </div>`).join('') || '<p class="hint">비어 있음</p>'));
  hydratePanelIcons(body);
  const go = (path) => {
    tab.cfg.path = path;
    syncSettingsInputs(pane, tab);
    persistSets();
    refreshFeatView(pane, tab).catch(()=>{});
  };
  const up = body.querySelector('[data-up]');
  if (up) up.onclick = () => {
    const anc = treeAncestors(tab, tab.cfg.path);
    go(anc[Math.max(0, anc.length - 2)]);
  };
  body.querySelectorAll('.feat-row').forEach((el) => {
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, () => {
      const checked = [...body.querySelectorAll('[data-sel]:checked')]
        .map((c) => items[+c.dataset.sel]);
      const sel = (!b.is_dir && checked.length && checked.includes(b)) ? checked : [b];
      return {
        kind,
        remotePaths: sel.map((x) => remoteJoin(tab.cfg.path, x.name)),
        names: sel.map((x) => x.name),
      };
    });
    el.addEventListener('click', () => {
      if (b.is_dir) highlightTreePath(tab, remoteJoin(tab.cfg.path, b.name));
    });
    el.addEventListener('dblclick', () => {
      if (b.is_dir) go(remoteJoin(tab.cfg.path, b.name));
    });
  });
  body.querySelectorAll('[data-open]').forEach((btn) => btn.onclick = () => {
    go(remoteJoin(tab.cfg.path, items[+btn.dataset.open].name));
  });
  body.querySelectorAll('[data-dl]').forEach((btn) => btn.onclick = async () => {
    const b = items[+btn.dataset.dl];
    featStatus(pane, tab, '다운로드 중…');
    try {
      featLog(pane, tab, await invoke(kind + '_download',
        Object.assign(remoteConn(tab), {
          remotePath: remoteJoin(tab.cfg.path, b.name),
          localDir: featDownloadDir(tab.cfg),
        })));
    } catch (e) { featStatus(pane, tab, String(e)); }
  });
  renderRemoteTree(pane, tab);
  syncRemoteTree(pane, tab).catch(()=>{});
  featStatus(pane, tab, '왼쪽 폴더 트리 · 오른쪽 목록 (로컬 탐색기와 같아요). 트리 폴더를 누르면 목록이 이동하고, 현재 위치는 트리에 표시돼요. 행을 로컬 창으로 드래그하면 다운로드돼요.');
}

/* rclone view: folder tree left, list right — same as local (v22) */
async function rcloneViewRender(pane, tab, gen) {
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  if (!tab.cfg.remote) {
    body.innerHTML = '<p class="hint">오른쪽 설정에서 원격을 고르고 “원격 폴더 보기”를 누르세요.</p>';
    return;
  }
  body.innerHTML = '<p class="hint">원격 목록 가져오는 중…</p>';
  const items = await invoke('rc_ls', { remote: tab.cfg.remote, path: tab.cfg.path || '' });
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, tab.cfg.remote + (tab.cfg.path || '') + ' · ' + items.length + '개');
  const parentBtn = (tab.cfg.path || '')
    ? '<div class="panel-row"><button data-up="1">⬆ 상위 폴더</button></div>' : '';
  body.innerHTML = remoteSplitHtml(parentBtn + (items.map((b, i) => `
    <div class="panel-row feat-row" data-i="${i}">
      ${panelIconHTML(b.is_dir ? 'folder' : (b.name.split('.').pop() || 'file'), b.is_dir ? '📁' : '📄')}
      <span><b>${esc(b.name)}</b> <small>${b.is_dir ? '폴더' : fmtSize(b.size)}</small></span>
      ${b.is_dir ? `<button data-open="${i}">열기</button>` : ''}
    </div>`).join('') || '<p class="hint">비어 있음</p>'));
  hydratePanelIcons(body);
  const go = (path) => {
    tab.cfg.path = path;
    syncSettingsInputs(pane, tab);
    persistSets();
    refreshFeatView(pane, tab).catch(()=>{});
  };
  const up = body.querySelector('[data-up]');
  if (up) up.onclick = () => {
    const anc = treeAncestors(tab, tab.cfg.path || '');
    go(anc[Math.max(0, anc.length - 2)]);
  };
  body.querySelectorAll('.feat-row').forEach((el) => {
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, () => ({ kind: 'rclone', names: [b.name] }));
    el.addEventListener('click', () => {
      if (b.is_dir) highlightTreePath(tab, treeJoin(tab, tab.cfg.path || '', b.name));
    });
    el.addEventListener('dblclick', () => {
      if (b.is_dir) go(treeJoin(tab, tab.cfg.path || '', b.name));
    });
  });
  body.querySelectorAll('[data-open]').forEach((btn) => btn.onclick = () => {
    go(treeJoin(tab, tab.cfg.path || '', items[+btn.dataset.open].name));
  });
  renderRemoteTree(pane, tab);
  syncRemoteTree(pane, tab).catch(()=>{});
  featStatus(pane, tab, '왼쪽 폴더 트리 · 오른쪽 목록 (로컬 탐색기와 같아요). 현재 위치는 트리에 표시돼요. 행을 로컬 창으로 드래그하면 다운로드돼요.');
}

/* ---------- backup: ① what ② where ③ compress & save ---------- */
async function backupViewRender(pane, tab, gen) {
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  if (!tab.cfg.dest) tab.cfg.dest = (homePath || '~') + '/bufflo-backup';
  if (!tab.cfg.src) tab.cfg.src = pane.curDir();
  if (!tab._bkChecked) tab._bkChecked = new Set();
  // Presets are invalidated on every refresh: existence may change.
  let presets;
  try {
    presets = tab._presets = await invoke('backup_presets') || [];
    tab._presetErr = '';
  } catch (e) { presets = tab._presets = []; tab._presetErr = String(e); }
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  // Prune checked presets that no longer exist.
  tab._bkChecked = new Set([...tab._bkChecked]
    .filter((path) => presets.some((x) => x.path === path && x.exists)));
  let items = [];
  let listErr = '';
  try { items = await invoke('backup_list2', { destDir: tab.cfg.dest }); }
  catch (e) { listErr = String(e); }
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items;
  featSetPath(tab, tab.cfg.dest + ' · 백업 ' + items.length + '개');
  const presetHtml = presets.map((p, i) => `
    <label class="bk-preset ${p.exists ? '' : 'dim'}">
      <input type="checkbox" data-preset="${i}" ${p.exists ? '' : 'disabled'}
        ${tab._bkChecked.has(p.path) ? 'checked' : ''}>
      <span><b>${esc(p.name)}</b><br><small>${esc(p.path)}${p.exists ? '' : ' — 없음'}</small></span>
    </label>`).join('') ||
    `<p class="hint">시스템 설정 목록을 못 가져왔어요${tab._presetErr ? ': ' + esc(tab._presetErr) : ''}</p>`;
  const listHtml = items.map((b, i) => `
    <div class="panel-row feat-row bk-row" data-i="${i}">
      <span>🗜️ <b>${esc(b.name)}</b><br>
        <small>${b.modified ? fmtDate(b.modified) : ''} · ${b.is_zip ? fmtSize(b.size) : '옛 폴더 백업'}${
          b.sources && b.sources.length ? ' · 원본: ' + esc(b.sources.join(', ')) : ''}</small></span>
      <button data-restore="${i}">복원</button>
    </div>`).join('') ||
    `<p class="hint">${listErr ? esc(listErr) : '아직 백업이 없어요. 위 ①② 고르고 ③ 버튼을 누르세요.'}</p>`;
  body.innerHTML = `
    <div class="bk-steps">
      <div class="bk-step">
        <div class="bk-step-head">① 백업할 것 고르기</div>
        <label class="bk-preset">
          <input type="checkbox" class="bk-src-on" ${tab._bkSrcOn === false ? '' : 'checked'}>
          <span><b>A 폴더</b></span>
        </label>
        <div class="bk-input-row">
          <input class="bk-src" type="text" value="${esc(tab.cfg.src)}"
            placeholder="백업할 폴더 경로 (예: ~/문서)">
          <button class="bk-src-cur">현재 창 폴더</button>
        </div>
        <div class="bk-presets">${presetHtml}</div>
      </div>
      <div class="bk-step">
        <div class="bk-step-head">② 저장할 곳 (B 폴더)</div>
        <div class="bk-input-row">
          <input class="bk-dest" type="text" value="${esc(tab.cfg.dest)}"
            placeholder="백업 압축 파일을 저장할 폴더">
        </div>
        <p class="hint">날짜 붙은 압축 파일(zip) 하나로 저장돼요. 폴더가 없으면 만들어요.</p>
      </div>
      <div class="bk-step">
        <div class="bk-step-head">③ 백업하기</div>
        <button class="bk-create">💾 압축해서 백업</button>
      </div>
      <div class="bk-step">
        <div class="bk-step-head">복원 — 백업 목록에서 골라 복원</div>
        <label class="bk-preset"><input type="radio" name="bk-mode-${tab.id}"
          value="original" ${tab._bkMode === 'target' ? '' : 'checked'}>
          <span>원래 위치로 복원 (같은 파일은 덮어씀)</span></label>
        <label class="bk-preset"><input type="radio" name="bk-mode-${tab.id}"
          value="target" ${tab._bkMode === 'target' ? 'checked' : ''}>
          <span>지정한 폴더로 복원</span></label>
        <div class="bk-input-row">
          <input class="bk-target" type="text" value="${esc(tab.cfg.target || '')}"
            placeholder="복원할 폴더 (지정한 폴더로 복원할 때)">
        </div>
        <div class="bk-list">${listHtml}</div>
      </div>
    </div>`;
  const srcInp = body.querySelector('.bk-src');
  const destInp = body.querySelector('.bk-dest');
  const targetInp = body.querySelector('.bk-target');
  srcInp.oninput = () => { tab.cfg.src = srcInp.value; persistSets(); };
  destInp.onchange = () => {
    // No re-render here: change fires on blur, and replacing the DOM
    // would eat the click (create/restore) that caused the blur.
    // The list refreshes on tab switch / ⟳ / after a backup.
    tab.cfg.dest = destInp.value.trim();
    persistSets();
    featStatus(pane, tab, '저장 폴더를 바꿨어요. 백업 목록은 ⟳ 새로고침하면 새 폴더 기준으로 나와요.');
  };
  targetInp.oninput = () => { tab.cfg.target = targetInp.value; persistSets(); };
  body.querySelector('.bk-src-on').onchange = (e) => { tab._bkSrcOn = e.target.checked; };
  body.querySelector('.bk-src-cur').onclick = () => {
    tab.cfg.src = pane.curDir();
    srcInp.value = tab.cfg.src;
    body.querySelector('.bk-src-on').checked = true;
    tab._bkSrcOn = true;
    persistSets();
  };
  body.querySelectorAll('[data-preset]').forEach((cb) => {
    cb.onchange = () => {
      const p = presets[+cb.dataset.preset];
      if (cb.checked) tab._bkChecked.add(p.path);
      else tab._bkChecked.delete(p.path);
    };
  });
  body.querySelectorAll(`[name="bk-mode-${tab.id}"]`).forEach((r) => {
    r.onchange = () => { tab._bkMode = r.value; };
  });
  body.querySelector('.bk-create').onclick = (ev) => {
    tab.cfg.src = srcInp.value.trim();
    tab.cfg.dest = destInp.value.trim();
    const srcs = [...tab._bkChecked];
    if (body.querySelector('.bk-src-on').checked && tab.cfg.src) srcs.unshift(tab.cfg.src);
    if (!srcs.length) {
      featStatus(pane, tab, '①에서 백업할 폴더나 시스템 설정을 먼저 고르세요.');
      return;
    }
    if (!tab.cfg.dest) {
      featStatus(pane, tab, '②에서 저장할 폴더(B)를 먼저 지정하세요.');
      return;
    }
    persistSets();
    const label = srcs.length === 1
      ? srcs[0].replace(/\/$/, '').split('/').pop() : 'backup';
    backupZipWithPopup(ev.clientX, ev.clientY, pane, tab, srcs, label,
      () => backupViewRender(pane, tab).catch(()=>{}));
  };
  body.querySelectorAll('.bk-row').forEach((el) => {
    const b = items[+el.dataset.i];
    featRowDrag(el, pane, tab, () => ({ kind: 'local', paths: [b.path] }));
  });
  body.querySelectorAll('[data-restore]').forEach((btn) => {
    btn.onclick = async (ev) => {
      const b = items[+btn.dataset.restore];
      const mode = tab._bkMode === 'target' ? 'target' : 'original';
      const target = mode === 'target' ? targetInp.value.trim() : '';
      if (mode === 'target' && !target) {
        featStatus(pane, tab, '복원할 폴더를 먼저 입력하세요.');
        return;
      }
      const where = mode === 'target' ? target
        : (b.sources && b.sources.length ? b.sources.join(', ') : '원래 위치');
      const ok = await confirmModal('복원',
        [b.name + ' 을(를) ' + where + ' 로 복원할까요?',
         '같은 이름 파일은 덮어써요.'], '복원');
      if (!ok) return;
      if (b.is_zip) {
        showJobPopup(ev.clientX, ev.clientY, '💾 복원 중 — ' + b.name,
          async (jobId) => {
            const out = await invoke('backup_restore_zip2',
              { jobId, backupPath: b.path,
                targetDir: mode === 'target' ? target : '' });
            panes.forEach((p) => { if (p.visible) p.load(); });
            return out;
          }).catch(()=>{});
      } else {
        // old folder backup: original restore (with safety snapshot)
        featStatus(pane, tab, '복원 중…');
        try {
          featLog(pane, tab, await invoke('backup_restore',
            { backupPath: b.path,
              targetDir: mode === 'target' ? target : '' }));
        } catch (e) { featStatus(pane, tab, String(e)); }
      }
    };
  });
  featStatus(pane, tab, '① 백업할 것 → ② 저장할 곳 → ③ 압축해서 백업. 복원은 아래 목록에서 골라요.');
}

/* ---------- local sidebar tree follows current folder ---------- */
async function syncLocalTree(pane) {
  if (pane._treeSync21) { pane._treeSync21Again = true; return; }
  pane._treeSync21 = true;
  try {
    const l = pane.loc();
    if (l.kind !== 'dir') return;
    const cur = l.path;
    const root = pane.treeRoots()
      .filter((r) => cur === r || cur.startsWith(r.replace(/\/+$/, '') + '/'))
      .sort((a, b) => b.length - a.length)[0];
    if (root && root !== cur) {
      const chain = [];
      let acc = root.replace(/\/+$/, '') || '/';
      chain.push(acc);
      for (const part of cur.slice(acc === '/' ? 1 : acc.length + 1).split('/').filter(Boolean)) {
        acc = (acc === '/' ? '' : acc) + '/' + part;
        if (acc !== cur) chain.push(acc);
      }
      for (const path of chain) {
        pane.treeExpanded.add(path);
        if (!pane.treeChildren.has(path)) await pane.loadTreeChildren(path);
      }
    }
    if (pane.visible) {
      pane.renderSidebar();
      const on = pane.root.querySelector('.side-item.on');
      if (on) on.scrollIntoView({ block: 'nearest' });
    }
  } catch (e) { /* tree sync must never break navigation */ }
  finally {
    pane._treeSync21 = false;
    if (pane._treeSync21Again) {
      pane._treeSync21Again = false;
      syncLocalTree(pane);
    }
  }
}
if (typeof Pane !== 'undefined' && !Pane.prototype._v21Wrapped) {
  Pane.prototype._v21Wrapped = true;
  const origNavigate = Pane.prototype.navigate;
  Pane.prototype.navigate = function (...args) {
    const r = origNavigate.apply(this, args);
    syncLocalTree(this);
    return r;
  };
  setTimeout(() => {
    (typeof panes !== 'undefined' ? panes : [])
      .forEach((p) => { if (p.visible) syncLocalTree(p); });
  }, 800);
}
