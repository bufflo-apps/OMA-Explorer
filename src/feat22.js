'use strict';
/* v22 (Bufflo 2026-12-22 15:09 KST):
   1. TreeSize settings save as a unified bookmark (scan folder +
      designated pane); clicking it opens TreeSize in that pane and
      scans. (Save box is injected into every feature settings panel
      by feat20; verified for TreeSize in the headless check.)
   2. TreeSize: folder tree (left) and file list (right) both show
      size AND % of the scan-root total, with a bar. Same layout as
      the local explorer: tree left, list right.
   3. Pane "set1..set4" labels removed (they were Muse's names;
      not needed). Pane numbers appear only where a designated pane
      is chosen (bookmark save/list).
   4. SSH/FTP/rclone folder tree on the LEFT, same function/design
      as the local explorer (feat21 split order + style.css). */

/* % of scan total. Pure helper, unit-checked headlessly. */
function tsPct(size, total) {
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.max(0, (size || 0) / total * 100));
}
function tsPctText(size, total) {
  const p = tsPct(size, total);
  if (p > 0 && p < 0.05) return '<0.1%';
  return p.toFixed(1) + '%';
}
function tsBarHtml(size, total) {
  const w = tsPct(size, total);
  return `<div class="ts-bar"><i style="width:${w ? Math.max(0.5, w) : 0}%"></i></div>`;
}
function tsSortedKids(node) {
  return (node.children || []).slice()
    .sort((a, b) => (b.size || 0) - (a.size || 0));
}

/* Folder tree node (dirs only). % is of the scan ROOT total. */
function tsTreeNodeHtml(node, total, depth, tab) {
  const kids = tsSortedKids(node).filter((c) => c.is_dir).slice(0, 80);
  const expanded = tab._tsExpanded.has(node.path);
  const indent = Math.min(depth, 8) * 14;
  let html = `<div class="ts-node" style="margin-left:${indent}px">
    <div class="ts-row feat-row ${tab._tsSel === node.path ? 'on' : ''}"
      draggable="true" data-ts-path="${esc(node.path || '')}" data-ts-dir="1"
      title="${esc(node.path || '')}">
      ${kids.length
        ? `<button class="ts-toggle" type="button" data-ts-toggle="${esc(node.path)}">${expanded ? '▾' : '▸'}</button>`
        : '<span class="ts-toggle-empty"></span>'}
      <span class="ts-name">${panelIconHTML('folder', '📁')}<span>${esc(node.name)}</span></span>
      <b class="ts-size">${fmtSize(node.size)}</b>
      <span class="ts-pct">${tsPctText(node.size, total)}</span>
    </div>
    ${tsBarHtml(node.size, total)}`;
  if (kids.length && expanded) {
    html += `<div class="ts-kids">${kids
      .map((c) => tsTreeNodeHtml(c, total, depth + 1, tab)).join('')}</div>`;
  }
  return html + '</div>';
}

/* Right side: items of the selected folder, size + % of total. */
function tsFilesHtml(node, total) {
  const items = tsSortedKids(node).slice(0, 200);
  if (!items.length) return '<p class="hint">이 폴더에 표시할 항목이 없어요.</p>';
  return items.map((c) => `
    <div class="ts-node">
      <div class="ts-row feat-row" draggable="true"
        data-ts-path="${esc(c.path || '')}" data-ts-dir="${c.is_dir ? 1 : 0}"
        title="${esc(c.path || '')}">
        <span class="ts-toggle-empty"></span>
        <span class="ts-name">${panelIconHTML(
          c.is_dir ? 'folder' : (c.name.split('.').pop() || 'file'),
          c.is_dir ? '📁' : '📄')}<span>${esc(c.name)}</span></span>
        <b class="ts-size">${fmtSize(c.size)}</b>
        <span class="ts-pct">${tsPctText(c.size, total)}</span>
      </div>
      ${tsBarHtml(c.size, total)}
    </div>`).join('');
}

function tsFindNode(root, path) {
  if (!root) return null;
  if (root.path === path) return root;
  for (const c of root.children || []) {
    const hit = tsFindNode(c, path);
    if (hit) return hit;
  }
  return null;
}
function tsExpandAncestors(tab, root, path) {
  const walk = (node, trail) => {
    if (node.path === path) { trail.forEach((p) => tab._tsExpanded.add(p)); return true; }
    for (const c of node.children || []) {
      if (c.is_dir && walk(c, trail.concat(node.path))) return true;
    }
    return false;
  };
  walk(root, []);
}

/* TreeSize view (v22 override): tree left, files right, % of total. */
async function treesizeViewRender(pane, tab, gen) {
  const scanPath = (tab.cfg.path || '').trim();
  if (tab._tsScanPromise && tab._tsScanPath === scanPath)
    return tab._tsScanPromise;
  tab._tsScanPath = scanPath;
  const run = treesizeViewRenderInner(pane, tab, gen)
    .finally(() => { if (tab._tsScanPromise === run) tab._tsScanPromise = null; });
  tab._tsScanPromise = run;
  return run;
}
async function treesizeViewRenderInner(pane, tab, gen) {
  gen = featNextGen(tab, gen);
  const body = tab._el.querySelector('.feat-body');
  const path = (tab.cfg.path || '').trim();
  if (!path) {
    body.innerHTML = '<p class="hint">오른쪽 설정에서 폴더를 넣고 스캔하세요. ' +
      '설정 아래 “이 설정을 북마크로 저장”으로 북마크도 저장할 수 있어요.</p>';
    return;
  }
  body.innerHTML = '<p class="hint">스캔 중…</p>';
  const root = await invoke('treesize_scan', { path });
  if (featGenStale(tab, gen) || !tab._el.isConnected) return;
  tab._tsRoot = root;
  // Default expansion only on the first draw for this root, so a
  // rescan does not undo folders the user collapsed.
  if (tab._tsDrawnRoot !== root.path) {
    tab._tsDrawnRoot = root.path;
    tab._tsExpanded = new Set([root.path]);
    tsSortedKids(root).filter((c) => c.is_dir)
      .forEach((c) => tab._tsExpanded.add(c.path));
  }
  if (!tab._tsExpanded) tab._tsExpanded = new Set([root.path]);
  if (!tab._tsSel || !tsFindNode(root, tab._tsSel)) tab._tsSel = root.path;
  const total = root.size || 0;
  featSetPath(tab, `${root.path} — 전체 ${fmtSize(total)} (100%)`);
  const draw = () => {
    const sel = tsFindNode(root, tab._tsSel) || root;
    body.innerHTML = `<div class="ts-split">
      <div class="ts-tree-col">
        <div class="ts-col-head">📂 폴더 트리 · 전체 대비 %</div>
        <div class="ts-tree feat-ts">${tsTreeNodeHtml(root, total, 0, tab)}</div>
      </div>
      <div class="ts-file-col">
        <div class="ts-col-head">📄 ${esc(sel.name)} 안의 파일·폴더 · 전체 대비 %</div>
        <div class="ts-files">${tsFilesHtml(sel, total)}</div>
      </div>
    </div>`;
    hydratePanelIcons(body);
    body.querySelectorAll('.ts-row[data-ts-path]').forEach((el) => {
      featRowDrag(el, pane, tab, () => ({ kind: 'local', paths: [el.dataset.tsPath] }));
      el.addEventListener('click', (e) => {
        const toggle = e.target.closest('[data-ts-toggle]');
        if (toggle) {
          const p = toggle.dataset.tsToggle;
          if (tab._tsExpanded.has(p)) tab._tsExpanded.delete(p);
          else tab._tsExpanded.add(p);
          draw();
          return;
        }
        const node = tsFindNode(root, el.dataset.tsPath);
        if (node && node.is_dir) {
          tab._tsSel = node.path;
          tab._tsExpanded.add(node.path);
          // Selecting in the tree must not change the scan root in
          // settings/bookmark; double-click rescans from a folder.
          draw();
          const on = body.querySelector('.ts-tree .ts-row.on');
          if (on) on.scrollIntoView({ block: 'nearest' });
          featStatus(pane, tab,
            `${node.path} — ${fmtSize(node.size)} · 전체의 ${tsPctText(node.size, total)}`);
        } else if (node) {
          featStatus(pane, tab,
            `${node.path} — ${fmtSize(node.size)} · 전체의 ${tsPctText(node.size, total)}`);
        }
      });
      el.addEventListener('dblclick', () => {
        const node = tsFindNode(root, el.dataset.tsPath);
        if (node && node.is_dir) {
          tab.cfg.path = node.path;
          tab._tsSel = node.path;
          syncSettingsInputs(pane, tab);
          refreshFeatView(pane, tab).catch(()=>{});
        }
      });
    });
  };
  draw();
  featStatus(pane, tab,
    '왼쪽 폴더 트리 · 오른쪽 파일 목록, 둘 다 전체 대비 %예요. ' +
    '폴더를 누르면 오른쪽이 그 폴더로 바뀌고, 행은 다른 창으로 드래그해 복사(Shift=이동)할 수 있어요.');
}

/* Remote tree rows: same right-click as the local tree. */
document.addEventListener('contextmenu', (ev) => {
  const row = ev.target.closest && ev.target.closest('.rtree-row[data-tree-path]');
  if (!row) return;
  const setEl = ev.target.closest('.pane-set');
  const pane = setEl ? panes[+setEl.dataset.set] : null;
  if (!pane || !pane.featTabs) return;
  const tab = featActiveTab(pane);
  if (!tab || !['ftp', 'ssh', 'rclone'].includes(tab.kind)) return;
  ev.preventDefault();
  setActive(pane.idx);
  if (typeof markCtxSelected === 'function') markCtxSelected(row);
  const path = row.dataset.treePath;
  const go = () => {
    if (typeof r25Go === 'function') { r25Go(pane, tab, path); return; }
    tab.cfg.path = path;
    syncSettingsInputs(pane, tab);
    persistSets();
    refreshFeatView(pane, tab).catch(()=>{});
  };
  showMenu(ev.clientX, ev.clientY, [
    ['열기 (이 폴더로 이동)', go],
    ['트리 펼치기/접기', () => {
      const btn = row.querySelector('[data-tree-toggle]');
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

window.__feat22 = { tsPct, tsPctText, tsFindNode };
