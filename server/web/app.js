const state = {
  token: localStorage.getItem('read_token') || '',
  books: [],
  excluded: [],
  shelves: [],
  folders: [],
  items: [],
  activeShelfId: null,
  editing: null,
};

const $ = (id) => document.getElementById(id);

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (s) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[s]));
}

function toast(message) {
  const el = $('toast');
  el.textContent = message;
  el.classList.add('show');
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.remove('show'), 2600);
}

function fmtDuration(ms) {
  const totalMinutes = Math.round((ms || 0) / 60000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  return hours ? `${hours} 小时 ${minutes} 分钟` : `${minutes} 分钟`;
}

async function api(path, options = {}) {
  const headers = Object.assign({}, options.headers || {});
  if (state.token) headers.Authorization = `Bearer ${state.token}`;
  const res = await fetch(`/api/v1${path}`, Object.assign({}, options, { headers }));
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const type = res.headers.get('content-type') || '';
  return type.includes('application/json') ? res.json() : res;
}

async function pushSync(payload) {
  return api('/sync/push', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload),
  });
}

function bookCover(book) {
  return book.has_cover
    ? `<img src="/api/v1/books/${encodeURIComponent(book.fingerprint)}/cover" alt="" loading="lazy" />`
    : escapeHtml(book.format.toUpperCase());
}

async function loadBooks(query = '') {
  const url = query ? `/books?q=${encodeURIComponent(query)}` : '/books';
  state.books = await api(url);
  renderBooks();
}

function renderBooks() {
  const grid = $('grid');
  if (!state.books.length) {
    grid.innerHTML = '';
    $('status').textContent = '书库为空：上传 EPUB/TXT 或把文件放进 /books 后扫描。';
    return;
  }
  $('status').textContent = `共 ${state.books.length} 本书`;
  grid.innerHTML = state.books.map((book) => `
    <div class="card" data-fp="${escapeHtml(book.fingerprint)}">
      <div class="cover">${bookCover(book)}</div>
      <div class="title">${escapeHtml(book.title)}</div>
      <div class="meta">${escapeHtml(book.author || '未知作者')} · ${book.format.toUpperCase()} · ${(book.file_size / 1024).toFixed(0)} KB</div>
      <div><span class="badge ${book.source_kind === 'upload' ? 'upload' : ''}">${book.source_kind === 'upload' ? '已上传' : '只读书库'}</span></div>
    </div>
  `).join('');
  grid.querySelectorAll('.card').forEach((card) => {
    card.addEventListener('click', () => openDrawer(card.dataset.fp));
  });
}

async function loadExcluded() {
  state.excluded = await api('/excluded');
  $('excludedCount').textContent = state.excluded.length;
  $('excludedList').innerHTML = state.excluded.length
    ? state.excluded.map((item) => `
      <div class="row">
        <span class="grow" title="${escapeHtml(item.file_path)}">${escapeHtml(item.title)}</span>
        <span class="meta">${escapeHtml(item.file_path)}</span>
        <button class="ghost" data-restore="${escapeHtml(item.fingerprint)}">恢复</button>
      </div>`).join('')
    : '<p class="status">暂无被忽略的书籍。</p>';
  $('excludedList').querySelectorAll('[data-restore]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      try {
        await api(`/books/${encodeURIComponent(btn.dataset.restore)}/restore`, { method: 'POST' });
        toast('已恢复，重新扫描后重新入库');
        await Promise.all([loadExcluded(), scanLibrary()]);
      } catch (err) { toast(`恢复失败：${err.message}`); }
    });
  });
}

async function scanLibrary() {
  $('scanBtn').disabled = true;
  $('status').textContent = '正在扫描 /books 与 /data/uploads ...';
  try {
    const report = await api('/books/scan', { method: 'POST' });
    $('status').textContent = `扫描完成：发现 ${report.scanned}，入库 ${report.indexed}，忽略 ${report.excluded}，失败 ${report.failed}`;
    await loadBooks($('search').value);
  } catch (err) {
    $('status').textContent = `扫描失败：${err.message}`;
  } finally {
    $('scanBtn').disabled = false;
  }
}

async function uploadFiles(files) {
  for (const file of files) {
    const form = new FormData();
    form.append('file', file, file.name);
    try {
      const result = await api('/books/upload', { method: 'POST', body: form });
      toast(result.deduplicated ? `${file.name} 已存在（rf1 去重）` : `${file.name} 上传成功`);
    } catch (err) {
      toast(`${file.name} 上传失败：${err.message}`);
    }
  }
  await loadBooks($('search').value);
}

function openDrawer(fingerprint) {
  const book = state.books.find((item) => item.fingerprint === fingerprint);
  if (!book) return;
  state.editing = book;
  $('drawer').hidden = false;
  $('drawerCover').innerHTML = bookCover(book);
  $('editTitle').value = book.title || '';
  $('editAuthor').value = book.author || '';
  $('editDescription').value = book.description || '';
  $('editLanguage').value = book.language || '';
  $('drawerMeta').textContent = `${book.fingerprint} · ${book.file_path}`;
}

function closeDrawer() {
  $('drawer').hidden = true;
  state.editing = null;
}

async function saveBook() {
  const book = state.editing;
  if (!book) return;
  try {
    await api(`/books/${encodeURIComponent(book.fingerprint)}`, {
      method: 'PATCH',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        title: $('editTitle').value,
        author: $('editAuthor').value,
        description: $('editDescription').value,
        language: $('editLanguage').value,
      }),
    });
    toast('已保存');
    closeDrawer();
    await loadBooks($('search').value);
  } catch (err) { toast(`保存失败：${err.message}`); }
}

async function uploadCover(file) {
  const book = state.editing;
  if (!book || !file) return;
  try {
    await api(`/books/${encodeURIComponent(book.fingerprint)}/cover`, {
      method: 'PUT',
      headers: { 'content-type': file.type || 'image/jpeg' },
      body: file,
    });
    toast('封面已更新');
    await loadBooks($('search').value);
    const refreshed = state.books.find((item) => item.fingerprint === book.fingerprint);
    if (refreshed) openDrawer(refreshed.fingerprint);
  } catch (err) { toast(`封面更新失败：${err.message}`); }
}

async function deleteBook() {
  const book = state.editing;
  if (!book) return;
  const isUpload = book.source_kind === 'upload';
  const message = isUpload
    ? '删除这本书并删除 /data/uploads 下的文件？'
    : '这本书位于只读 /books：将加入“已忽略”列表，之后扫描不会再入库，可从列表恢复。继续？';
  if (!confirm(message)) return;
  try {
    await api(`/books/${encodeURIComponent(book.fingerprint)}${isUpload ? '?delete_file=true' : ''}`, { method: 'DELETE' });
    toast(isUpload ? '已删除' : '已加入忽略列表');
    closeDrawer();
    await Promise.all([loadBooks($('search').value), loadExcluded()]);
  } catch (err) { toast(`删除失败：${err.message}`); }
}

async function loadShelfData() {
  const data = await api('/sync/pull?since=0');
  state.shelves = (data.shelves || []).filter((s) => !s.deleted_at);
  state.folders = (data.shelf_folders || []).filter((f) => !f.deleted_at);
  state.items = (data.shelf_items || []).filter((i) => !i.deleted_at);
  if (state.activeShelfId && !state.shelves.some((s) => s.id === state.activeShelfId)) {
    state.activeShelfId = null;
  }
  renderShelfTree();
  renderShelfBody();
}

function foldersOf(shelfId) {
  return state.folders.filter((folder) => folder.shelf_id === shelfId);
}

function renderFolderNode(folder, children) {
  const kids = children.filter((child) => child.parent_folder_id === folder.id);
  return `
    <li>
      <div class="node" data-folder="${escapeHtml(folder.id)}">
        <span>📁 ${escapeHtml(folder.name)}</span>
        <span class="actions">
          <button class="ghost" data-new-sub="${escapeHtml(folder.id)}">+子目录</button>
          <button class="ghost" data-rename-folder="${escapeHtml(folder.id)}">改名</button>
          <button class="ghost" data-delete-folder="${escapeHtml(folder.id)}">删除</button>
        </span>
      </div>
      <ul>${kids.map((child) => renderFolderNode(child, children)).join('')}</ul>
    </li>`;
}

function renderShelfTree() {
  const tree = $('shelfTree');
  if (!state.shelves.length) {
    tree.innerHTML = '<p class="status">还没有书架，先新建一个。</p>';
    return;
  }
  tree.innerHTML = state.shelves.map((shelf) => {
    const folders = foldersOf(shelf.id);
    const roots = folders.filter((folder) => !folder.parent_folder_id || !folders.some((f) => f.id === folder.parent_folder_id));
    return `
      <div style="margin-bottom:10px">
        <div class="node ${shelf.id === state.activeShelfId ? 'active' : ''}" data-shelf="${escapeHtml(shelf.id)}">
          <span>📚 ${escapeHtml(shelf.name)}</span>
          <span class="actions">
            <button class="ghost" data-new-folder="${escapeHtml(shelf.id)}">+目录</button>
            <button class="ghost" data-rename-shelf="${escapeHtml(shelf.id)}">改名</button>
            <button class="ghost" data-delete-shelf="${escapeHtml(shelf.id)}">删除</button>
          </span>
        </div>
        <ul>${roots.map((folder) => renderFolderNode(folder, folders)).join('')}</ul>
      </div>`;
  }).join('');

  tree.querySelectorAll('[data-shelf]').forEach((node) => node.addEventListener('click', (event) => {
    if (event.target.closest('button')) return;
    state.activeShelfId = node.dataset.shelf;
    renderShelfTree();
    renderShelfBody();
  }));
  tree.querySelectorAll('[data-new-folder]').forEach((btn) => btn.addEventListener('click', () => createFolder(btn.dataset.newFolder, null)));
  tree.querySelectorAll('[data-new-sub]').forEach((btn) => btn.addEventListener('click', () => {
    const folder = state.folders.find((f) => f.id === btn.dataset.newSub);
    if (folder) createFolder(folder.shelf_id, folder.id);
  }));
  tree.querySelectorAll('[data-rename-shelf]').forEach((btn) => btn.addEventListener('click', () => renameShelf(btn.dataset.renameShelf)));
  tree.querySelectorAll('[data-delete-shelf]').forEach((btn) => btn.addEventListener('click', () => deleteShelf(btn.dataset.deleteShelf)));
  tree.querySelectorAll('[data-rename-folder]').forEach((btn) => btn.addEventListener('click', () => renameFolder(btn.dataset.renameFolder)));
  tree.querySelectorAll('[data-delete-folder]').forEach((btn) => btn.addEventListener('click', () => deleteFolder(btn.dataset.deleteFolder)));
}

function renderShelfBody() {
  const shelf = state.shelves.find((item) => item.id === state.activeShelfId);
  if (!shelf) {
    $('shelfTitle').textContent = '选择左侧书架';
    $('shelfBody').innerHTML = '<p class="status">在左侧选择一个书架进行整理。</p>';
    return;
  }
  $('shelfTitle').textContent = `📚 ${shelf.name}`;
  const inShelf = state.items.filter((item) => item.shelf_id === shelf.id);
  const assigned = new Set(inShelf.map((item) => item.book_fingerprint));
  const candidates = state.books.filter((book) => !assigned.has(book.fingerprint));

  const rows = inShelf.map((item) => {
    const book = state.books.find((b) => b.fingerprint === item.book_fingerprint);
    const folder = state.folders.find((f) => f.id === item.folder_id);
    return `<div class="row">
      <span class="grow">${escapeHtml(book ? book.title : item.book_fingerprint)}</span>
      <span class="meta">${folder ? '📁 ' + escapeHtml(folder.name) : '根目录'}</span>
      <button class="ghost" data-remove-item="${escapeHtml(item.id)}">移出</button>
    </div>`;
  }).join('') || '<p class="status">这个书架还没有书。</p>';

  const picker = candidates.length
    ? `<select id="addBookSelect" style="flex:1">${candidates.map((book) => `<option value="${escapeHtml(book.fingerprint)}">${escapeHtml(book.title)}</option>`).join('')}</select>
       <button id="addBookBtn">加入书架</button>`
    : '<span class="status">所有书籍都已在这个书架里。</span>';

  $('shelfBody').innerHTML = `
    <div class="toolbar">${picker}</div>
    <div>${rows}</div>`;

  $('addBookBtn')?.addEventListener('click', () => addBookToShelf(shelf.id));
  $('shelfBody').querySelectorAll('[data-remove-item]').forEach((btn) => btn.addEventListener('click', () => removeShelfItem(btn.dataset.removeItem)));
}

function newShelfId() {
  return (crypto.randomUUID && crypto.randomUUID()) || `id-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

async function createShelf() {
  const name = prompt('书架名称');
  if (!name) return;
  const now = Date.now();
  await pushSync({ shelves: [{ id: newShelfId(), name, sort_order: state.shelves.length, updated_at: now, deleted_at: null }] });
  await loadShelfData();
}

async function renameShelf(id) {
  const shelf = state.shelves.find((item) => item.id === id);
  const name = prompt('新的书架名称', shelf?.name || '');
  if (!shelf || !name) return;
  await pushSync({ shelves: [Object.assign({}, shelf, { name, updated_at: Date.now() })] });
  await loadShelfData();
}

async function deleteShelf(id) {
  const shelf = state.shelves.find((item) => item.id === id);
  if (!shelf || !confirm(`删除书架「${shelf.name}」？（书籍本身不会被删除）`)) return;
  const now = Date.now();
  const folders = foldersOf(id).map((folder) => Object.assign({}, folder, { deleted_at: now, updated_at: now }));
  const items = state.items.filter((item) => item.shelf_id === id).map((item) => Object.assign({}, item, { deleted_at: now, updated_at: now }));
  await pushSync({ shelves: [Object.assign({}, shelf, { deleted_at: now, updated_at: now })], shelf_folders: folders, shelf_items: items });
  if (state.activeShelfId === id) state.activeShelfId = null;
  await loadShelfData();
}

async function createFolder(shelfId, parentId) {
  const name = prompt('文件夹名称');
  if (!name) return;
  const now = Date.now();
  await pushSync({
    shelf_folders: [{
      id: newShelfId(),
      shelf_id: shelfId,
      parent_folder_id: parentId,
      name,
      sort_order: foldersOf(shelfId).length,
      updated_at: now,
      deleted_at: null,
    }],
  });
  await loadShelfData();
}

async function renameFolder(id) {
  const folder = state.folders.find((item) => item.id === id);
  const name = prompt('新的文件夹名称', folder?.name || '');
  if (!folder || !name) return;
  await pushSync({ shelf_folders: [Object.assign({}, folder, { name, updated_at: Date.now() })] });
  await loadShelfData();
}

async function deleteFolder(id) {
  const folder = state.folders.find((item) => item.id === id);
  if (!folder || !confirm(`删除文件夹「${folder.name}」？（其中书籍会回到书架根目录）`)) return;
  const now = Date.now();
  const items = state.items.filter((item) => item.folder_id === id).map((item) => Object.assign({}, item, { folder_id: null, updated_at: now }));
  await pushSync({
    shelf_folders: [Object.assign({}, folder, { deleted_at: now, updated_at: now })],
    shelf_items: items,
  });
  await loadShelfData();
}

async function addBookToShelf(shelfId) {
  const fingerprint = $('addBookSelect')?.value;
  if (!fingerprint) return;
  const now = Date.now();
  await pushSync({
    shelf_items: [{
      id: newShelfId(),
      shelf_id: shelfId,
      folder_id: null,
      book_fingerprint: fingerprint,
      sort_order: state.items.filter((item) => item.shelf_id === shelfId).length,
      created_at: now,
      updated_at: now,
      deleted_at: null,
    }],
  });
  await loadShelfData();
}

async function removeShelfItem(id) {
  const item = state.items.find((entry) => entry.id === id);
  if (!item) return;
  const now = Date.now();
  await pushSync({ shelf_items: [Object.assign({}, item, { deleted_at: now, updated_at: now })] });
  await loadShelfData();
}

async function loadStats() {
  try {
    const stats = await api('/stats?days=30');
    $('statTotal').textContent = fmtDuration(stats.total_duration_ms);
    $('statSessions').textContent = stats.session_count;
    const maxDaily = Math.max(1, ...stats.daily.map((day) => day.duration_ms));
    $('statDaily').innerHTML = stats.daily.length
      ? stats.daily.map((day) => `
        <div class="bar-row">
          <span>${escapeHtml(day.date)}</span>
          <span><span class="bar" style="display:block;width:${Math.max(2, (day.duration_ms / maxDaily) * 100)}%"></span></span>
          <span class="meta">${fmtDuration(day.duration_ms)}</span>
        </div>`).join('')
      : '<p class="status">还没有阅读记录。</p>';

    const maxBook = Math.max(1, ...stats.by_book.map((book) => book.duration_ms));
    $('statBooks').innerHTML = stats.by_book.length
      ? stats.by_book.map((book) => `
        <div class="bar-row">
          <span title="${escapeHtml(book.book_fingerprint)}">${escapeHtml(book.title || book.book_fingerprint)}</span>
          <span><span class="bar" style="display:block;width:${Math.max(2, (book.duration_ms / maxBook) * 100)}%"></span></span>
          <span class="meta">${fmtDuration(book.duration_ms)}</span>
        </div>`).join('')
      : '<p class="status">暂无远程书籍阅读记录（纯本地书籍只统计总时长）。</p>';
  } catch (err) {
    $('statDaily').innerHTML = `<p class="status">统计加载失败：${err.message}</p>`;
  }
}

function switchView(view) {
  document.querySelectorAll('#nav button').forEach((btn) => btn.classList.toggle('active', btn.dataset.view === view));
  ['library', 'shelves', 'stats'].forEach((name) => { $(`view-${name}`).hidden = name !== view; });
  if (view === 'library') loadBooks($('search').value);
  if (view === 'shelves') loadShelfData();
  if (view === 'stats') loadStats();
}

function init() {
  $('tokenInput').value = state.token;
  $('tokenInput').addEventListener('change', () => {
    state.token = $('tokenInput').value.trim();
    localStorage.setItem('read_token', state.token);
    toast(state.token ? '已保存访问令牌' : '已清除访问令牌');
    loadBooks($('search').value);
  });

  document.querySelectorAll('#nav button').forEach((btn) => btn.addEventListener('click', () => switchView(btn.dataset.view)));
  $('scanBtn').addEventListener('click', scanLibrary);
  $('search').addEventListener('input', () => loadBooks($('search').value));
  $('fileInput').addEventListener('change', (event) => uploadFiles(event.target.files));
  $('dropzone').addEventListener('click', (event) => { if (event.target.tagName !== 'INPUT') $('fileInput').click(); });
  ['dragenter', 'dragover'].forEach((type) => $('dropzone').addEventListener(type, (event) => { event.preventDefault(); $('dropzone').classList.add('drag'); }));
  ['dragleave', 'drop'].forEach((type) => $('dropzone').addEventListener(type, (event) => { event.preventDefault(); $('dropzone').classList.remove('drag'); }));
  $('dropzone').addEventListener('drop', (event) => uploadFiles(event.dataTransfer.files));

  $('newShelfBtn').addEventListener('click', createShelf);
  $('closeDrawer').addEventListener('click', closeDrawer);
  $('closeDrawer2').addEventListener('click', closeDrawer);
  $('saveBook').addEventListener('click', saveBook);
  $('deleteBook').addEventListener('click', deleteBook);
  $('coverInput').addEventListener('change', (event) => uploadCover(event.target.files[0]));
  $('drawer').addEventListener('click', (event) => { if (event.target.id === 'drawer') closeDrawer(); });

  loadBooks().catch((err) => { $('status').textContent = `加载失败：${err.message}`; });
  loadExcluded().catch(() => {});
}

init();
