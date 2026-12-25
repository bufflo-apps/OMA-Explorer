'use strict';
/* v25 (Bufflo 2026-12-22 15:42 KST): "rclone이나 ftp,ssh 기존
   탐색기랑 똑같은 모양을 해줫으면 해."
   rclone/FTP/SSH tabs now use the LOCAL explorer's exact component
   structure and CSS classes, not the feat-head/panel-row shape:
     .navbar (back/fwd/up/reload, .crumbs, .path-input, .search,
              deep checkbox, settings button at the preview spot)
     .main > .sidebar (.side-scroll tree with .side-node/.side-row/
              .tree-toggle/.side-item, settings button at bottom)
             .sidebar-resizer
             .center (.toolbar .tool buttons, .list-head columns,
              .list-wrap>.list .row/.cell, .statusbar)
   Same row grid (checkbox/name/tag/date/size), same icons
   (iconFor), same selection colour, sorting, list/grid view,
   search filter, status counts. Only what the remote backends
   cannot do stays disabled in the same toolbar spots (cut/paste/
   rename/delete/extract; new-folder only where rc_mkdir exists),
   plus a download tool button. Settings stay in the right panel. */

const _renderFeatView24 = renderFeatView;
const _featSetPath24 = featSetPath;
const REMOTE_KINDS25 = ['ftp', 'ssh', 'rclone'];

function r25State(tab) {
  if (!tab._r25) {
    tab._r25 = {
      hist: [tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path],
      hi: 0, sel: new Set(), anchor: null,
      sortKey: 'name', sortAsc: true, view: 'list',
      query: '', showHidden: true, items: [],
    };
  }
  return tab._r25;
}
function r25CurPath(tab) {
  return tab.kind === 'rclone' ? (tab.cfg.path || '') : tab.cfg.path;
}
function r25ConnLabel(tab) {
  if (tab.kind === 'rclone') return tab.cfg.remote || 'rclone';
  return (tab.cfg.user ? tab.cfg.user + '@' : '') +
    (tab.cfg.host || '') + (tab.cfg.port ? ':' + tab.cfg.port : '');
}
function r25Entry(tab, b) {
  const ext = b.is_dir ? '' : (b.name.split('.').pop() || '').toLowerCase();
  const sizeNum = typeof b.size === 'number' ? b.size : parseInt(b.size, 10);
  let modified = 0;
  if (b.modified) {
    const s = String(b.modified);
    // MLSD modify=20260101000000
    const m = s.match(/^(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})(\d{2})$/);
    const d = m
      ? new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6])
      : new Date(s);
    if (!isNaN(d)) modified = Math.floor(d.getTime() / 1000);
  }
  return {
    name: b.name, is_dir: !!b.is_dir, ext,
    is_zip: ['zip', 'jar', 'war'].includes(ext),
    is_image: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg'].includes(ext),
    size: isNaN(sizeNum) ? 0 : sizeNum, modified,
    modifiedRaw: b.modified || '',
  };
}
function r25Go(pane, tab, path, pushHist) {
  const st = r25State(tab);
  if (pushHist !== false && path !== r25CurPath(tab)) {
    st.hist = st.hist.slice(0, st.hi + 1);
    st.hist.push(path);
    if (st.hist.length > 50) st.hist = st.hist.slice(-50); // v28 cap
    st.hi = st.hist.length - 1;
  }
  tab.cfg.path = path;
  st.sel.clear(); st.anchor = null; st._limit = 1000;
  st.query = ''; // search is per-folder; clear on navigate
  syncSettingsInputs(pane, tab);
  persistSets();
  refreshFeatView(pane, tab).catch(()=>{});
}
function r25CrumbsHtml(tab) {
  const cur = r25CurPath(tab);
  const root = treeRootPath(tab);
  const rootLabel = tab.kind === 'rclone'
    ? (tab.cfg.remote || 'rclone') : (root === '~' ? '~' : '/');
  let html = `<span class="crumb" data-rcrumb="${esc(root)}">${FEAT_KINDS[tab.kind].icon} ${esc(rootLabel)}</span>`;
  const anc = treeAncestors(tab, cur).slice(1);
  for (const p of anc) {
    const label = p.replace(/\/$/, '').split('/').pop() || p;
    html += `<span class="crumb-sep">›</span>` +
      `<span class="crumb" data-rcrumb="${esc(p)}">${esc(label)}</span>`;
  }
  return html;
}
function r25ToolbarHtml(pane, tab) {
  const st = r25State(tab);
  const sel = st.sel.size > 0;
  const btn = (id, ic, label, dis, on, title) =>
    `<button class="tool ${on ? 'on' : ''}" data-rtool="${id}" ${dis ? 'disabled' : ''}
      title="${esc(title || label)}"><span class="ic">${ic}</span><span class="tool-label">${label}</span></button>`;
  const noBackend = '원격에서는 아직 지원하지 않아요';
  return btn('new', '＋', t('new'), tab.kind !== 'rclone', false,
      tab.kind === 'rclone' ? '새 폴더' : noBackend) +
    btn('cut', '✂️', t('cut'), true, false, noBackend) +
    btn('copy', '⧉', t('copy'), true, false, noBackend) +
    btn('paste', '📋', t('paste'), true, false, noBackend) +
    btn('rename', '✏️', t('rename'), true, false, noBackend) +
    btn('del', '🗑️', t('del'), true, false, noBackend) +
    btn('extract', '📤', t('extract'), true, false, noBackend) +
    btn('download', '⬇️', '다운로드', !sel, false,
      '선택한 항목을 내 폴더로 다운로드') +
    `<span class="spacer"></span>` +
    btn('hidden', '👁️', t('hidden'), false, st.showHidden) +
    btn('view-list', '☰', t('list'), false, st.view === 'list') +
    btn('view-grid', '▦', t('grid'), false, st.view === 'grid');
}
function r25Shell(pane, tab) {
  const st = r25State(tab);
  tab._el.innerHTML = `
  <div class="navbar">
    <button class="nav-back icon-btn" title="Back">←</button>
    <button class="nav-fwd icon-btn" title="Forward">→</button>
    <button class="nav-up icon-btn" title="Up">↑</button>
    <button class="nav-reload icon-btn" title="Reload">⟳</button>
    <div class="crumbs" title="Path">${r25CrumbsHtml(tab)}</div>
    <input class="path-input hidden" spellcheck="false">
    <input class="search" spellcheck="false" placeholder="${t('search')}"
      value="${esc(st.query)}">
    <label class="search-deep-wrap" title="원격은 현재 폴더 안에서만 찾아요"><input type="checkbox" class="search-deep" disabled> <span>${t('deep')}</span></label>
    <button class="preview-toggle icon-btn wide" title="설정 (오른쪽 설정 패널)">⚙ 설정</button>
  </div>
  <div class="main">
    <aside class="sidebar">
      <div class="side-scroll remote-tree-body"></div>
      <button class="settings-btn side-item">⚙ <span>${t('settings')}</span></button>
    </aside>
    <div class="pane-resizer sidebar-resizer" role="separator" aria-orientation="vertical" tabindex="0" title="${t('resizeSidebar')}"></div>
    <section class="center">
      <div class="toolbar"></div>
      <div class="list-head"></div>
      <div class="list-wrap"><div class="list"></div></div>
      <div class="statusbar"><span class="status-left feat-status"></span><span class="spacer"></span><span class="status-git">${esc(r25ConnLabel(tab))}</span></div>
    </section>
  </div>`;
  const q = (s) => tab._el.querySelector(s);
  q('.nav-back').disabled = st.hi <= 0;
  q('.nav-fwd').disabled = st.hi >= st.hist.length - 1;
  q('.nav-back').onclick = () => {
    if (st.hi > 0) { st.hi--; r25Go(pane, tab, st.hist[st.hi], false); }
  };
  q('.nav-fwd').onclick = () => {
    if (st.hi < st.hist.length - 1) {
      st.hi++; r25Go(pane, tab, st.hist[st.hi], false);
    }
  };
  q('.nav-up').onclick = () => {
    const anc = treeAncestors(tab, r25CurPath(tab));
    if (anc.length > 1) r25Go(pane, tab, anc[anc.length - 2]);
  };
  q('.nav-reload').onclick = () => refreshFeatView(pane, tab).catch(()=>{});
  q('.preview-toggle').onclick = () => showFeatSettings(pane, tab);
  q('.settings-btn').onclick = () => showFeatSettings(pane, tab);
  tab._el.querySelectorAll('[data-rcrumb]').forEach((el) => {
    el.onclick = () => r25Go(pane, tab, el.dataset.rcrumb);
  });
  q('.crumbs').onclick = (ev) => {
    if (ev.target.closest('.crumb')) return;
    const input = q('.path-input'), crumbs = q('.crumbs');
    input.value = r25CurPath(tab);
    crumbs.classList.add('hidden'); input.classList.remove('hidden');
    input.focus(); input.select();
    const done = (go) => {
      input.classList.add('hidden'); crumbs.classList.remove('hidden');
      if (go && input.value.trim() !== '') r25Go(pane, tab, input.value.trim());
      else if (go && tab.kind === 'rclone') r25Go(pane, tab, '');
    };
    input.onkeydown = (e) => {
      if (e.key === 'Enter') done(true);
      if (e.key === 'Escape') done(false);
    };
    input.onblur = () => done(false);
  };
  let searchTimer = null;
  q('.search').oninput = () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      st.query = q('.search').value.trim(); st._limit = 1000;
      r25RenderList(pane, tab);
    }, 220);
  };
  // Sidebar resizer: same handle as local.
  const resizer = q('.sidebar-resizer');
  const sidebar = q('.sidebar');
  resizer.onmousedown = (ev) => {
    ev.preventDefault();
    const startX = ev.clientX, startW = sidebar.clientWidth;
    const move = (e) => {
      sidebar.style.width =
        Math.min(420, Math.max(110, startW + (e.clientX - startX))) + 'px';
    };
    const up = () => {
      removeEventListener('mousemove', move);
      removeEventListener('mouseup', up);
    };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  };
  resizer.ondblclick = () => { sidebar.style.width = ''; };
  // Same narrow-column behaviour as the local center.
  const center = q('.center');
  if (window.ResizeObserver) {
    if (tab._r25ro) tab._r25ro.disconnect();
    tab._r25ro = new ResizeObserver(() => {
      const cw = center.clientWidth;
      center.classList.toggle('col-narrow', cw < 560);
      center.classList.toggle('col-tiny', cw < 460);
      center.classList.toggle('col-mini', cw < 370);
    });
    tab._r25ro.observe(center);
  }
  r25RenderToolbar(pane, tab);
}
function r25RenderToolbar(pane, tab) {
  const bar = tab._el && tab._el.querySelector('.toolbar');
  if (!bar) return;
  bar.innerHTML = r25ToolbarHtml(pane, tab);
  const st = r25State(tab);
  bar.querySelectorAll('[data-rtool]').forEach((el) => {
    el.onclick = async () => {
      const id = el.dataset.rtool;
      if (id === 'hidden') { st.showHidden = !st.showHidden; }
      else if (id === 'view-list') st.view = 'list';
      else if (id === 'view-grid') st.view = 'grid';
      else if (id === 'download') { await r25Download(pane, tab, [...st.sel]); return; }
      else if (id === 'new' && tab.kind === 'rclone') {
        promptModal('새 폴더', 'New Folder', async (name) => {
          const path = treeJoin(tab, r25CurPath(tab), name);
          try {
            await invoke('rc_mkdir', { remote: tab.cfg.remote, path });
            refreshFeatView(pane, tab).catch(()=>{});
          } catch (e) { featStatus(pane, tab, String(e)); }
        });
        return;
      } else return;
      r25RenderToolbar(pane, tab);
      r25RenderList(pane, tab);
    };
  });
}
async function r25Download(pane, tab, names) {
  if (!names.length) return;
  const items = tab._items || [];
  featStatus(pane, tab, names.length + '개 다운로드 중…');
  try {
    if (tab.kind === 'rclone') {
      featLog(pane, tab, await invoke('rc_download_paths', {
        remote: tab.cfg.remote, path: tab.cfg.path || '', names,
        localDir: featDownloadDir(tab.cfg), mv: false,
      }));
    } else {
      const remotePaths = names.map((n) => remoteJoin(tab.cfg.path, n));
      featLog(pane, tab, await invoke(tab.kind + '_download_many',
        Object.assign(remoteConn(tab), {
          remotePaths, localDir: featDownloadDir(tab.cfg),
          concurrency: featClampInt(tab.cfg.conc, 1, 16, 8),
        })));
    }
    panes.forEach((p) => { if (p.visible) p.load(); });
  } catch (e) { featStatus(pane, tab, String(e)); }
  void items;
}
function r25Shown(tab) {
  const st = r25State(tab);
  let arr = (tab._items || []).map((b, i) => ({ b, i, e: r25Entry(tab, b) }));
  if (!st.showHidden) arr = arr.filter((x) => !x.b.name.startsWith('.'));
  if (st.query) {
    const q = st.query.toLowerCase();
    arr = arr.filter((x) => x.b.name.toLowerCase().includes(q));
  }
  const key = st.sortKey, dir = st.sortAsc ? 1 : -1;
  arr.sort((a, b2) => {
    if (a.e.is_dir !== b2.e.is_dir) return a.e.is_dir ? -1 : 1;
    let r = 0;
    if (key === 'name') r = a.b.name.localeCompare(b2.b.name, undefined, { numeric: true });
    else if (key === 'size') r = a.e.size - b2.e.size;
    else if (key === 'modified') r = a.e.modified - b2.e.modified;
    else if (key === 'tag') r = (a.e.is_zip ? 'zip' : '').localeCompare(b2.e.is_zip ? 'zip' : '');
    return r * dir;
  });
  return arr;
}
function r25RenderList(pane, tab) {
  const st = r25State(tab);
  const head = tab._el.querySelector('.list-head');
  const list = tab._el.querySelector('.list');
  if (!head || !list) return;
  const shown = r25Shown(tab);
  if (st.view === 'list') {
    head.classList.remove('hidden');
    head.innerHTML = `<span></span>` +
      [['name', t('name'), 'col-name'], ['tag', t('tag'), 'col-tag'],
       ['modified', t('modified'), 'col-date'], ['size', t('size'), 'col-size']]
      .map(([k, label, cls]) =>
        `<span class="${cls}" data-sort="${k}">${label}${st.sortKey === k ? (st.sortAsc ? ' ▴' : ' ▾') : ''}</span>`)
      .join('');
    head.querySelectorAll('[data-sort]').forEach((el) => {
      el.onclick = () => {
        if (st.sortKey === el.dataset.sort) st.sortAsc = !st.sortAsc;
        else { st.sortKey = el.dataset.sort; st.sortAsc = true; }
        st._limit = 1000;
        r25RenderList(pane, tab);
      };
    });
  } else head.classList.add('hidden');
  list.className = st.view === 'grid' ? 'list grid' : 'list';
  // v28: cap rendered remote rows (was: every row + listeners at once).
  // "더 보기" raises the cap; selection no longer re-renders the list.
  const limit = st._limit || 1000;
  const shownSlice = shown.slice(0, limit);
  const moreHtml = shown.length > limit
    ? `<div class="list-more dim" data-r25-more="1">${limit} / ${shown.length} — 눌러서 더 보기</div>` : '';
  if (!shown.length) {
    list.innerHTML = `<div class="dim" style="padding:26px">${t('empty')}</div>`;
  } else if (st.view === 'list') {
    list.innerHTML = shownSlice.map(({ b, i, e }) => `
        <div class="row feat-row ${st.sel.has(b.name) ? 'sel' : ''}" data-i="${i}" draggable="true">
          <input type="checkbox" data-rcheck="${esc(b.name)}" ${st.sel.has(b.name) ? 'checked' : ''}>
          <span class="name" title="${esc(b.name)}"><span class="ficon">${iconFor(e)}</span><span class="name-text">${esc(b.name)}</span></span>
          <span class="col-tag">${e.is_zip ? '<span class="tag">zip</span>' : ''}</span>
          <span class="meta col-date">${e.modified ? fmtDate(e.modified) : '—'}</span>
          <span class="meta col-size">${e.is_dir ? '—' : fmtSize(e.size)}</span>
        </div>`).join('') + moreHtml;
  } else {
    list.innerHTML = shownSlice.map(({ b, i, e }) => `
        <div class="cell feat-row ${st.sel.has(b.name) ? 'sel' : ''}" data-i="${i}" draggable="true" title="${esc(b.name)}">
          <div class="thumb">${iconFor(e)}</div>
          <div class="cname">${esc(b.name)}</div>
        </div>`).join('') + moreHtml;
  }
  const moreEl = list.querySelector('[data-r25-more]');
  if (moreEl) moreEl.onclick = () => { st._limit = limit + 1000; r25RenderList(pane, tab); };
  list.querySelectorAll('.feat-row').forEach((el) => {
    const item = (tab._items || [])[+el.dataset.i];
    if (!item) return;
    el.onclick = (ev) => {
      if (ev.target.dataset && ev.target.dataset.rcheck !== undefined) {
        ev.target.checked ? st.sel.add(item.name) : st.sel.delete(item.name);
        st.anchor = item.name;
      } else if (ev.ctrlKey || ev.metaKey) {
        st.sel.has(item.name) ? st.sel.delete(item.name) : st.sel.add(item.name);
        st.anchor = item.name;
      } else if (ev.shiftKey && st.anchor) {
        const names = shown.map((x) => x.b.name);
        const a = names.indexOf(st.anchor), b2 = names.indexOf(item.name);
        st.sel = new Set(names.slice(Math.min(a, b2), Math.max(a, b2) + 1));
      } else {
        st.sel = new Set([item.name]);
        st.anchor = item.name;
      }
      if (item.is_dir)
        highlightTreePath(tab, treeJoin(tab, r25CurPath(tab), item.name));
      // v28: selection only — sync classes/checkboxes/status in place.
      list.querySelectorAll('.feat-row').forEach((row) => {
        const it = (tab._items || [])[+row.dataset.i];
        if (it) row.classList.toggle('sel', st.sel.has(it.name));
      });
      tab._el.querySelectorAll('.list [data-rcheck]').forEach((cb) => {
        cb.checked = st.sel.has(cb.dataset.rcheck);
      });
      r25RenderToolbar(pane, tab);
      r25RenderStatus(pane, tab, shown.length);
    };
    el.ondblclick = () => {
      if (item.is_dir) r25Go(pane, tab, treeJoin(tab, r25CurPath(tab), item.name));
      else r25Download(pane, tab, [item.name]);
    };
    featRowDrag(el, pane, tab, () => {
      const names = st.sel.has(item.name) && st.sel.size
        ? [...st.sel] : [item.name];
      if (tab.kind === 'rclone') return { kind: 'rclone', names };
      return {
        kind: tab.kind,
        remotePaths: names.map((n) => remoteJoin(tab.cfg.path, n)),
        names,
      };
    });
  });
  r25RenderStatus(pane, tab, shown.length);
}
function r25RenderStatus(pane, tab, shownCount) {
  const st = r25State(tab);
  const selEntries = (tab._items || []).filter((b) => st.sel.has(b.name));
  const selSize = selEntries.reduce(
    (a, b) => a + (b.is_dir ? 0 : r25Entry(tab, b).size), 0);
  const status = tab._el.querySelector('.status-left');
  if (status) status.textContent =
    `${shownCount} ${t('items')}` +
    (selEntries.length
      ? ` · ${selEntries.length} ${t('selected')} · ${fmtSize(selSize)}` : '');
}

/* Tree in the sidebar, same classes as the local sideNode(). */
function r25TreeNodeHtml(tab, node, depth) {
  const st = treeState(tab);
  const cur = r25CurPath(tab);
  const expanded = st.expanded.has(node.path);
  const kids = st.children[node.path];
  let html = `<div class="side-node" style="--depth:${depth}">
      <div class="side-row">
        <button class="tree-toggle" data-remote-toggle="${esc(node.path)}"
          title="${expanded ? t('collapse') : t('expand')}"
          aria-expanded="${expanded}">${expanded ? '▾' : '▸'}</button>
        <button class="side-item ${cur === node.path ? 'on' : ''}"
          data-remote-side="${esc(node.path)}" title="${esc(node.path || '(루트)')}">
          <span class="side-ic">📁</span><span class="side-label">${esc(node.name)}</span></button>
      </div>`;
  if (expanded) {
    html += `<div class="side-children">`;
    if (!kids) html += `<div class="side-note dim">${t('loading')}</div>`;
    else if (!kids.length) html += `<div class="side-note dim">${t('noSub')}</div>`;
    else html += kids.map((k) => depth < 12
      ? r25TreeNodeHtml(tab, k, depth + 1)
      : `<div class="side-note dim">${t('treeMore')}</div>`).join('');
    html += `</div>`;
  }
  return html + `</div>`;
}
renderRemoteTree = function (pane, tab) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  const st = treeState(tab);
  const root = treeRootPath(tab);
  const rootName = tab.kind === 'rclone'
    ? (tab.cfg.remote || '원격') : (root === '~' ? '~ 홈' : '/ 루트');
  box.innerHTML =
    `<div class="side-head">${esc(FEAT_KINDS[tab.kind].label)}</div>` +
    (st.error ? `<div class="side-note err">${esc(st.error)}</div>` : '') +
    r25TreeNodeHtml(tab, { name: rootName, path: root }, 0);
  box.querySelectorAll('[data-remote-toggle]').forEach((btn) => {
    btn.onclick = async (ev) => {
      ev.stopPropagation();
      const path = btn.dataset.remoteToggle;
      if (st.expanded.has(path)) st.expanded.delete(path);
      else {
        st.expanded.add(path);
        renderRemoteTree(pane, tab);
        if (!st.children[path]) {
          try { await treeFetchDirs(pane, tab, path); st.error = ''; }
          catch (e) { st.error = '트리 불러오기 실패: ' + e; }
        }
      }
      if (tab._tree21 !== st) return; // connection changed
      renderRemoteTree(pane, tab);
      scrollTreeToCurrent(tab);
    };
  });
  box.querySelectorAll('[data-remote-side]').forEach((el) => {
    el.onclick = () => {
      const path = el.dataset.remoteSide;
      if (path !== r25CurPath(tab)) r25Go(pane, tab, path);
    };
  });
};
highlightTreePath = function (tab, path) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  box.querySelectorAll('[data-remote-side]').forEach((r) =>
    r.classList.toggle('on', r.dataset.remoteSide === path));
  const cur = box.querySelector('.side-item.on');
  if (cur) cur.scrollIntoView({ block: 'nearest' });
};
scrollTreeToCurrent = function (tab) {
  const box = tab._el && tab._el.querySelector('.remote-tree-body');
  if (!box) return;
  const cur = box.querySelector('.side-item.on');
  if (cur) cur.scrollIntoView({ block: 'nearest' });
};
document.addEventListener('contextmenu', (ev) => {
  const el = ev.target.closest && ev.target.closest('[data-remote-side]');
  if (!el) return;
  const setEl = ev.target.closest('.pane-set');
  const pane = setEl ? panes[+setEl.dataset.set] : null;
  if (!pane || !pane.featTabs) return;
  const tab = featActiveTab(pane);
  if (!tab || !REMOTE_KINDS25.includes(tab.kind)) return;
  ev.preventDefault();
  setActive(pane.idx);
  const path = el.dataset.remoteSide;
  showMenu(ev.clientX, ev.clientY, [
    ['열기 (이 폴더로 이동)', () => r25Go(pane, tab, path)],
    ['트리 펼치기/접기', () => {
      const btn = el.closest('.side-row')
        .querySelector('[data-remote-toggle]');
      if (btn) btn.click();
    }],
    ['새로고침', () => refreshFeatView(pane, tab).catch(()=>{})],
    ['📏 크기 보기', () => window.showSizePopup && showSizePopup({
      x: ev.clientX, y: ev.clientY, name: baseOf(path) || path, path,
      isDir: true, remoteNote: true }).catch(()=>{})],
    '-',
    ['원격 경로 복사', () => {
      const full = tab.kind === 'rclone'
        ? (tab.cfg.remote || '') + (path || '') : path;
      navigator.clipboard.writeText(full).then(() => toast(full)).catch(() => toast(full));
    }],
    ['설정 (오른쪽 패널)', () => showFeatSettings(pane, tab)],
  ]);
});

async function r25Load(pane, tab, gen) {
  gen = featNextGen(tab, gen);
  const st = r25State(tab);
  tab._r25Pane = pane;
  if (st._queryPath !== r25CurPath(tab)) {
    st.query = ''; // arrived in a different folder: clear search
    st._queryPath = r25CurPath(tab);
  }
  if (st.hist[st.hi] !== r25CurPath(tab)) {
    st.hist = st.hist.slice(0, st.hi + 1);
    st.hist.push(r25CurPath(tab));
    if (st.hist.length > 50) st.hist = st.hist.slice(-50);
    st.hi = st.hist.length - 1;
  }
  r25Shell(pane, tab);
  const connected = tab.kind === 'rclone' ? !!tab.cfg.remote : !!tab.cfg.host;
  if (!connected) {
    tab._items = [];
    r25RenderList(pane, tab);
    renderRemoteTree(pane, tab);
    featStatus(pane, tab, tab.kind === 'rclone'
      ? '오른쪽 설정에서 원격을 고르고 “원격 폴더 보기”를 누르세요.'
      : '오른쪽 설정에서 접속 정보를 넣고 “원격 목록”을 누르세요.');
    return;
  }
  const list = tab._el.querySelector('.list');
  if (list) list.innerHTML =
    `<div class="dim" style="padding:26px">${t('loading')}</div>`;
  const items = tab.kind === 'rclone'
    ? await invoke('rc_ls', { remote: tab.cfg.remote, path: tab.cfg.path || '' })
    : await invoke(tab.kind + '_list',
        Object.assign(remoteConn(tab), { path: tab.cfg.path }));
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._items = items || [];
  const known = new Set(tab._items.map((x) => x.name));
  st.sel = new Set([...st.sel].filter((n) => known.has(n)));
  if (st.anchor && !known.has(st.anchor)) st.anchor = null;
  r25RenderList(pane, tab);
  renderRemoteTree(pane, tab);
  syncRemoteTree(pane, tab).catch(()=>{});
}
remoteViewRender = function (pane, tab, gen) { return r25Load(pane, tab, gen); };
rcloneViewRender = function (pane, tab, gen) { return r25Load(pane, tab, gen); };

renderFeatView = function (pane, tab) {
  if (!REMOTE_KINDS25.includes(tab.kind)) {
    _renderFeatView24(pane, tab);
    return;
  }
  r25Load(pane, tab).catch((e) => featStatus(pane, tab, String(e)));
};
featSetPath = function (tab, text) {
  if (tab && REMOTE_KINDS25.includes(tab.kind) && tab._el) {
    const crumbs = tab._el.querySelector('.crumbs');
    if (crumbs) {
      crumbs.innerHTML = r25CrumbsHtml(tab);
      if (tab._r25Pane) crumbs.querySelectorAll('[data-rcrumb]')
        .forEach((el) => {
          el.onclick = () => r25Go(tab._r25Pane, tab, el.dataset.rcrumb);
        });
    }
    const conn = tab._el.querySelector('.status-git');
    if (conn) conn.textContent = r25ConnLabel(tab);
    void text;
    return;
  }
  _featSetPath24(tab, text);
};

window.__feat25 = { r25Entry, r25Shown, r25CrumbsHtml };
