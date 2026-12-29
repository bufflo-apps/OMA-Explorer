'use strict';
/* v26 (Bufflo 2026-12-22 15:46 KST): TreeSize first open was very
   slow because the whole tree was scanned synchronously before
   anything showed. Now: the tab renders immediately, the scan runs
   in the background with progress + cancel, finished top-level
   folders appear as partial results, and the previous scan result
   (disk cache) shows instantly on reopen with a manual rescan
   button (auto-rescan stays off). Plus: hover a file/folder and
   wait ~800ms to see its size in the hover popup (folder size is
   computed in the background, cached, cancelled when the mouse
   leaves), and a right-click "크기 보기" size popup. */

const sizeCache26 = new Map(); // path -> {stats, at}
let sizePopJob = null;
let sizePopGen = 0;

function fmtCount26(n) {
  return Number(n || 0).toLocaleString('ko-KR');
}
function sizeText26(stats) {
  if (!stats) return '';
  let s = fmtSize(stats.size);
  if (stats.is_dir)
    s += ` · 파일 ${fmtCount26(stats.files)}개 · 폴더 ${fmtCount26(stats.dirs)}개`;
  if (stats.errors) s += ` · 못 읽은 곳 ${fmtCount26(stats.errors)}곳`;
  if (stats.cached) s += ' · 캐시';
  return s;
}

/* Poll a background size job until done/cancelled/error.
   onProgress(status) may return false to stop polling (and cancel). */
async function pollSizeJob26(jobId, onProgress) {
  for (;;) {
    const st = await invoke('size_job_status', { jobId });
    if (onProgress && onProgress(st) === false) {
      try { await invoke('size_job_cancel', { jobId }); } catch (e) {}
      return Object.assign({}, st, { state: 'cancelled' });
    }
    if (st.state !== 'running') return st;
    await new Promise((r) => setTimeout(r, 300));
  }
}
async function pathSize26(path, onProgress) {
  const hit = sizeCache26.get(path);
  if (hit && Date.now() - hit.at < 600000)
    return Object.assign({}, hit.stats, { cached: true });
  const jobId = await invoke('path_size_start', { path });
  const st = await pollSizeJob26(jobId, onProgress);
  if (st.state === 'done' && st.path_result) {
    sizeCache26.set(path, { stats: st.path_result, at: Date.now() });
    // v28: cap the hover-size cache (oldest first out).
    while(sizeCache26.size > 300) sizeCache26.delete(sizeCache26.keys().next().value);
    return st.path_result;
  }
  if (st.state === 'cancelled') return null;
  throw new Error(st.error || '크기 계산 실패');
}

/* ---------- right-click "크기 보기" popup ---------- */
function sizePopEl26() {
  let el = document.getElementById('size-pop');
  if (!el) {
    el = document.createElement('div');
    el.id = 'size-pop';
    el.className = 'hidden';
    document.body.appendChild(el);
  }
  return el;
}
function hideSizePop26() {
  sizePopGen++; // invalidate any in-flight popup computation
  if (sizePopJob) {
    invoke('size_job_cancel', { jobId: sizePopJob }).catch(() => {});
    sizePopJob = null;
  }
  sizePopEl26().classList.add('hidden');
}
window.hideSizePop = hideSizePop26;
/* opts: {x,y,name,path,isDir,knownSize,total,remoteNote} */
async function showSizePopup(opts) {
  hideHoverInfo();
  const gen = ++sizePopGen;
  const el = sizePopEl26();
  const totalRow = (size) => (opts.total > 0 && size !== null && size !== undefined)
    ? `<b>전체 대비</b><span>${tsPctText(size, opts.total)}</span>` : '';
  const draw = (bodyHtml, showCancel) => {
    if (gen !== sizePopGen) return;
    el.innerHTML = `<div class="size-pop-head"><b>📏 ${esc(opts.name || baseOf(opts.path || ''))}</b>
        <button class="size-pop-close" type="button">✕</button></div>
      <div class="kv hover-kv">${bodyHtml}</div>
      ${showCancel ? '<div class="size-pop-btns"><button class="size-pop-cancel" type="button">계산 취소</button></div>' : ''}`;
    el.classList.remove('hidden');
    const r = el.getBoundingClientRect();
    el.style.left = Math.max(4, Math.min(opts.x + 14, innerWidth - r.width - 8)) + 'px';
    el.style.top = Math.max(4, Math.min(opts.y + 14, innerHeight - r.height - 8)) + 'px';
    el.querySelector('.size-pop-close').onclick = hideSizePop26;
    const cancel = el.querySelector('.size-pop-cancel');
    if (cancel) cancel.onclick = () => {
      if (sizePopJob) invoke('size_job_cancel', { jobId: sizePopJob }).catch(() => {});
    };
  };
  const pathRow = `<b>경로</b><span>${esc(opts.path || '')}</span>`;
  if (opts.remoteNote) {
    draw(`<b>크기</b><span>${opts.isDir
      ? '원격 폴더 전체 크기는 계산하지 않아요'
      : esc(fmtSize(opts.knownSize || 0))}</span>${pathRow}`, false);
    return;
  }
  if (!opts.isDir && opts.knownSize !== null && opts.knownSize !== undefined) {
    draw(`<b>크기</b><span class="size-pop-big">${esc(fmtSize(opts.knownSize))}</span>
      ${totalRow(opts.knownSize)}${pathRow}`, false);
    return;
  }
  const hit = sizeCache26.get(opts.path);
  if (hit && Date.now() - hit.at < 600000) {
    const st = Object.assign({}, hit.stats, { cached: true });
    draw(`<b>크기</b><span class="size-pop-big">${esc(sizeText26(st))}</span>
      ${totalRow(st.size)}${pathRow}`, false);
    return;
  }
  draw(`<b>크기</b><span>계산 중…</span>${pathRow}`, true);
  try {
    const jobId = await invoke('path_size_start', { path: opts.path });
    if (gen !== sizePopGen) {
      invoke('size_job_cancel', { jobId }).catch(() => {});
      return;
    }
    sizePopJob = jobId;
    const st = await pollSizeJob26(jobId, (s) => {
      if (gen !== sizePopGen || el.classList.contains('hidden')) return false;
      draw(`<b>크기</b><span>계산 중… 지금까지 ${esc(fmtSize(s.bytes))} ·
        파일 ${fmtCount26(s.files)}개 · 폴더 ${fmtCount26(s.dirs)}개</span>
        ${s.current ? `<b>지금</b><span>${esc(s.current)}</span>` : ''}${pathRow}`, true);
      return true;
    });
    if (sizePopJob === jobId) sizePopJob = null;
    if (gen !== sizePopGen || el.classList.contains('hidden')) return;
    if (st.state === 'done' && st.path_result) {
      sizeCache26.set(opts.path, { stats: st.path_result, at: Date.now() });
      while(sizeCache26.size > 300) sizeCache26.delete(sizeCache26.keys().next().value);
      draw(`<b>크기</b><span class="size-pop-big">${esc(sizeText26(st.path_result))}</span>
        ${totalRow(st.path_result.size)}${pathRow}`, false);
    } else if (st.state === 'cancelled') {
      draw(`<b>크기</b><span>계산을 취소했어요 (지금까지 ${esc(fmtSize(st.bytes))})</span>${pathRow}`, false);
    } else {
      draw(`<b>크기</b><span>계산 실패: ${esc(st.error || '')}</span>${pathRow}`, false);
    }
  } catch (e) {
    if (gen === sizePopGen)
      draw(`<b>크기</b><span>계산 실패: ${esc(String(e))}</span>${pathRow}`, false);
  }
}
window.showSizePopup = showSizePopup;
document.addEventListener('mousedown', (ev) => {
  const el = document.getElementById('size-pop');
  if (el && !el.classList.contains('hidden') && !el.contains(ev.target))
    hideSizePop26();
}, true);
document.addEventListener('contextmenu', (ev) => {
  window.__lastCtx26 = { x: ev.clientX, y: ev.clientY };
}, true);
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape') hideSizePop26();
});

/* ---------- hover: folder size after the wait ---------- */
const _hoverForLocal25 = hoverForLocal;
hoverForLocal = async function (path, entry, x, y, seq) {
  const base = entry ? {
    name: entry.name, path: entry.path, is_dir: entry.is_dir,
    is_zip: entry.is_zip, is_image: entry.is_image,
    is_symlink: entry.is_symlink, size: entry.size,
    modified: entry.modified, items: null,
  } : { name: baseOf(path), path, is_dir: true, size: 0, modified: 0, items: null };
  const drawWith = (info, thumb, sizeHtml) => {
    const kind = info.is_dir ? '폴더'
      : (info.is_zip ? 'zip' : info.is_image ? '이미지' : '파일');
    showHoverHTML(`${thumb ? `<img class="hover-thumb" src="${thumb}" alt="">` : ''}
      <div class="hover-name">${esc(info.name)}</div>
      <div class="kv hover-kv">${hoverRows([
        ['종류', kind + (info.is_symlink ? ' · 심볼릭 링크' : '')],
      ])}<b>크기</b><span class="hover-size">${sizeHtml}</span>${hoverRows([
        ['항목', info.is_dir && info.items !== null && info.items !== undefined
          ? `${info.items}${info.items_capped ? '개 이상' : '개'}` : ''],
        ['이미지 크기', info.image_width ? `${info.image_width}×${info.image_height}` : ''],
        ['수정일', info.modified ? fmtDate(info.modified) : ''],
        ['권한', info.permissions],
        ['소유자', info.owner],
        ['경로', info.path],
      ])}</div>`, x, y);
  };
  let info = base;
  drawWith(info, '', info.is_dir || info.size === null || info.size === undefined
    ? '계산 중…' : esc(fmtSize(info.size)));
  try {
    info = Object.assign({}, base, await invoke('file_info', { path }));
  } catch (e) { /* keep basic info */ }
  if (seq !== hoverSeq || !hoverEl) return;
  let thumb = '';
  if (info.image_width || (entry && entry.is_image)) {
    try { thumb = await invoke('thumbnail', { path, size: 192 }); } catch (e) {}
  }
  if (seq !== hoverSeq || !hoverEl) return;
  if (!info.is_dir) {
    drawWith(info, thumb, esc(fmtSize(info.size)));
    return;
  }
  const hit = sizeCache26.get(path);
  if (hit && Date.now() - hit.at < 600000) {
    drawWith(info, thumb,
      esc(sizeText26(Object.assign({}, hit.stats, { cached: true }))));
    return;
  }
  drawWith(info, thumb, '계산 중…');
  try {
    const stats = await pathSize26(path, (s) => {
      if (seq !== hoverSeq || !hoverEl) return false; // mouse left: cancel
      const el = document.querySelector('#hover-info .hover-size');
      if (el) el.textContent =
        `계산 중… 지금까지 ${fmtSize(s.bytes)} · 파일 ${fmtCount26(s.files)}개`;
      return true;
    });
    if (!stats || seq !== hoverSeq || !hoverEl) return;
    drawWith(info, thumb, esc(sizeText26(stats)));
  } catch (e) {
    if (seq === hoverSeq && hoverEl)
      drawWith(info, thumb, '계산 실패: ' + esc(String(e)));
  }
};
void _hoverForLocal25;

/* ---------- TreeSize: instant shell, cache, background scan ---------- */
function tsDraw26(pane, tab, root, headHtml) {
  const body = tab._el.querySelector('.feat-body');
  // Default expansion only on the first draw for this root; later
  // draws (toggle/select/partial/rescan) keep the user's collapse.
  if (tab._tsDrawnRoot !== root.path) {
    tab._tsDrawnRoot = root.path;
    tab._tsExpanded = new Set([root.path]);
    tsSortedKids(root).filter((c) => c.is_dir)
      .forEach((c) => tab._tsExpanded.add(c.path));
  }
  if (!tab._tsExpanded) tab._tsExpanded = new Set([root.path]);
  if (!tab._tsSel || !tsFindNode(root, tab._tsSel)) tab._tsSel = root.path;
  tab._tsRoot = root;
  const total = root.size || 0;
  const sel = tsFindNode(root, tab._tsSel) || root;
  body.innerHTML = `${headHtml || ''}
    <div class="ts-split">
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
  wireTsHead26(pane, tab);
  body.querySelectorAll('.ts-row[data-ts-path]').forEach((el) => {
    featRowDrag(el, pane, tab, () => ({ kind: 'local', paths: [el.dataset.tsPath] }));
    el.addEventListener('click', (e) => {
      const toggle = e.target.closest('[data-ts-toggle]');
      if (toggle) {
        const p = toggle.dataset.tsToggle;
        if (tab._tsExpanded.has(p)) tab._tsExpanded.delete(p);
        else tab._tsExpanded.add(p);
        tsDraw26(pane, tab, root, headHtml);
        return;
      }
      const node = tsFindNode(root, el.dataset.tsPath);
      if (node && node.is_dir) {
        tab._tsSel = node.path;
        tab._tsExpanded.add(node.path);
        tsDraw26(pane, tab, root, headHtml);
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
        tab._tsForce = true;
        syncSettingsInputs(pane, tab);
        refreshFeatView(pane, tab).catch(()=>{});
      }
    });
  });
}
function tsHead26(kind, text) {
  if (kind === 'cache')
    return `<div class="ts-scan-head"><span>🕘 ${esc(text)}</span>
      <button type="button" class="ts-rescan">다시 스캔</button></div>`;
  if (kind === 'running')
    return `<div class="ts-scan-head"><span class="ts-progress">⏳ ${esc(text)}</span>
      <button type="button" class="ts-cancel">스캔 취소</button></div>`;
  return `<div class="ts-scan-head"><span>${esc(text)}</span>
    <button type="button" class="ts-rescan">다시 스캔</button></div>`;
}
function wireTsHead26(pane, tab) {
  const body = tab._el.querySelector('.feat-body');
  const rescan = body.querySelector('.ts-rescan');
  if (rescan) rescan.onclick = () => {
    tab._tsForce = true;
    refreshFeatView(pane, tab).catch(()=>{});
  };
  const cancel = body.querySelector('.ts-cancel');
  if (cancel) cancel.onclick = () => {
    if (tab._tsJobId)
      invoke('size_job_cancel', { jobId: tab._tsJobId }).catch(() => {});
  };
  const refresh = tab._el.querySelector('.feat-refresh');
  if (refresh) refresh.onclick = () => {
    tab._tsForce = true;
    refreshFeatView(pane, tab).catch(()=>{});
  };
}
treesizeViewRender = async function (pane, tab, gen) {
  const body = tab._el.querySelector('.feat-body');
  const path = (tab.cfg.path || '').trim();
  if (!path) {
    body.innerHTML = '<p class="hint">오른쪽 설정에서 폴더를 넣고 스캔하세요. ' +
      '설정 아래 “이 설정을 북마크로 저장”으로 북마크도 저장할 수 있어요.</p>';
    return;
  }
  if (tab._tsRunning && tab._tsScanPath === path && !tab._tsForce)
    return tab._tsRunning;
  const tsGen = (tab._tsGen = (tab._tsGen || 0) + 1);
  const force = !!tab._tsForce;
  tab._tsForce = false;
  tab._tsScanPath = path;
  // Immediate shell: the tab is usable before any scan finishes.
  body.innerHTML = tsHead26('running', `스캔 준비 중… ${path}`) +
    '<p class="hint">폴더 크기를 백그라운드에서 계산해요. ' +
    '끝난 폴더부터 아래에 나타나요.</p>';
  wireTsHead26(pane, tab);
  featSetPath(tab, path);
  const run = (async () => {
    const stale = () => tsGen !== tab._tsGen || !tab._el.isConnected;
    if (!force) {
      try {
        const cache = await invoke('treesize_cache_load', { path });
        if (stale()) return;
        if (cache && cache.root) {
          const when = cache.saved_at
            ? new Date(cache.saved_at * 1000).toLocaleString('ko-KR') : '';
          featSetPath(tab,
            `${cache.root.path} — 전체 ${fmtSize(cache.root.size)} (100%)`);
          tsDraw26(pane, tab, cache.root, tsHead26('cache',
            `이전 스캔 결과예요 (${when}). 자동 재스캔은 안 해요.`));
          featStatus(pane, tab,
            '이전 스캔 결과를 바로 보여줘요. 최신 크기는 “다시 스캔”을 누르세요.');
          return;
        }
      } catch (e) { /* no cache: scan below */ }
    }
    let jobId;
    try {
      jobId = await invoke('treesize_scan_start', { path });
      if (stale()) {
        invoke('size_job_cancel', { jobId }).catch(() => {});
        return;
      }
    } catch (e) {
      if (stale()) return;
      body.innerHTML = tsHead26('done', '스캔 실패: ' + String(e));
      wireTsHead26(pane, tab);
      featStatus(pane, tab, String(e));
      return;
    }
    tab._tsJobId = jobId;
    let lastPartialKids = -1;
    let st;
    try {
      st = await pollSizeJob26(jobId, (s) => {
      if (stale()) return false;
      const head = tsHead26('running',
        `스캔 중… 파일 ${fmtCount26(s.files)}개 · 폴더 ${fmtCount26(s.dirs)}개 · ` +
        `지금까지 ${fmtSize(s.bytes)}${s.current ? ' · ' + s.current : ''}`);
      const partial = s.partial;
      const kids = partial ? (partial.children || []).length : 0;
      if (partial && kids !== lastPartialKids) {
        lastPartialKids = kids;
        tsDraw26(pane, tab, partial, head);
      } else {
        const prog = body.querySelector('.ts-progress');
        if (prog) {
          prog.textContent = head.replace(/<[^>]+>/g, '');
          wireTsHead26(pane, tab);
        } else if (!partial) {
          body.innerHTML = head +
            '<p class="hint">폴더 크기를 백그라운드에서 계산해요. ' +
            '끝난 폴더부터 아래에 나타나요.</p>';
          wireTsHead26(pane, tab);
        }
      }
      featStatus(pane, tab,
        `스캔 중… 파일 ${fmtCount26(s.files)}개 · ${fmtSize(s.bytes)} (취소할 수 있어요)`);
      return true;
      });
    } catch (e) {
      if (tab._tsJobId === jobId) tab._tsJobId = null;
      if (!stale()) {
        body.innerHTML = tsHead26('done', '스캔 실패: ' + String(e));
        wireTsHead26(pane, tab);
        featStatus(pane, tab, '스캔 실패: ' + String(e));
      }
      return;
    }
    if (tab._tsJobId === jobId) tab._tsJobId = null;
    if (stale()) return;
    if (st.state === 'done' && st.result) {
      featSetPath(tab, `${st.result.path} — 전체 ${fmtSize(st.result.size)} (100%)`);
      tsDraw26(pane, tab, st.result, tsHead26('done',
        `스캔 완료 · 파일 ${fmtCount26(st.files)}개 · 폴더 ${fmtCount26(st.dirs)}개` +
        (st.errors ? ` · 못 읽은 곳 ${fmtCount26(st.errors)}곳` : '')));
      featStatus(pane, tab,
        '왼쪽 폴더 트리 · 오른쪽 파일 목록, 둘 다 전체 대비 %예요. ' +
        '행에 마우스를 올리고 기다리거나 우클릭 “크기 보기”로 크기를 볼 수 있어요.');
    } else if (st.state === 'cancelled') {
      const partial = st.partial || tab._tsRoot;
      if (partial) {
        tsDraw26(pane, tab, partial, tsHead26('done',
          `스캔을 취소했어요. 끝난 폴더까지만 보여줘요 (지금까지 ${fmtSize(st.bytes)}).`));
      } else {
        body.innerHTML = tsHead26('done', '스캔을 취소했어요.');
        wireTsHead26(pane, tab);
      }
      featStatus(pane, tab, '스캔 취소됨');
    } else {
      body.innerHTML = tsHead26('done', '스캔 실패: ' + (st.error || st.state));
      wireTsHead26(pane, tab);
      featStatus(pane, tab, '스캔 실패: ' + (st.error || st.state));
    }
  })();
  const wrapped = run.finally(() => {
    if (tab._tsRunning === wrapped) tab._tsRunning = null;
  });
  tab._tsRunning = wrapped;
  return wrapped;
};

window.__feat26 = { pathSize26, sizeText26, showSizePopup, sizeCache26 };
