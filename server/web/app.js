const UNASSIGNED = '__unassigned__';
const PAGE_SIZE = 50;

const state = {
  token: localStorage.getItem('read_token') || '',
  books: [],
  bookTotal: 0,
  loadSeq: 0,
  bookQuery: '',
  bookFormat: '',
  bookSource: '',
  bookSort: 'recent',
  excluded: [],
  shelves: [],
  folders: [],
  items: [],
  shelfBooks: [],
  unassignedBooks: [],
  unassignedTotal: 0,
  activeShelfId: null,
  activeFolderId: null,
  editing: null,
  editingChapters: [],
  scanning: false,
  drag: null,
  selected: new Set(),
  selectedBooks: new Set(),
  progressByBook: new Map(),
  readingBooks: new Map(),
  annotations: [],
  annotationKind: '',
  annotationBook: '',
  bookAssigned: '',
  comicPageUrl: null,
  reader: null,
  statsDays: 30,
};

const $ = (id) => document.getElementById(id);

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (s) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[s]));
}

function newId() {
  return (crypto.randomUUID && crypto.randomUUID()) || `id-${Date.now()}-${Math.random().toString(16).slice(2)}`;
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

function fmtSize(bytes) {
  const value = Number(bytes) || 0;
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(0, Math.round(value / 1024))} KB`;
}

function fmtDateTime(ms) {
  if (!ms) return '';
  const d = new Date(ms);
  const pad = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

async function api(path, options = {}) {
  const headers = Object.assign({}, options.headers || {});
  if (state.token) headers.Authorization = `Bearer ${state.token}`;
  const res = await fetch(`/api/v1${path}`, Object.assign({}, options, { headers }));
  if (!res.ok) {
    let detail = `HTTP ${res.status}`;
    try {
      const body = await res.json();
      if (body && body.error) detail = body.error;
    } catch (_) { /* ignore non-JSON errors */ }
    throw new Error(detail);
  }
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

const coverCache = new Map();

function bookCover(book) {
  if (!book.has_cover) return escapeHtml(String(book.format || '').toUpperCase());
  const src = `/api/v1/books/${encodeURIComponent(book.fingerprint)}/cover`;
  // The browser does not attach the Bearer token to <img> requests, so when
  // auth is enabled we fetch covers explicitly and swap in blob URLs.
  return state.token
    ? `<img data-cover="${escapeHtml(book.fingerprint)}" alt="" loading="lazy" />`
    : `<img src="${src}" alt="" loading="lazy" />`;
}

async function loadCoverImages(root = document) {
  const images = root.querySelectorAll('img[data-cover]');
  for (const img of images) {
    const fingerprint = img.dataset.cover;
    if (!fingerprint) continue;
    if (coverCache.has(fingerprint)) {
      img.src = coverCache.get(fingerprint);
      continue;
    }
    try {
      const response = await api(`/books/${encodeURIComponent(fingerprint)}/cover`);
      const blob = await response.blob();
      const url = URL.createObjectURL(blob);
      coverCache.set(fingerprint, url);
      img.src = url;
    } catch (_) {
      img.replaceWith(document.createTextNode('封面'));
    }
  }
}

function bookLookup(fingerprint) {
  return state.books.find((item) => item.fingerprint === fingerprint)
    || state.shelfBooks.find((item) => item.fingerprint === fingerprint)
    || state.readingBooks.get(fingerprint)
    || null;
}

function bookProgress(fingerprint) {
  const entry = state.progressByBook.get(fingerprint);
  const value = entry && entry.anchor ? Number(entry.anchor.progress) : NaN;
  if (!Number.isFinite(value)) return null;
  return Math.min(1, Math.max(0, value));
}

function applyProgress(list) {
  state.progressByBook = new Map((list || []).map((entry) => [entry.book_fingerprint, entry]));
}

async function loadProgress() {
  try {
    const data = await api('/sync/pull?since=0');
    applyProgress(data.progress);
  } catch (_) {
    // Reading progress is optional; the library still renders without it.
  }
}

/* ------------------------------------------------------------------ */
/* Library                                                             */
/* ------------------------------------------------------------------ */

function bookFilterParams() {
  const params = new URLSearchParams();
  if (state.bookQuery) params.set('q', state.bookQuery);
  if (state.bookFormat) params.set('format', state.bookFormat);
  if (state.bookSource) params.set('source', state.bookSource);
  if (state.bookAssigned === 'assigned') params.set('assigned', 'true');
  if (state.bookAssigned === 'unassigned') params.set('unassigned', 'true');
  return params;
}

async function loadBooks(reset = true) {
  const seq = ++state.loadSeq;
  const offset = reset ? 0 : state.books.length;
  const params = bookFilterParams();
  params.set('sort', state.bookSort);
  params.set('limit', String(PAGE_SIZE));
  params.set('offset', String(offset));
  const countParams = bookFilterParams();

  if (reset) {
    state.selectedBooks.clear();
    syncLibBatchBar();
    $('status').textContent = '正在加载书库...';
    $('bookCount').textContent = '';
    renderSkeletons();
  }
  $('loadMoreBtn').disabled = true;

  try {
    const [books, count] = await Promise.all([
      api(`/books?${params.toString()}`),
      reset ? api(`/books/count?${countParams.toString()}`) : Promise.resolve({ total: state.bookTotal }),
    ]);
    if (seq !== state.loadSeq) return;
    state.books = reset ? books : state.books.concat(books);
    state.bookTotal = count.total;
    renderBooks();
  } catch (err) {
    if (seq === state.loadSeq) {
      $('status').textContent = `加载失败：${err.message}`;
      $('grid').innerHTML = '';
    }
  } finally {
    if (seq === state.loadSeq) $('loadMoreBtn').disabled = false;
  }
}

function renderSkeletons(count = 10) {
  $('grid').innerHTML = Array.from({ length: count }, () => `
    <article class="card skeleton" aria-hidden="true">
      <div class="sk sk-cover"></div>
      <div class="sk sk-line"></div>
      <div class="sk sk-line short"></div>
      <div class="card-foot"><div class="sk sk-line short" style="width:70%"></div></div>
    </article>
  `).join('');
}

function renderBooks() {
  const grid = $('grid');
  if (!state.books.length) {
    const filtered = Boolean(state.bookQuery || state.bookFormat || state.bookSource || state.bookAssigned);
    $('status').textContent = '';
    $('bookCount').textContent = '共 0 本';
    $('loadMoreBtn').hidden = true;
    grid.innerHTML = `
      <div class="empty-state">
        <div class="empty-state-icon">${filtered ? '🔍' : '📚'}</div>
        <p class="empty-state-title">${filtered ? '没有匹配的书籍' : '书库还是空的'}</p>
        <p class="empty-state-hint">${filtered
          ? '试试调整搜索关键词、格式或来源筛选。'
          : '拖拽 EPUB / TXT / CBZ 文件到上方上传，或把文件放进 /books 目录后点击「扫描书库」。'}</p>
      </div>`;
    return;
  }

  $('status').textContent = `已显示 ${state.books.length} / 共 ${state.bookTotal} 本`;
  $('bookCount').textContent = `共 ${state.bookTotal} 本`;
  $('loadMoreBtn').hidden = state.books.length >= state.bookTotal;

  grid.innerHTML = state.books.map((book) => {
    const pct = bookProgress(book.fingerprint);
    const pctText = pct == null ? '' : `${Math.round(pct * 100)}%`;
    return `
    <article class="card" data-fp="${escapeHtml(book.fingerprint)}" tabindex="0" role="button" aria-label="${escapeHtml(book.title)}">
      <div class="card-pick">
        <input type="checkbox" data-pick-book="${escapeHtml(book.fingerprint)}" title="选择这本书" aria-label="选择《${escapeHtml(book.title)}》" ${state.selectedBooks.has(book.fingerprint) ? 'checked' : ''} />
      </div>
      <div class="cover">${bookCover(book)}</div>
      <div class="title" title="${escapeHtml(book.title)}">${escapeHtml(book.title)}</div>
      <div class="meta" title="${escapeHtml(book.author || '未知作者')}">${escapeHtml(book.author || '未知作者')}</div>
      ${pct == null ? '' : `<div class="card-progress" title="已读 ${pctText}"><i style="width:${Math.max(2, pct * 100)}%"></i></div>`}
      <div class="card-foot">
        <span class="badge ${book.source_kind === 'upload' ? 'upload' : ''}">${book.source_kind === 'upload' ? '已上传' : '只读书库'}</span>
        <span class="meta">${String(book.format || '').toUpperCase()} · ${fmtSize(book.file_size)}${pctText ? ` · ${pctText}` : ''}</span>
      </div>
    </article>
  `;
  }).join('');

  grid.querySelectorAll('.card').forEach((card) => {
    card.addEventListener('click', () => openDrawer(card.dataset.fp));
    card.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        openDrawer(card.dataset.fp);
      }
    });
  });
  grid.querySelectorAll('[data-pick-book]').forEach((box) => {
    box.addEventListener('click', (event) => event.stopPropagation());
    box.addEventListener('change', () => {
      if (box.checked) state.selectedBooks.add(box.dataset.pickBook);
      else state.selectedBooks.delete(box.dataset.pickBook);
      syncLibBatchBar();
    });
  });
  loadCoverImages(grid);
}

function syncLibBatchBar() {
  const bar = $('libBatchBar');
  if (!bar) return;
  const count = state.selectedBooks.size;
  bar.hidden = count === 0;
  if ($('libBatchCount')) $('libBatchCount').textContent = count;
}

async function batchAddSelectedBooks() {
  const fingerprints = [...state.selectedBooks];
  if (!fingerprints.length) return;
  const added = await addFingerprintsToShelf(fingerprints);
  if (added > 0) {
    state.selectedBooks.clear();
    syncLibBatchBar();
  }
}

async function batchDeleteSelectedBooks() {
  const fingerprints = [...state.selectedBooks];
  if (!fingerprints.length) return;
  const books = fingerprints
    .map((fingerprint) => state.books.find((book) => book.fingerprint === fingerprint))
    .filter(Boolean);
  if (!books.length) return;

  const uploads = books.filter((book) => book.source_kind === 'upload');
  const message = uploads.length
    ? `将删除 ${books.length} 本书：其中 ${uploads.length} 本网页上传的书籍会同时删除文件且不可恢复，只读书籍会加入忽略列表。继续？`
    : `将把 ${books.length} 本只读书籍加入忽略列表（之后可在“已忽略书籍”中恢复）。继续？`;
  if (!confirm(message)) return;

  let failed = 0;
  for (const book of books) {
    try {
      const suffix = book.source_kind === 'upload' ? '?delete_file=true' : '';
      await api(`/books/${encodeURIComponent(book.fingerprint)}${suffix}`, { method: 'DELETE' });
    } catch (_) {
      failed += 1;
    }
  }

  state.selectedBooks.clear();
  syncLibBatchBar();
  toast(failed ? `已删除 ${books.length - failed} 本，${failed} 本失败` : `已删除 ${books.length} 本书`);
  await Promise.all([loadBooks(true), loadExcluded()]);
  if (state.activeShelfId) await loadShelfData();
}

async function loadExcluded() {
  try {
    state.excluded = await api('/excluded');
    $('excludedCount').textContent = state.excluded.length;
    $('excludedList').innerHTML = state.excluded.length
      ? state.excluded.map((item) => `
        <div class="row">
          <span class="grow" title="${escapeHtml(item.file_path)}">${escapeHtml(item.title)}</span>
          <span class="meta">${escapeHtml(item.file_path)}</span>
          <button class="ghost tiny" data-restore="${escapeHtml(item.fingerprint)}">恢复</button>
        </div>`).join('')
      : '<p class="status">暂无被忽略的书籍。</p>';
    $('excludedList').querySelectorAll('[data-restore]').forEach((btn) => {
      btn.addEventListener('click', async () => {
        try {
          await api(`/books/${encodeURIComponent(btn.dataset.restore)}/restore`, { method: 'POST' });
          toast('已恢复，正在重新扫描入库...');
          await scanLibrary();
          await loadExcluded();
        } catch (err) { toast(`恢复失败：${err.message}`); }
      });
    });
  } catch (err) {
    $('excludedList').innerHTML = `<p class="status">忽略列表加载失败：${escapeHtml(err.message)}</p>`;
  }
}

async function scanLibrary() {
  if (state.scanning) return;
  state.scanning = true;
  $('scanBtn').disabled = true;
  $('scanProgress').hidden = false;
  $('status').textContent = '正在启动扫描 /books 与 /data/uploads ...';
  try {
    await api('/books/scan', { method: 'POST' });
    await pollScan();
  } catch (err) {
    $('status').textContent = `扫描失败：${err.message}`;
    toast(`扫描失败：${err.message}`);
  } finally {
    state.scanning = false;
    $('scanBtn').disabled = false;
    $('scanProgress').hidden = true;
  }
}

async function pollScan() {
  for (;;) {
    const status = await api('/books/scan/status');
    const progress = status.progress || {};
    if (status.running) {
      $('status').textContent = `正在扫描：已处理 ${progress.scanned || 0} 本 · 入库 ${progress.indexed || 0} · 忽略 ${progress.excluded || 0} · 失败 ${progress.failed || 0}`;
      await new Promise((resolve) => setTimeout(resolve, 500));
      continue;
    }
    if (status.error) throw new Error(status.error);
    const report = status.last_report || progress;
    toast(`扫描完成：发现 ${report.scanned}，入库 ${report.indexed}，忽略 ${report.excluded}，失败 ${report.failed}`);
    await Promise.all([loadBooks(true), loadExcluded()]);
    if (state.activeShelfId) await loadShelfData();
    return;
  }
}

async function resumeScanIfRunning() {
  try {
    const status = await api('/books/scan/status');
    if (!status.running) return;
    state.scanning = true;
    $('scanBtn').disabled = true;
    $('scanProgress').hidden = false;
    await pollScan();
  } catch (_) {
    // Status endpoint unavailable (e.g. older server): stay silent.
  } finally {
    state.scanning = false;
    $('scanBtn').disabled = false;
    $('scanProgress').hidden = true;
  }
}

async function uploadFiles(files) {
  const list = Array.from(files || []);
  if (!list.length) return;
  for (const file of list) {
    const form = new FormData();
    form.append('file', file, file.name);
    try {
      const result = await api('/books/upload', { method: 'POST', body: form });
      toast(result.deduplicated ? `${file.name} 已存在（rf1 去重）` : `${file.name} 上传成功`);
    } catch (err) {
      toast(`${file.name} 上传失败：${err.message}`);
    }
  }
  await loadBooks(true);
  if (state.activeShelfId) await loadShelfData();
}

/* ------------------------------------------------------------------ */
/* Book drawer & chapter preview                                       */
/* ------------------------------------------------------------------ */

async function openDrawer(fingerprint) {
  const book = bookLookup(fingerprint);
  if (!book) return;
  state.editing = book;
  state.editingChapters = [];
  $('drawer').hidden = false;
  $('drawerCover').innerHTML = bookCover(book);
  loadCoverImages($('drawerCover'));
  $('editTitle').value = book.title || '';
  $('editAuthor').value = book.author || '';
  $('editDescription').value = book.description || '';
  $('editLanguage').value = book.language || '';
  $('drawerRuleBtn').hidden = book.format !== 'txt';
  $('drawerMeta').textContent = `${book.fingerprint} · ${book.file_path || ''}`;
  const pct = bookProgress(book.fingerprint);
  $('drawerInfo').textContent = [
    book.source_kind === 'upload' ? '网页上传' : '只读书库',
    String(book.format || '').toUpperCase(),
    fmtSize(book.file_size),
    book.updated_at ? `更新于 ${fmtDateTime(book.updated_at)}` : '',
    pct == null ? '尚未阅读' : `已读 ${Math.round(pct * 100)}%`,
  ].filter(Boolean).join(' · ');
  $('drawerChapters').innerHTML = '<p class="status">正在加载目录...</p>';
  $('chapterCount').textContent = '';

  try {
    const detail = await api(`/books/${encodeURIComponent(fingerprint)}`);
    if (!state.editing || state.editing.fingerprint !== fingerprint) return;
    state.editingChapters = detail.chapters || [];
    renderChapterList(state.editingChapters);
  } catch (err) {
    $('drawerChapters').innerHTML = `<p class="status">目录加载失败：${escapeHtml(err.message)}</p>`;
  }
}

function renderChapterList(chapters) {
  $('chapterCount').textContent = chapters.length ? `${chapters.length} 章` : '';
  if (!chapters.length) {
    $('drawerChapters').innerHTML = '<p class="status">没有解析到章节。</p>';
    return;
  }
  $('drawerChapters').innerHTML = chapters.map((chapter) => `
    <button class="chapter-item" data-chapter="${chapter.index}">
      <span class="chapter-title">${escapeHtml(chapter.title || `第 ${chapter.index + 1} 章`)}</span>
      <span class="meta">#${chapter.index + 1}</span>
    </button>
  `).join('');
  $('drawerChapters').querySelectorAll('[data-chapter]').forEach((btn) => {
    btn.addEventListener('click', () => previewChapter(Number(btn.dataset.chapter)));
  });
}

function closeDrawer() {
  $('drawer').hidden = true;
  state.editing = null;
  state.editingChapters = [];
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
    await loadBooks(true);
    if (state.activeShelfId) await loadShelfData();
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
    coverCache.delete(book.fingerprint);
    await loadBooks(true);
    const refreshed = bookLookup(book.fingerprint);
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
    await Promise.all([loadBooks(true), loadExcluded()]);
    if (state.activeShelfId) await loadShelfData();
  } catch (err) { toast(`删除失败：${err.message}`); }
}

async function downloadBook() {
  const book = state.editing;
  if (!book) return;
  try {
    const response = await api(`/books/${encodeURIComponent(book.fingerprint)}/file`);
    const blob = await response.blob();
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${book.title || 'book'}.${book.format || 'txt'}`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
  } catch (err) {
    toast(`下载失败：${err.message}`);
  }
}

async function addCurrentBookToShelf() {
  const book = state.editing;
  if (!book) return;
  const added = await addFingerprintsToShelf([book.fingerprint]);
  if (added > 0) toast(`《${book.title}》已加入书架`);
}

function safeHref(href) {
  const value = String(href || '');
  return /^(https?:|mailto:)/i.test(value) ? value : null;
}

function renderInline(run) {
  if (!run || typeof run !== 'object') return '';
  if (Object.prototype.hasOwnProperty.call(run, 'Text')) return escapeHtml(run.Text);
  if (Object.prototype.hasOwnProperty.call(run, 'Bold')) return `<b>${escapeHtml(run.Bold)}</b>`;
  if (Object.prototype.hasOwnProperty.call(run, 'Italic')) return `<i>${escapeHtml(run.Italic)}</i>`;
  if (Object.prototype.hasOwnProperty.call(run, 'Link')) {
    const href = safeHref(run.Link.href);
    const text = escapeHtml(run.Link.text);
    return href ? `<a href="${escapeHtml(href)}" target="_blank" rel="noreferrer">${text}</a>` : text;
  }
  return '';
}

function renderChapterDoc(doc, maxBlocks = 400) {
  const blocks = (doc.blocks || []).slice(0, maxBlocks);
  const html = blocks.map((block) => {
    if (block.kind === 'heading') {
      const level = Math.min(6, Math.max(1, block.level || 2));
      return `<h${level}>${escapeHtml(block.text)}</h${level}>`;
    }
    if (block.kind === 'paragraph') {
      return `<p>${(block.runs || []).map(renderInline).join('')}</p>`;
    }
    if (block.kind === 'image') {
      return `<div class="preview-image">[图片${block.alt ? `：${escapeHtml(block.alt)}` : ''}]</div>`;
    }
    if (block.kind === 'separator') return '<hr />';
    return '';
  }).join('');
  const more = (doc.blocks || []).length > blocks.length
    ? `<p class="status">本章内容较长，仅预览前 ${maxBlocks} 个内容块。</p>`
    : '';
  return html ? `${html}${more}` : '<p class="status">本章没有可显示的内容。</p>';
}

async function previewChapter(index) {
  const book = state.editing;
  if (!book) return;
  if (book.format === 'cbz') {
    previewComicPage(index);
    return;
  }
  releaseComicPage();
  $('preview').hidden = false;
  $('previewTitle').textContent = `章节预览 · ${book.title}`;
  $('previewBody').innerHTML = '<p class="status">正在加载章节...</p>';
  try {
    const doc = await api(`/books/${encodeURIComponent(book.fingerprint)}/chapters/${index}`);
    $('previewTitle').textContent = doc.title || `第 ${index + 1} 章`;
    $('previewBody').innerHTML = renderChapterDoc(doc);
    $('previewBody').scrollTop = 0;
  } catch (err) {
    $('previewBody').innerHTML = `<p class="status">章节加载失败：${escapeHtml(err.message)}</p>`;
  }
}

function releaseComicPage() {
  if (state.comicPageUrl) {
    URL.revokeObjectURL(state.comicPageUrl);
    state.comicPageUrl = null;
  }
}

function closePreview() {
  $('preview').hidden = true;
  releaseComicPage();
}

async function previewComicPage(index) {
  const book = state.editing;
  if (!book) return;
  releaseComicPage();
  $('preview').hidden = false;
  const chapter = state.editingChapters[index];
  const pageTitle = chapter?.title || `第 ${index + 1} 页`;
  $('previewTitle').textContent = `漫画预览 · ${book.title}`;
  $('previewBody').innerHTML = '<p class="status">正在加载页面...</p>';
  try {
    const response = await api(`/books/${encodeURIComponent(book.fingerprint)}/pages/${index}`);
    const blob = await response.blob();
    if (!state.editing || state.editing.fingerprint !== book.fingerprint || $('preview').hidden) return;
    state.comicPageUrl = URL.createObjectURL(blob);
    $('previewTitle').textContent = `${pageTitle} · ${book.title}`;
    $('previewBody').innerHTML = `<div class="comic-page"><img src="${state.comicPageUrl}" alt="${escapeHtml(pageTitle)}" /></div>`;
    $('previewBody').scrollTop = 0;
  } catch (err) {
    if (!state.editing || state.editing.fingerprint !== book.fingerprint) return;
    $('previewBody').innerHTML = `<p class="status">页面加载失败：${escapeHtml(err.message)}</p>`;
  }
}

/* ------------------------------------------------------------------ */
/* Reader                                                              */
/* ------------------------------------------------------------------ */

function savedReaderIndex(book, total) {
  const entry = state.progressByBook.get(book.fingerprint);
  const anchor = entry && entry.anchor;
  if (!anchor || total <= 0) return 0;
  const idx = book.format === 'cbz'
    ? anchor.page_index
    : book.format === 'txt'
      ? anchor.chapter_index
      : anchor.spine_index;
  return Number.isInteger(idx) && idx >= 0 && idx < total ? idx : 0;
}

async function openReader(fingerprint, startIndex = null) {
  const book = bookLookup(fingerprint);
  if (!book) return;
  closePreview();
  state.reader = { book, chapters: [], index: 0, url: null, seq: 0 };
  $('reader').hidden = false;
  $('readerTitle').textContent = book.title || '阅读';
  $('readerSub').textContent = '';
  $('readerPos').textContent = '';
  $('readerChapterSelect').innerHTML = '';
  $('readerPrev').disabled = true;
  $('readerNext').disabled = true;
  $('readerBody').innerHTML = '<p class="status">正在加载目录...</p>';

  try {
    const detail = await api(`/books/${encodeURIComponent(fingerprint)}`);
    const r = state.reader;
    if (!r || r.book.fingerprint !== fingerprint) return;
    r.chapters = detail.chapters || [];
    if (!r.chapters.length) {
      $('readerBody').innerHTML = '<p class="status">没有解析到章节内容。</p>';
      return;
    }
    const start = startIndex == null ? savedReaderIndex(book, r.chapters.length) : startIndex;
    await loadReaderChapter(Math.max(0, Math.min(start, r.chapters.length - 1)));
  } catch (err) {
    if (state.reader && state.reader.book.fingerprint === fingerprint) {
      $('readerBody').innerHTML = `<p class="status">加载失败：${escapeHtml(err.message)}</p>`;
    }
  }
}

function renderReaderChrome() {
  const r = state.reader;
  if (!r) return;
  const comic = r.book.format === 'cbz';
  const total = r.chapters.length;
  $('readerChapterSelect').innerHTML = r.chapters.map((c) => `
    <option value="${c.index}">${c.index + 1}. ${escapeHtml(c.title || `第 ${c.index + 1} 章`)}</option>
  `).join('');
  $('readerChapterSelect').value = String(r.index);
  $('readerPrev').textContent = comic ? '上一页' : '上一章';
  $('readerNext').textContent = comic ? '下一页' : '下一章';
  $('readerPrev').disabled = r.index <= 0;
  $('readerNext').disabled = r.index >= total - 1;
  $('readerPos').textContent = total ? `${r.index + 1} / ${total}` : '';
  $('readerSub').textContent = total ? `已读 ${Math.round(((r.index + 1) / total) * 100)}%` : '';
}

async function loadReaderChapter(index) {
  const r = state.reader;
  if (!r || !r.chapters.length) return;
  const fingerprint = r.book.fingerprint;
  r.index = index;
  const seq = ++r.seq;
  const comic = r.book.format === 'cbz';
  const title = r.chapters[index]?.title || `第 ${index + 1} ${comic ? '页' : '章'}`;
  $('readerBody').innerHTML = `<p class="status">正在加载${comic ? '页面' : '章节'}...</p>`;
  renderReaderChrome();

  try {
    if (comic) {
      if (r.url) { URL.revokeObjectURL(r.url); r.url = null; }
      const response = await api(`/books/${encodeURIComponent(fingerprint)}/pages/${index}`);
      const blob = await response.blob();
      if (!state.reader || state.reader.seq !== seq) return;
      r.url = URL.createObjectURL(blob);
      $('readerBody').innerHTML = `<div class="comic-page"><img src="${r.url}" alt="${escapeHtml(title)}" /></div>`;
    } else {
      const doc = await api(`/books/${encodeURIComponent(fingerprint)}/chapters/${index}`);
      if (!state.reader || state.reader.seq !== seq) return;
      $('readerBody').innerHTML = `<h2 class="reader-chapter-title">${escapeHtml(doc.title || title)}</h2>${renderChapterDoc(doc, 2000)}`;
    }
    $('readerBody').scrollTop = 0;
    pushReaderProgress();
  } catch (err) {
    if (state.reader && state.reader.seq === seq) {
      $('readerBody').innerHTML = `<p class="status">加载失败：${escapeHtml(err.message)}</p>`;
    }
  }
}

function pushReaderProgress() {
  const r = state.reader;
  if (!r || !r.chapters.length) return;
  const total = r.chapters.length;
  const progress = Math.min(1, (r.index + 1) / total);
  const chapter = r.chapters[r.index] || {};
  const title = chapter.title || '';
  let anchor;
  if (r.book.format === 'cbz') {
    anchor = { format: 'comic', page_index: r.index, page_locator: title, progress };
  } else if (r.book.format === 'txt') {
    anchor = {
      format: 'txt',
      byte_offset: chapter.byte_offset || 0,
      chapter_index: r.index,
      chapter_title: title,
      progress,
    };
  } else {
    anchor = { format: 'epub', spine_index: r.index, href: chapter.locator || '', cfi: null, char_offset: 0, progress };
  }
  const entry = {
    book_fingerprint: r.book.fingerprint,
    device_id: 'web-admin',
    device_name: 'Web 管理台',
    anchor,
    updated_at: Date.now(),
  };
  state.progressByBook.set(r.book.fingerprint, entry);
  pushSync({ progress: [entry] }).catch(() => { /* 进度同步失败不阻断阅读 */ });
}

function closeReader() {
  const r = state.reader;
  if (r && r.url) URL.revokeObjectURL(r.url);
  state.reader = null;
  $('reader').hidden = true;
  if (!$('view-reading').hidden) loadReading();
  if (state.books.length) renderBooks();
}

/* ------------------------------------------------------------------ */
/* TXT chapter rule settings                                           */
/* ------------------------------------------------------------------ */

async function openRuleModal(preferFingerprint = '') {
  $('ruleModal').hidden = false;
  $('rulePreview').innerHTML = '';
  const txtBooks = state.books.filter((b) => b.format === 'txt');
  $('ruleBookSelect').innerHTML = txtBooks.length
    ? txtBooks.map((b) => `<option value="${escapeHtml(b.fingerprint)}">${escapeHtml(b.title)}</option>`).join('')
    : '<option value="">（当前列表没有 TXT 书籍）</option>';
  if (preferFingerprint && txtBooks.some((b) => b.fingerprint === preferFingerprint)) {
    $('ruleBookSelect').value = preferFingerprint;
  }
  $('ruleTestBtn').disabled = !txtBooks.length;
  try {
    const settings = await api('/settings');
    $('ruleInput').value = settings.txt_chapter_rule || '';
    $('ruleDefault').textContent = settings.default_txt_chapter_rule || '';
  } catch (err) {
    toast(`读取设置失败：${err.message}`);
  }
}

function closeRuleModal() {
  $('ruleModal').hidden = true;
}

async function testTxtRule() {
  const fingerprint = $('ruleBookSelect').value;
  if (!fingerprint) return;
  $('rulePreview').innerHTML = '<p class="status">正在测试...</p>';
  try {
    const result = await api('/settings/txt-rule/preview', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ rule: $('ruleInput').value, fingerprint }),
    });
    $('rulePreview').innerHTML = `
      <p class="status">匹配到 ${result.total} 章${result.total > result.chapters.length ? '，仅列出前 30 章' : ''}：</p>
      <ol class="rule-chapters">${result.chapters.map((t) => `<li>${escapeHtml(t)}</li>`).join('')}</ol>
    `;
  } catch (err) {
    $('rulePreview').innerHTML = `<p class="status">测试失败：${escapeHtml(err.message)}</p>`;
  }
}

async function saveTxtRule() {
  try {
    const result = await api('/settings', {
      method: 'PUT',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ txt_chapter_rule: $('ruleInput').value }),
    });
    toast(result.txt_chapter_rule
      ? `规则已保存，重新解析了 ${result.reparsed} 本 TXT`
      : `已恢复默认规则，重新解析了 ${result.reparsed} 本 TXT`);
    closeRuleModal();
    if (state.reader && state.reader.book.format === 'txt') closeReader();
    if (state.editing && state.editing.format === 'txt') openDrawer(state.editing.fingerprint);
    await loadBooks(true);
  } catch (err) {
    toast(`保存失败：${err.message}`);
  }
}

/* ------------------------------------------------------------------ */
/* Virtual shelves                                                     */
/* ------------------------------------------------------------------ */

function foldersOf(shelfId) {
  return state.folders.filter((folder) => folder.shelf_id === shelfId);
}

function findFolder(folderId) {
  return state.folders.find((folder) => folder.id === folderId) || null;
}

function orderedFolders(shelfId) {
  const list = foldersOf(shelfId);
  const byParent = new Map();
  for (const folder of list) {
    const key = folder.parent_folder_id || '';
    if (!byParent.has(key)) byParent.set(key, []);
    byParent.get(key).push(folder);
  }
  for (const arr of byParent.values()) {
    arr.sort((a, b) => (a.sort_order - b.sort_order) || a.name.localeCompare(b.name, 'zh-CN'));
  }

  const result = [];
  const visited = new Set();
  const walk = (parentId, depth) => {
    for (const folder of byParent.get(parentId) || []) {
      if (visited.has(folder.id)) continue;
      visited.add(folder.id);
      result.push({ folder, depth });
      walk(folder.id, depth + 1);
    }
  };
  walk('', 0);
  // Defensive: folders whose parent was deleted still need to be visible.
  for (const folder of list) {
    if (!visited.has(folder.id)) {
      visited.add(folder.id);
      result.push({ folder, depth: 0 });
      walk(folder.id, 1);
    }
  }
  return result;
}

function folderPath(folderId) {
  const parts = [];
  const seen = new Set();
  let current = findFolder(folderId);
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    parts.unshift(current.name);
    current = current.parent_folder_id ? findFolder(current.parent_folder_id) : null;
  }
  return parts.join(' / ');
}

function descendantFolderIds(folderId) {
  const ids = new Set([folderId]);
  let changed = true;
  while (changed) {
    changed = false;
    for (const folder of state.folders) {
      if (folder.parent_folder_id && ids.has(folder.parent_folder_id) && !ids.has(folder.id)) {
        ids.add(folder.id);
        changed = true;
      }
    }
  }
  return ids;
}

function folderOptions(shelfId, excludeIds = new Set(), includeRoot = true) {
  const options = includeRoot ? [{ value: '', label: '根目录' }] : [];
  for (const { folder, depth } of orderedFolders(shelfId)) {
    if (excludeIds.has(folder.id)) continue;
    options.push({ value: folder.id, label: `${'　'.repeat(depth)}${folder.name}` });
  }
  return options;
}

function folderOptionList(shelfId, selectedValue = '', excludeIds = new Set()) {
  return folderOptions(shelfId, excludeIds)
    .map((option) => `<option value="${escapeHtml(option.value)}" ${option.value === (selectedValue || '') ? 'selected' : ''}>${escapeHtml(option.label)}</option>`)
    .join('');
}

async function ensureShelfBooks() {
  const known = new Set(state.shelfBooks.map((book) => book.fingerprint));
  const missing = [...new Set(state.items.map((item) => item.book_fingerprint))]
    .filter((fingerprint) => !known.has(fingerprint));
  if (!missing.length) return;
  const fetched = await Promise.all(missing.map((fingerprint) => (
    api(`/books/${encodeURIComponent(fingerprint)}`).catch(() => null)
  )));
  for (const book of fetched) {
    if (book && book.fingerprint) state.shelfBooks.push(book);
  }
}

async function loadShelfData() {
  $('shelfBody').innerHTML = '<p class="status">正在加载书架...</p>';
  state.selected.clear();
  try {
    const [data, books, unassigned, unassignedCount] = await Promise.all([
      api('/sync/pull?since=0'),
      api('/books?limit=500&sort=title'),
      api('/books?unassigned=true&limit=500&sort=title'),
      api('/books/count?unassigned=true'),
    ]);
    state.shelves = (data.shelves || []).filter((shelf) => !shelf.deleted_at);
    state.folders = (data.shelf_folders || []).filter((folder) => !folder.deleted_at);
    state.items = (data.shelf_items || []).filter((item) => !item.deleted_at);
    applyProgress(data.progress);
    state.shelfBooks = books;
    state.unassignedBooks = unassigned;
    state.unassignedTotal = unassignedCount.total;
    await ensureShelfBooks();

    if (state.activeShelfId === UNASSIGNED) {
      state.activeFolderId = null;
    } else if (state.activeShelfId && !state.shelves.some((shelf) => shelf.id === state.activeShelfId)) {
      state.activeShelfId = null;
      state.activeFolderId = null;
    }
    if (!state.activeShelfId) {
      state.activeShelfId = state.shelves[0]?.id || UNASSIGNED;
    }
    if (state.activeFolderId && !state.folders.some((folder) => folder.id === state.activeFolderId)) {
      state.activeFolderId = null;
    }

    renderShelfTree();
    renderShelfBody();
  } catch (err) {
    $('shelfBody').innerHTML = `<p class="status">书架加载失败：${escapeHtml(err.message)}</p>`;
  }
}

async function fetchShelfState() {
  const data = await api('/sync/pull?since=0');
  state.shelves = (data.shelves || []).filter((shelf) => !shelf.deleted_at);
  state.folders = (data.shelf_folders || []).filter((folder) => !folder.deleted_at);
  state.items = (data.shelf_items || []).filter((item) => !item.deleted_at);
  return data;
}

async function addFingerprintsToShelf(fingerprints) {
  const list = [...new Set(fingerprints)].filter(Boolean);
  if (!list.length) return 0;

  try {
    await fetchShelfState();
  } catch (err) {
    toast(`读取书架失败：${err.message}`);
    return 0;
  }
  if (!state.shelves.length) {
    toast('还没有书架，请先到「书架」页新建');
    return 0;
  }

  const shelfId = await pickOption(
    '选择书架',
    state.shelves.map((shelf) => ({ value: shelf.id, label: shelf.name })),
  );
  if (!shelfId) return 0;
  const folderId = await pickOption('选择文件夹', folderOptions(shelfId));
  if (folderId === null) return 0;

  const existing = new Set(
    state.items
      .filter((item) => item.shelf_id === shelfId)
      .map((item) => item.book_fingerprint),
  );
  const fresh = list.filter((fingerprint) => !existing.has(fingerprint));
  const skipped = list.length - fresh.length;
  if (!fresh.length) {
    toast('所选书籍已在该书架中');
    return 0;
  }

  const now = Date.now();
  let order = state.items.filter((item) => item.shelf_id === shelfId
    && (item.folder_id || null) === (folderId || null)).length;
  const newItems = fresh.map((fingerprint) => ({
    id: newId(),
    shelf_id: shelfId,
    folder_id: folderId || null,
    book_fingerprint: fingerprint,
    sort_order: order++,
    created_at: now,
    updated_at: now,
    deleted_at: null,
  }));

  try {
    await pushSync({ shelf_items: newItems });
    state.items = state.items.concat(newItems);
    toast(skipped
      ? `已加入 ${newItems.length} 本，跳过 ${skipped} 本已存在`
      : `已加入 ${newItems.length} 本书`);
    if (state.activeShelfId) loadShelfData();
    return newItems.length;
  } catch (err) {
    toast(`加入书架失败：${err.message}`);
    return 0;
  }
}

function renderShelfTree() {
  const tree = $('shelfTree');
  const parts = [];

  parts.push(`
    <div class="node ${state.activeShelfId === UNASSIGNED ? 'active' : ''}" data-unassigned="1">
      <span class="node-title">📥 未归类</span>
      <span class="count">${state.unassignedTotal}</span>
    </div>
  `);

  if (!state.shelves.length) {
    parts.push('<p class="status">还没有书架，先新建一个。</p>');
  }

  for (const shelf of state.shelves) {
    const shelfActive = state.activeShelfId === shelf.id && !state.activeFolderId;
    const shelfCount = state.items.filter((item) => item.shelf_id === shelf.id).length;
    parts.push(`
      <div class="node shelf-node ${shelfActive ? 'active' : ''}" data-shelf="${escapeHtml(shelf.id)}" draggable="true">
        <span class="node-title">📚 ${escapeHtml(shelf.name)}</span>
        <span class="count">${shelfCount}</span>
        <span class="actions">
          <button class="ghost tiny" data-new-folder="${escapeHtml(shelf.id)}">+目录</button>
          <button class="ghost tiny" data-rename-shelf="${escapeHtml(shelf.id)}">改名</button>
          <button class="ghost tiny" data-delete-shelf="${escapeHtml(shelf.id)}">删除</button>
        </span>
      </div>
    `);

    for (const { folder, depth } of orderedFolders(shelf.id)) {
      const folderCount = state.items.filter((item) => item.folder_id === folder.id).length;
      const folderActive = state.activeFolderId === folder.id;
      parts.push(`
        <div class="node folder-node ${folderActive ? 'active' : ''}" data-folder="${escapeHtml(folder.id)}" draggable="true" style="padding-left:${14 + depth * 16}px">
          <span class="node-title">📁 ${escapeHtml(folder.name)}</span>
          <span class="count">${folderCount}</span>
          <span class="actions">
            <button class="ghost tiny" data-new-sub="${escapeHtml(folder.id)}">+子目录</button>
            <button class="ghost tiny" data-rename-folder="${escapeHtml(folder.id)}">改名</button>
            <button class="ghost tiny" data-move-folder="${escapeHtml(folder.id)}">移动</button>
            <button class="ghost tiny" data-delete-folder="${escapeHtml(folder.id)}">删除</button>
          </span>
        </div>
      `);
    }
  }

  tree.innerHTML = parts.join('');
}

function onTreeClick(event) {
  const button = event.target.closest('button');
  if (button) {
    if (button.dataset.newFolder) createFolder(button.dataset.newFolder, null);
    else if (button.dataset.newSub) {
      const folder = findFolder(button.dataset.newSub);
      if (folder) createFolder(folder.shelf_id, folder.id);
    } else if (button.dataset.renameShelf) renameShelf(button.dataset.renameShelf);
    else if (button.dataset.deleteShelf) deleteShelf(button.dataset.deleteShelf);
    else if (button.dataset.renameFolder) renameFolder(button.dataset.renameFolder);
    else if (button.dataset.moveFolder) moveFolder(button.dataset.moveFolder);
    else if (button.dataset.deleteFolder) deleteFolder(button.dataset.deleteFolder);
    return;
  }

  const node = event.target.closest('[data-unassigned], [data-shelf], [data-folder]');
  if (!node) return;
  if (node.dataset.unassigned) {
    state.activeShelfId = UNASSIGNED;
    state.activeFolderId = null;
  } else if (node.dataset.shelf) {
    state.activeShelfId = node.dataset.shelf;
    state.activeFolderId = null;
  } else if (node.dataset.folder) {
    const folder = findFolder(node.dataset.folder);
    if (!folder) return;
    state.activeShelfId = folder.shelf_id;
    state.activeFolderId = folder.id;
  }
  state.selected.clear();
  renderShelfTree();
  renderShelfBody();
}

function renderShelfBody() {
  if (state.activeShelfId === UNASSIGNED) {
    renderUnassignedBody();
    return;
  }

  const shelf = state.shelves.find((item) => item.id === state.activeShelfId);
  if (!shelf) {
    $('shelfTitle').textContent = '选择左侧书架';
    $('shelfCount').textContent = '';
    $('shelfBody').innerHTML = '<p class="status">在左侧选择一个书架，或查看“未归类”书籍。</p>';
    return;
  }

  const activeFolder = state.activeFolderId ? findFolder(state.activeFolderId) : null;
  $('shelfTitle').textContent = activeFolder
    ? `📚 ${shelf.name} / 📁 ${folderPath(activeFolder.id)}`
    : `📚 ${shelf.name}`;
  const shelfItemCount = state.items.filter((item) => item.shelf_id === shelf.id).length;
  $('shelfCount').textContent = `${shelfItemCount} 本`;

  const assigned = new Set(state.items.filter((item) => item.shelf_id === shelf.id).map((item) => item.book_fingerprint));
  const candidates = state.shelfBooks.filter((book) => !assigned.has(book.fingerprint));
  const targetFolderId = activeFolder ? activeFolder.id : '';
  const folderSelect = folderOptionList(shelf.id, targetFolderId);

  const picker = candidates.length
    ? `<select id="addBookSelect">${candidates.map((book) => `<option value="${escapeHtml(book.fingerprint)}">${escapeHtml(book.title)}${book.author ? ` · ${escapeHtml(book.author)}` : ''}</option>`).join('')}</select>
       <select id="addFolderSelect" title="加入到的文件夹">${folderSelect}</select>
       <button id="addBookBtn">加入书架</button>`
    : '<span class="status">所有书籍都已在这个书架里。</span>';

  $('shelfBody').innerHTML = `
    <div class="toolbar add-book-bar">${picker}</div>
    <div id="batchBar" class="batch-bar">
      <label class="batch-check"><input type="checkbox" id="pickAll" /> 全选</label>
      <span class="meta">已选 <b id="batchCount">0</b> 本</span>
      <select id="batchFolder" class="mini-select" title="批量移动到的文件夹">${folderSelect}</select>
      <button id="batchMoveBtn" class="small" disabled>移动</button>
      <button id="batchRemoveBtn" class="danger small" disabled>移出</button>
    </div>
    <div id="shelfContent" class="shelf-content"></div>
  `;

  $('addBookBtn')?.addEventListener('click', () => {
    const fingerprint = $('addBookSelect')?.value;
    const folderId = $('addFolderSelect')?.value || null;
    if (fingerprint) addShelfItem(shelf.id, folderId, fingerprint);
  });

  $('batchMoveBtn')?.addEventListener('click', batchMoveSelected);
  $('batchRemoveBtn')?.addEventListener('click', batchRemoveSelected);
  $('pickAll')?.addEventListener('change', toggleSelectAll);

  renderShelfContent(shelf, activeFolder ? activeFolder.id : null);
  syncBatchBar();
}

function renderShelfContent(shelf, rootFolderId) {
  const container = $('shelfContent');
  if (!container) return;

  const knownFolderIds = new Set(state.folders.map((folder) => folder.id));
  const itemsAt = (folderId) => state.items.filter((item) => {
    if (item.shelf_id !== shelf.id) return false;
    const current = item.folder_id || null;
    if (folderId === null) return current === null || !knownFolderIds.has(current);
    return current === folderId;
  });
  const childrenOf = (folderId) => orderedFolders(shelf.id)
    .map((entry) => entry.folder)
    .filter((folder) => (folder.parent_folder_id || null) === folderId);

  const html = [];
  html.push(renderItemList(shelf, itemsAt(rootFolderId)));
  for (const child of childrenOf(rootFolderId)) {
    html.push(renderFolderBlock(shelf, child, 0));
  }
  container.innerHTML = html.join('') || '<p class="status">这个位置还没有内容。</p>';
  bindShelfContentEvents(container);
}

function renderFolderBlock(shelf, folder, depth) {
  const items = state.items.filter((item) => item.shelf_id === shelf.id && item.folder_id === folder.id);
  const children = orderedFolders(shelf.id)
    .map((entry) => entry.folder)
    .filter((child) => child.parent_folder_id === folder.id);
  return `
    <section class="folder-block" style="margin-left:${depth * 14}px">
      <div class="folder-head">📁 ${escapeHtml(folder.name)} <span class="count">${items.length}</span></div>
      ${renderItemList(shelf, items)}
      ${children.map((child) => renderFolderBlock(shelf, child, depth + 1)).join('')}
    </section>
  `;
}

function renderItemList(shelf, items) {
  if (!items.length) return '<p class="empty">空</p>';
  return `<div class="book-rows">${items.map((item) => {
    const book = bookLookup(item.book_fingerprint);
    const title = book ? book.title : `[已删除] ${item.book_fingerprint}`;
    const itemOptions = folderOptionList(shelf.id, item.folder_id || '');
    const pct = bookProgress(item.book_fingerprint);
    return `
      <div class="book-row" draggable="true" data-item="${escapeHtml(item.id)}">
        <input type="checkbox" class="pick-box" data-pick="${escapeHtml(item.id)}" ${state.selected.has(item.id) ? 'checked' : ''} />
        <span class="book-row-title" title="${escapeHtml(title)}">${escapeHtml(title)}</span>
        ${pct == null ? '' : `<span class="meta progress-tag" title="阅读进度">${Math.round(pct * 100)}%</span>`}
        <select class="mini-select" data-move-item="${escapeHtml(item.id)}" title="移动到文件夹">${itemOptions}</select>
        <button class="ghost tiny" data-remove-item="${escapeHtml(item.id)}">移出</button>
      </div>
    `;
  }).join('')}</div>`;
}

function bindShelfContentEvents(container) {
  container.querySelectorAll('[data-move-item]').forEach((select) => {
    select.addEventListener('change', () => moveShelfItem(select.dataset.moveItem, select.value || null));
  });
  container.querySelectorAll('[data-remove-item]').forEach((btn) => {
    btn.addEventListener('click', () => removeShelfItem(btn.dataset.removeItem));
  });
  container.querySelectorAll('[data-pick]').forEach((box) => {
    box.addEventListener('change', () => {
      if (box.checked) state.selected.add(box.dataset.pick);
      else state.selected.delete(box.dataset.pick);
      syncBatchBar();
    });
  });
  container.querySelectorAll('.book-row[data-item]').forEach((row) => {
    row.addEventListener('dragstart', (event) => {
      const id = row.dataset.item;
      const ids = state.selected.has(id) && state.selected.size > 1
        ? [...state.selected]
        : [id];
      state.drag = { kind: 'item', ids };
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', ids.join(','));
      row.classList.add('dragging');
    });
    row.addEventListener('dragend', () => {
      row.classList.remove('dragging');
      state.drag = null;
      clearDropTargets();
    });
    row.addEventListener('dragover', (event) => {
      if (!state.drag || state.drag.kind !== 'item') return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      row.classList.add('drop-target');
    });
    row.addEventListener('dragleave', () => row.classList.remove('drop-target'));
    row.addEventListener('drop', (event) => {
      if (!state.drag || state.drag.kind !== 'item') return;
      event.preventDefault();
      event.stopPropagation();
      row.classList.remove('drop-target');
      const rect = row.getBoundingClientRect();
      dropItemsOnItem([...state.drag.ids], row.dataset.item, event.clientY < rect.top + rect.height / 2);
    });
  });
}

/* ------------------------------------------------------------------ */
/* Shelf drag & drop + batch selection                                 */
/* ------------------------------------------------------------------ */

function clearDropTargets() {
  document.querySelectorAll('.drop-target').forEach((el) => el.classList.remove('drop-target'));
}

function toggleSelectAll() {
  const checked = $('pickAll').checked;
  const boxes = $('shelfContent')?.querySelectorAll('[data-pick]') || [];
  boxes.forEach((box) => {
    box.checked = checked;
    if (checked) state.selected.add(box.dataset.pick);
    else state.selected.delete(box.dataset.pick);
  });
  syncBatchBar();
}

function syncBatchBar() {
  const boxes = $('shelfContent')?.querySelectorAll('[data-pick]') || [];
  const valid = [...state.selected].filter((id) => state.items.some((item) => item.id === id));
  if (valid.length !== state.selected.size) {
    state.selected = new Set(valid);
  }
  if ($('batchCount')) $('batchCount').textContent = valid.length;
  if ($('batchMoveBtn')) $('batchMoveBtn').disabled = valid.length === 0;
  if ($('batchRemoveBtn')) $('batchRemoveBtn').disabled = valid.length === 0;
  if ($('pickAll')) {
    $('pickAll').checked = boxes.length > 0 && [...boxes].every((box) => box.checked);
  }
}

async function batchMoveSelected() {
  const ids = [...state.selected];
  if (!ids.length || !state.activeShelfId || state.activeShelfId === UNASSIGNED) return;
  const folderId = $('batchFolder')?.value || null;
  await moveShelfItems(ids, state.activeShelfId, folderId);
}

async function batchRemoveSelected() {
  const ids = [...state.selected];
  if (!ids.length) return;
  if (!confirm(`将选中的 ${ids.length} 本书移出书架？（书籍本身不会被删除）`)) return;
  const now = Date.now();
  const updates = ids
    .map((id) => state.items.find((item) => item.id === id))
    .filter(Boolean)
    .map((item) => Object.assign({}, item, { deleted_at: now, updated_at: now }));
  if (!updates.length) return;
  try {
    await pushSync({ shelf_items: updates });
    state.selected.clear();
    toast(`已移出 ${updates.length} 本书`);
    await loadShelfData();
  } catch (err) { toast(`移出失败：${err.message}`); }
}

async function moveShelfItems(ids, shelfId, folderId) {
  const moving = ids
    .map((id) => state.items.find((item) => item.id === id))
    .filter(Boolean);
  if (!moving.length) return;

  const movingIds = new Set(moving.map((item) => item.id));
  const existing = new Set(
    state.items
      .filter((item) => item.shelf_id === shelfId && !movingIds.has(item.id))
      .map((item) => item.book_fingerprint),
  );
  if (moving.some((item) => existing.has(item.book_fingerprint))) {
    toast('目标书架已包含这本书，已跳过');
    return;
  }

  const maxOrder = Math.max(
    -1,
    ...state.items
      .filter((item) => item.shelf_id === shelfId && (item.folder_id || null) === (folderId || null) && !movingIds.has(item.id))
      .map((item) => item.sort_order),
  );
  const now = Date.now();
  const updates = moving.map((item, index) => Object.assign({}, item, {
    shelf_id: shelfId,
    folder_id: folderId || null,
    sort_order: maxOrder + 1 + index,
    updated_at: now,
  }));
  try {
    await pushSync({ shelf_items: updates });
    state.selected.clear();
    toast(updates.length > 1 ? `已移动 ${updates.length} 本书` : '已移动');
    await loadShelfData();
  } catch (err) { toast(`移动失败：${err.message}`); }
}

async function dropItemsOnItem(ids, targetId, before) {
  const target = state.items.find((item) => item.id === targetId);
  if (!target || ids.includes(targetId)) return;
  const moving = ids
    .map((id) => state.items.find((item) => item.id === id))
    .filter(Boolean);
  if (!moving.length) return;

  const shelfId = target.shelf_id;
  const folderId = target.folder_id || null;
  const movingIds = new Set(moving.map((item) => item.id));
  const existing = new Set(
    state.items
      .filter((item) => item.shelf_id === shelfId && !movingIds.has(item.id))
      .map((item) => item.book_fingerprint),
  );
  if (moving.some((item) => existing.has(item.book_fingerprint))) {
    toast('目标书架已包含这本书，已跳过');
    return;
  }

  const siblings = state.items
    .filter((item) => item.shelf_id === shelfId && (item.folder_id || null) === folderId && !movingIds.has(item.id))
    .sort((a, b) => a.sort_order - b.sort_order);
  const targetIndex = siblings.findIndex((item) => item.id === targetId);
  if (targetIndex < 0) return;
  siblings.splice(before ? targetIndex : targetIndex + 1, 0, ...moving);

  const now = Date.now();
  const updates = siblings.map((item, index) => Object.assign({}, item, {
    shelf_id: shelfId,
    folder_id: folderId,
    sort_order: index,
    updated_at: now,
  }));
  try {
    await pushSync({ shelf_items: updates });
    state.selected.clear();
    await loadShelfData();
  } catch (err) { toast(`移动失败：${err.message}`); }
}

async function reorderShelves(dragId, targetId, before) {
  if (dragId === targetId) return;
  const ordered = state.shelves
    .slice()
    .sort((a, b) => (a.sort_order - b.sort_order) || a.name.localeCompare(b.name, 'zh-CN'));
  const from = ordered.findIndex((shelf) => shelf.id === dragId);
  if (from < 0) return;
  const [moved] = ordered.splice(from, 1);
  const targetIndex = ordered.findIndex((shelf) => shelf.id === targetId);
  if (targetIndex < 0) return;
  ordered.splice(before ? targetIndex : targetIndex + 1, 0, moved);

  const now = Date.now();
  const updates = ordered.map((shelf, index) => Object.assign({}, shelf, {
    sort_order: index,
    updated_at: now,
  }));
  try {
    await pushSync({ shelves: updates });
    await loadShelfData();
  } catch (err) { toast(`排序失败：${err.message}`); }
}

async function reorderFolders(dragId, targetId, before) {
  const drag = findFolder(dragId);
  const target = findFolder(targetId);
  if (!drag || !target || drag.shelf_id !== target.shelf_id) return;
  const parent = target.parent_folder_id || null;
  const siblings = state.folders
    .filter((folder) => folder.shelf_id === drag.shelf_id
      && (folder.parent_folder_id || null) === parent
      && folder.id !== dragId)
    .sort((a, b) => (a.sort_order - b.sort_order) || a.name.localeCompare(b.name, 'zh-CN'));
  const targetIndex = siblings.findIndex((folder) => folder.id === targetId);
  if (targetIndex < 0) return;
  siblings.splice(before ? targetIndex : targetIndex + 1, 0, drag);

  const now = Date.now();
  const updates = siblings.map((folder, index) => Object.assign({}, folder, {
    parent_folder_id: parent,
    sort_order: index,
    updated_at: now,
  }));
  try {
    await pushSync({ shelf_folders: updates });
    await loadShelfData();
  } catch (err) { toast(`排序失败：${err.message}`); }
}

async function reparentFolder(folderId, parentId) {
  const folder = findFolder(folderId);
  if (!folder) return;
  if ((folder.parent_folder_id || null) === (parentId || null)) return;
  const siblings = state.folders.filter((item) => item.shelf_id === folder.shelf_id
    && (item.parent_folder_id || null) === (parentId || null)
    && item.id !== folderId);
  try {
    await pushSync({
      shelf_folders: [Object.assign({}, folder, {
        parent_folder_id: parentId || null,
        sort_order: siblings.length,
        updated_at: Date.now(),
      })],
    });
    toast('文件夹已移动');
    await loadShelfData();
  } catch (err) { toast(`移动失败：${err.message}`); }
}

function treeDropAllowed(node) {
  const drag = state.drag;
  if (!drag) return false;
  if (node.dataset.unassigned) return false;

  if (node.dataset.shelf) {
    if (drag.kind === 'shelf') return drag.id !== node.dataset.shelf;
    if (drag.kind === 'folder') {
      const folder = findFolder(drag.id);
      return Boolean(folder) && folder.shelf_id === node.dataset.shelf;
    }
    return drag.kind === 'item';
  }

  if (node.dataset.folder) {
    if (drag.kind === 'shelf') return false;
    if (drag.kind === 'folder') {
      if (drag.id === node.dataset.folder) return false;
      return !descendantFolderIds(drag.id).has(node.dataset.folder);
    }
    return drag.kind === 'item';
  }
  return false;
}

function bindTreeDragEvents() {
  const tree = $('shelfTree');

  tree.addEventListener('dragstart', (event) => {
    const node = event.target.closest('[data-shelf], [data-folder]');
    if (!node) return;
    if (node.dataset.folder) {
      state.drag = { kind: 'folder', id: node.dataset.folder };
    } else {
      state.drag = { kind: 'shelf', id: node.dataset.shelf };
    }
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData('text/plain', state.drag.id);
    node.classList.add('dragging');
  });

  tree.addEventListener('dragend', () => {
    tree.querySelectorAll('.dragging').forEach((node) => node.classList.remove('dragging'));
    state.drag = null;
    clearDropTargets();
  });

  tree.addEventListener('dragover', (event) => {
    const node = event.target.closest('[data-shelf], [data-folder], [data-unassigned]');
    if (!node || !treeDropAllowed(node)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    clearDropTargets();
    node.classList.add('drop-target');
  });

  tree.addEventListener('dragleave', (event) => {
    const node = event.target.closest('[data-shelf], [data-folder]');
    if (node && !node.contains(event.relatedTarget)) node.classList.remove('drop-target');
  });

  tree.addEventListener('drop', async (event) => {
    const node = event.target.closest('[data-shelf], [data-folder]');
    if (!node || !state.drag || !treeDropAllowed(node)) return;
    event.preventDefault();
    const drag = state.drag;
    state.drag = null;
    clearDropTargets();
    tree.querySelectorAll('.dragging').forEach((el) => el.classList.remove('dragging'));

    const rect = node.getBoundingClientRect();
    const before = event.clientY < rect.top + rect.height / 2;

    if (drag.kind === 'item') {
      if (node.dataset.folder) {
        const folder = findFolder(node.dataset.folder);
        if (folder) await moveShelfItems(drag.ids, folder.shelf_id, folder.id);
      } else {
        await moveShelfItems(drag.ids, node.dataset.shelf, null);
      }
      return;
    }

    if (drag.kind === 'shelf') {
      if (node.dataset.shelf) await reorderShelves(drag.id, node.dataset.shelf, before);
      return;
    }

    if (drag.kind === 'folder') {
      const folder = findFolder(drag.id);
      if (!folder) return;
      if (node.dataset.shelf) {
        await reparentFolder(drag.id, null);
        return;
      }
      const targetFolder = findFolder(node.dataset.folder);
      if (!targetFolder || targetFolder.shelf_id !== folder.shelf_id) return;
      if ((folder.parent_folder_id || null) === (targetFolder.parent_folder_id || null)) {
        await reorderFolders(drag.id, targetFolder.id, before);
      } else {
        await reparentFolder(drag.id, targetFolder.id);
      }
    }
  });
}

function renderUnassignedBody() {
  $('shelfTitle').textContent = '📥 未归类书籍';
  $('shelfCount').textContent = `${state.unassignedTotal} 本`;

  if (!state.unassignedBooks.length) {
    $('shelfBody').innerHTML = '<p class="status">没有未归类的书籍。</p>';
    return;
  }

  const rows = state.unassignedBooks.map((book) => {
    const pct = bookProgress(book.fingerprint);
    return `
    <div class="book-row">
      <span class="book-row-title" title="${escapeHtml(book.title)}">${escapeHtml(book.title)} <span class="meta">${escapeHtml(book.author || '')}</span></span>
      ${pct == null ? '' : `<span class="meta progress-tag">${Math.round(pct * 100)}%</span>`}
      <button class="ghost tiny" data-assign-book="${escapeHtml(book.fingerprint)}">加入书架</button>
    </div>
  `;
  }).join('');
  const more = state.unassignedTotal > state.unassignedBooks.length
    ? `<p class="status">仅显示前 ${state.unassignedBooks.length} 本，共 ${state.unassignedTotal} 本。</p>`
    : '';
  $('shelfBody').innerHTML = `<div class="book-rows">${rows}</div>${more}`;
  $('shelfBody').querySelectorAll('[data-assign-book]').forEach((btn) => {
    btn.addEventListener('click', () => assignBook(btn.dataset.assignBook));
  });
}

let pickerResolve = null;

function pickOption(title, options, value = '') {
  return new Promise((resolve) => {
    pickerResolve = resolve;
    $('pickerTitle').textContent = title;
    $('pickerSelect').innerHTML = options
      .map((option) => `<option value="${escapeHtml(option.value)}" ${option.value === value ? 'selected' : ''}>${escapeHtml(option.label)}</option>`)
      .join('');
    $('picker').hidden = false;
  });
}

function closePicker(value) {
  $('picker').hidden = true;
  const resolve = pickerResolve;
  pickerResolve = null;
  if (resolve) resolve(value);
}

async function createShelf() {
  const name = prompt('书架名称');
  if (!name || !name.trim()) return;
  const now = Date.now();
  try {
    await pushSync({
      shelves: [{
        id: newId(),
        name: name.trim(),
        sort_order: state.shelves.length,
        updated_at: now,
        deleted_at: null,
      }],
    });
    toast('书架已创建');
    await loadShelfData();
  } catch (err) { toast(`创建书架失败：${err.message}`); }
}

async function renameShelf(id) {
  const shelf = state.shelves.find((item) => item.id === id);
  const name = prompt('新的书架名称', shelf?.name || '');
  if (!shelf || !name || !name.trim()) return;
  try {
    await pushSync({ shelves: [Object.assign({}, shelf, { name: name.trim(), updated_at: Date.now() })] });
    toast('书架已改名');
    await loadShelfData();
  } catch (err) { toast(`改名失败：${err.message}`); }
}

async function deleteShelf(id) {
  const shelf = state.shelves.find((item) => item.id === id);
  if (!shelf || !confirm(`删除书架「${shelf.name}」？（书籍本身不会被删除）`)) return;
  const now = Date.now();
  const folders = foldersOf(id).map((folder) => Object.assign({}, folder, { deleted_at: now, updated_at: now }));
  const items = state.items.filter((item) => item.shelf_id === id).map((item) => Object.assign({}, item, { deleted_at: now, updated_at: now }));
  try {
    await pushSync({
      shelves: [Object.assign({}, shelf, { deleted_at: now, updated_at: now })],
      shelf_folders: folders,
      shelf_items: items,
    });
    if (state.activeShelfId === id) {
      state.activeShelfId = null;
      state.activeFolderId = null;
    }
    toast('书架已删除');
    await loadShelfData();
  } catch (err) { toast(`删除书架失败：${err.message}`); }
}

async function createFolder(shelfId, parentId) {
  const name = prompt('文件夹名称');
  if (!name || !name.trim()) return;
  const now = Date.now();
  try {
    await pushSync({
      shelf_folders: [{
        id: newId(),
        shelf_id: shelfId,
        parent_folder_id: parentId,
        name: name.trim(),
        sort_order: foldersOf(shelfId).length,
        updated_at: now,
        deleted_at: null,
      }],
    });
    toast('文件夹已创建');
    await loadShelfData();
  } catch (err) { toast(`创建文件夹失败：${err.message}`); }
}

async function renameFolder(id) {
  const folder = findFolder(id);
  const name = prompt('新的文件夹名称', folder?.name || '');
  if (!folder || !name || !name.trim()) return;
  try {
    await pushSync({ shelf_folders: [Object.assign({}, folder, { name: name.trim(), updated_at: Date.now() })] });
    toast('文件夹已改名');
    await loadShelfData();
  } catch (err) { toast(`改名失败：${err.message}`); }
}

async function moveFolder(id) {
  const folder = findFolder(id);
  if (!folder) return;
  const invalid = descendantFolderIds(id);
  const options = folderOptions(folder.shelf_id, invalid);
  const parentId = await pickOption(`移动「${folder.name}」到`, options, folder.parent_folder_id || '');
  if (parentId === null) return;
  if ((folder.parent_folder_id || '') === parentId) return;
  try {
    await pushSync({
      shelf_folders: [Object.assign({}, folder, {
        parent_folder_id: parentId || null,
        updated_at: Date.now(),
      })],
    });
    toast('文件夹已移动');
    await loadShelfData();
  } catch (err) { toast(`移动失败：${err.message}`); }
}

async function deleteFolder(id) {
  const folder = findFolder(id);
  if (!folder || !confirm(`删除文件夹「${folder.name}」及其子目录？其中书籍会回到书架根目录。`)) return;
  const now = Date.now();
  const ids = descendantFolderIds(id);
  const folders = state.folders.filter((item) => ids.has(item.id)).map((item) => Object.assign({}, item, { deleted_at: now, updated_at: now }));
  const items = state.items
    .filter((item) => item.folder_id && ids.has(item.folder_id))
    .map((item) => Object.assign({}, item, { folder_id: null, updated_at: now }));
  try {
    await pushSync({ shelf_folders: folders, shelf_items: items });
    if (state.activeFolderId && ids.has(state.activeFolderId)) state.activeFolderId = null;
    toast('文件夹已删除');
    await loadShelfData();
  } catch (err) { toast(`删除文件夹失败：${err.message}`); }
}

async function addShelfItem(shelfId, folderId, fingerprint) {
  const duplicate = state.items.some((item) => item.shelf_id === shelfId && item.book_fingerprint === fingerprint);
  if (duplicate) {
    toast('这本书已在该书架中');
    return;
  }
  const now = Date.now();
  try {
    await pushSync({
      shelf_items: [{
        id: newId(),
        shelf_id: shelfId,
        folder_id: folderId,
        book_fingerprint: fingerprint,
        sort_order: state.items.filter((item) => item.shelf_id === shelfId && (item.folder_id || null) === (folderId || null)).length,
        created_at: now,
        updated_at: now,
        deleted_at: null,
      }],
    });
    toast('已加入书架');
    await loadShelfData();
  } catch (err) { toast(`加入书架失败：${err.message}`); }
}

async function moveShelfItem(id, folderId) {
  const item = state.items.find((entry) => entry.id === id);
  if (!item) return;
  try {
    await pushSync({
      shelf_items: [Object.assign({}, item, { folder_id: folderId, updated_at: Date.now() })],
    });
    await loadShelfData();
  } catch (err) {
    toast(`移动失败：${err.message}`);
    await loadShelfData();
  }
}

async function removeShelfItem(id) {
  const item = state.items.find((entry) => entry.id === id);
  if (!item) return;
  try {
    await pushSync({ shelf_items: [Object.assign({}, item, { deleted_at: Date.now(), updated_at: Date.now() })] });
    toast('已移出书架');
    await loadShelfData();
  } catch (err) { toast(`移出失败：${err.message}`); }
}

async function assignBook(fingerprint) {
  if (!state.shelves.length) {
    toast('请先新建书架');
    return;
  }
  const shelfId = await pickOption('选择书架', state.shelves.map((shelf) => ({ value: shelf.id, label: shelf.name })));
  if (!shelfId) return;
  const folderId = await pickOption('选择文件夹', folderOptions(shelfId));
  if (folderId === null) return;
  await addShelfItem(shelfId, folderId || null, fingerprint);
}

/* ------------------------------------------------------------------ */
/* Statistics                                                          */
/* ------------------------------------------------------------------ */

async function loadStats() {
  try {
    const days = state.statsDays;
    const stats = await api(`/stats?days=${days}`);
    $('statTotal').textContent = fmtDuration(stats.total_duration_ms);
    $('statSessions').textContent = stats.session_count;
    $('statDays').textContent = days === 365 ? '近 1 年' : `近 ${days} 天`;
    renderDaily(stats.daily || []);
    renderBookStats(stats.by_book || []);
    renderRecent(stats.recent || []);
  } catch (err) {
    $('statDaily').innerHTML = `<p class="status">统计加载失败：${escapeHtml(err.message)}</p>`;
  }
}

function renderDaily(daily) {
  if (!daily.length) {
    $('statDaily').innerHTML = '<p class="status">还没有阅读记录。</p>';
    return;
  }
  const max = Math.max(1, ...daily.map((day) => day.duration_ms));
  $('statDaily').innerHTML = daily.map((day) => `
    <div class="bar-row">
      <span class="bar-label">${escapeHtml(day.date.slice(5))}</span>
      <span class="bar-track"><span class="bar" style="width:${Math.max(2, (day.duration_ms / max) * 100)}%"></span></span>
      <span class="meta">${fmtDuration(day.duration_ms)}</span>
    </div>
  `).join('');
}

function renderBookStats(books) {
  if (!books.length) {
    $('statBooks').innerHTML = '<p class="status">暂无远程书籍阅读记录（纯本地书籍只统计总时长）。</p>';
    return;
  }
  const max = Math.max(1, ...books.map((book) => book.duration_ms));
  $('statBooks').innerHTML = books.map((book) => `
    <div class="bar-row">
      <span class="bar-label" title="${escapeHtml(book.book_fingerprint)}">${escapeHtml(book.title || book.book_fingerprint)}</span>
      <span class="bar-track"><span class="bar" style="width:${Math.max(2, (book.duration_ms / max) * 100)}%"></span></span>
      <span class="meta">${fmtDuration(book.duration_ms)}</span>
    </div>
  `).join('');
}

function renderRecent(sessions) {
  if (!sessions.length) {
    $('statRecent').innerHTML = '<p class="status">还没有阅读记录。</p>';
    return;
  }
  $('statRecent').innerHTML = sessions.map((session) => {
    const title = session.title || (session.is_local_only ? '本地书籍（仅统计时长）' : session.book_fingerprint || '未知书籍');
    return `
      <div class="timeline-row">
        <span class="time">${escapeHtml(fmtDateTime(session.started_at))}</span>
        <span class="grow">${escapeHtml(title)}</span>
        <span class="meta">${fmtDuration(session.duration_ms)} · ${escapeHtml(session.device_id || '未知设备')}</span>
      </div>
    `;
  }).join('');
}

/* ------------------------------------------------------------------ */
/* Reading progress & annotations                                      */
/* ------------------------------------------------------------------ */

async function ensureReadingBooks(fingerprints) {
  const missing = [...new Set(fingerprints)]
    .filter((fingerprint) => fingerprint && !bookLookup(fingerprint));
  if (!missing.length) return;
  const fetched = await Promise.all(missing.map((fingerprint) => (
    api(`/books/${encodeURIComponent(fingerprint)}`).catch(() => null)
  )));
  for (const book of fetched) {
    if (book && book.fingerprint) state.readingBooks.set(book.fingerprint, book);
  }
}

function readingBookTitle(fingerprint) {
  const book = bookLookup(fingerprint);
  return book ? book.title : `未知书籍（${String(fingerprint || '').slice(0, 12)}…）`;
}

function anchorLabel(anchor) {
  if (!anchor) return '';
  if (anchor.chapter_title) return anchor.chapter_title;
  if (typeof anchor.page_index === 'number') return `第 ${anchor.page_index + 1} 页`;
  if (typeof anchor.chapter_index === 'number') return `第 ${anchor.chapter_index + 1} 章`;
  if (anchor.href) return String(anchor.href).split('/').pop() || '';
  return '';
}

const ANNOTATION_KIND_LABELS = { bookmark: '书签', highlight: '划线' };

async function loadReading() {
  $('readingProgress').innerHTML = '<p class="status">正在加载阅读数据...</p>';
  $('readingAnnotations').innerHTML = '<p class="status">正在加载标注...</p>';
  try {
    const data = await api('/sync/pull?since=0');
    applyProgress(data.progress);
    state.annotations = (data.annotations || []).filter((item) => !item.deleted_at);
    await ensureReadingBooks([
      ...(data.progress || []).map((entry) => entry.book_fingerprint),
      ...state.annotations.map((item) => item.book_fingerprint),
    ]);
    populateAnnotationBooks();
    renderReading();
  } catch (err) {
    $('readingProgress').innerHTML = `<p class="status">阅读数据加载失败：${escapeHtml(err.message)}</p>`;
    $('readingAnnotations').innerHTML = '';
  }
}

function populateAnnotationBooks() {
  const select = $('annotationBookFilter');
  const books = [...new Set(state.annotations.map((item) => item.book_fingerprint))]
    .map((fingerprint) => ({ fingerprint, title: readingBookTitle(fingerprint) }))
    .sort((a, b) => a.title.localeCompare(b.title, 'zh-CN'));
  if (!books.some((book) => book.fingerprint === state.annotationBook)) state.annotationBook = '';
  select.innerHTML = ['<option value="">全部书籍</option>']
    .concat(books.map((book) => `<option value="${escapeHtml(book.fingerprint)}">${escapeHtml(book.title)}</option>`))
    .join('');
  select.value = state.annotationBook;
}

function renderReading() {
  renderReadingProgress();
  renderAnnotations();
}

function renderReadingProgress() {
  const entries = [...state.progressByBook.values()]
    .sort((a, b) => (b.updated_at || 0) - (a.updated_at || 0));
  $('readingProgressCount').textContent = entries.length ? `${entries.length} 本` : '';
  if (!entries.length) {
    $('readingProgress').innerHTML = '<p class="status">还没有阅读进度。在阅读 App 中读书并同步后，这里会显示每本书的进度。</p>';
    return;
  }

  $('readingProgress').innerHTML = entries.map((entry) => {
    const fingerprint = entry.book_fingerprint;
    const raw = entry.anchor ? Number(entry.anchor.progress) : NaN;
    const pct = Number.isFinite(raw) ? Math.min(1, Math.max(0, raw)) : 0;
    const book = bookLookup(fingerprint);
    const device = entry.device_name || entry.device_id || '未知设备';
    const chapter = anchorLabel(entry.anchor);
    return `
      <div class="reading-row ${book ? 'clickable' : ''}" ${book ? `data-reading-book="${escapeHtml(fingerprint)}"` : ''}>
        <div class="reading-main">
          <div class="reading-title">${escapeHtml(readingBookTitle(fingerprint))}${book && book.author ? `<span class="meta"> · ${escapeHtml(book.author)}</span>` : ''}</div>
          <div class="progress-track" title="已读 ${Math.round(pct * 100)}%"><i style="width:${Math.max(2, pct * 100)}%"></i></div>
          <div class="meta">${chapter ? `${escapeHtml(chapter)} · ` : ''}${escapeHtml(device)} · ${escapeHtml(fmtDateTime(entry.updated_at))}</div>
        </div>
        <div class="reading-pct">${Math.round(pct * 100)}%</div>
      </div>
    `;
  }).join('');

  $('readingProgress').querySelectorAll('[data-reading-book]').forEach((row) => {
    row.addEventListener('click', () => openReader(row.dataset.readingBook));
  });
}

function renderAnnotations() {
  const all = state.annotations.slice()
    .sort((a, b) => (b.updated_at || 0) - (a.updated_at || 0));
  const items = all.filter((item) => (
    (!state.annotationKind || item.kind === state.annotationKind)
    && (!state.annotationBook || item.book_fingerprint === state.annotationBook)
  ));
  $('readingAnnotationCount').textContent = items.length ? `${items.length} 条` : '';
  if (!items.length) {
    $('readingAnnotations').innerHTML = all.length
      ? '<p class="status">当前筛选条件下没有标注。</p>'
      : '<p class="status">还没有同步的标注。在阅读 App 中添加书签或划线后会同步到这里。</p>';
    return;
  }

  $('readingAnnotations').innerHTML = items.map((item) => {
    const book = bookLookup(item.book_fingerprint);
    const chapter = anchorLabel(item.anchor_start);
    const kind = ANNOTATION_KIND_LABELS[item.kind] || '标注';
    const quote = item.quote ? `<blockquote>${escapeHtml(item.quote)}</blockquote>` : '';
    const note = item.note ? `<p class="annotation-note">${escapeHtml(item.note)}</p>` : '';
    return `
      <div class="annotation-item ${book ? 'clickable' : ''}" ${book ? `data-reading-book="${escapeHtml(item.book_fingerprint)}"` : ''}>
        <div class="annotation-head">
          <span class="badge ${item.kind === 'highlight' ? 'upload' : ''}">${kind}</span>
          <b class="annotation-book">${escapeHtml(readingBookTitle(item.book_fingerprint))}</b>
          <span class="meta">${chapter ? `${escapeHtml(chapter)} · ` : ''}${escapeHtml(fmtDateTime(item.updated_at))}</span>
        </div>
        ${quote}
        ${note}
      </div>
    `;
  }).join('');

  $('readingAnnotations').querySelectorAll('[data-reading-book]').forEach((row) => {
    row.addEventListener('click', () => openDrawer(row.dataset.readingBook));
  });
}

/* ------------------------------------------------------------------ */
/* Init                                                                */
/* ------------------------------------------------------------------ */

function switchView(view) {
  document.querySelectorAll('#nav button').forEach((btn) => btn.classList.toggle('active', btn.dataset.view === view));
  ['library', 'shelves', 'reading', 'stats'].forEach((name) => { $(`view-${name}`).hidden = name !== view; });
  if (view === 'library') {
    loadProgress().then(() => { if (state.books.length) renderBooks(); });
    if (!state.books.length) loadBooks(true);
  }
  if (view === 'shelves') loadShelfData();
  if (view === 'reading') loadReading();
  if (view === 'stats') loadStats();
}

function init() {
  $('tokenInput').value = state.token;
  $('tokenInput').addEventListener('change', () => {
    state.token = $('tokenInput').value.trim();
    localStorage.setItem('read_token', state.token);
    coverCache.clear();
    toast(state.token ? '已保存访问令牌' : '已清除访问令牌');
    loadBooks(true);
    if (state.activeShelfId) loadShelfData();
  });

  document.querySelectorAll('#nav button').forEach((btn) => {
    btn.addEventListener('click', () => switchView(btn.dataset.view));
  });

  $('scanBtn').addEventListener('click', scanLibrary);

  let searchTimer;
  $('search').addEventListener('input', () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      state.bookQuery = $('search').value.trim();
      loadBooks(true);
    }, 250);
  });
  $('formatFilter').addEventListener('change', () => {
    state.bookFormat = $('formatFilter').value;
    loadBooks(true);
  });
  $('sourceFilter').addEventListener('change', () => {
    state.bookSource = $('sourceFilter').value;
    loadBooks(true);
  });
  $('assignFilter').addEventListener('change', () => {
    state.bookAssigned = $('assignFilter').value;
    loadBooks(true);
  });
  $('sortSelect').addEventListener('change', () => {
    state.bookSort = $('sortSelect').value;
    loadBooks(true);
  });
  $('loadMoreBtn').addEventListener('click', () => loadBooks(false));

  $('fileInput').addEventListener('change', (event) => {
    uploadFiles(event.target.files);
    event.target.value = '';
  });
  $('dropzone').addEventListener('click', (event) => {
    if (event.target.closest('label') || event.target.tagName === 'INPUT') return;
    $('fileInput').click();
  });
  ['dragenter', 'dragover'].forEach((type) => $('dropzone').addEventListener(type, (event) => {
    event.preventDefault();
    $('dropzone').classList.add('drag');
  }));
  ['dragleave', 'drop'].forEach((type) => $('dropzone').addEventListener(type, (event) => {
    event.preventDefault();
    $('dropzone').classList.remove('drag');
  }));
  $('dropzone').addEventListener('drop', (event) => uploadFiles(event.dataTransfer.files));

  $('libAddShelfBtn').addEventListener('click', batchAddSelectedBooks);
  $('libDeleteBtn').addEventListener('click', batchDeleteSelectedBooks);
  $('libClearBtn').addEventListener('click', () => {
    state.selectedBooks.clear();
    renderBooks();
    syncLibBatchBar();
  });

  $('newShelfBtn').addEventListener('click', createShelf);
  $('shelfTree').addEventListener('click', onTreeClick);
  bindTreeDragEvents();

  $('closeDrawer').addEventListener('click', closeDrawer);
  $('closeDrawer2').addEventListener('click', closeDrawer);
  $('saveBook').addEventListener('click', saveBook);
  $('deleteBook').addEventListener('click', deleteBook);
  $('downloadBook').addEventListener('click', downloadBook);
  $('addToShelfBtn').addEventListener('click', addCurrentBookToShelf);
  $('coverInput').addEventListener('change', (event) => {
    uploadCover(event.target.files[0]);
    event.target.value = '';
  });
  $('drawer').addEventListener('click', (event) => { if (event.target.id === 'drawer') closeDrawer(); });

  $('pickerOk').addEventListener('click', () => closePicker($('pickerSelect').value));
  $('pickerCancel').addEventListener('click', () => closePicker(null));
  $('picker').addEventListener('click', (event) => { if (event.target.id === 'picker') closePicker(null); });

  $('previewClose').addEventListener('click', closePreview);
  $('preview').addEventListener('click', (event) => { if (event.target.id === 'preview') closePreview(); });

  $('readBookBtn').addEventListener('click', () => {
    if (state.editing) openReader(state.editing.fingerprint);
  });
  $('readerClose').addEventListener('click', closeReader);
  $('readerPrev').addEventListener('click', () => { if (state.reader) loadReaderChapter(state.reader.index - 1); });
  $('readerNext').addEventListener('click', () => { if (state.reader) loadReaderChapter(state.reader.index + 1); });
  $('readerChapterSelect').addEventListener('change', () => {
    if (state.reader) loadReaderChapter(Number($('readerChapterSelect').value) || 0);
  });

  $('drawerRuleBtn').addEventListener('click', () => {
    if (state.editing) openRuleModal(state.editing.fingerprint);
  });
  $('ruleClose').addEventListener('click', closeRuleModal);
  $('ruleCancelBtn').addEventListener('click', closeRuleModal);
  $('ruleTestBtn').addEventListener('click', testTxtRule);
  $('ruleSaveBtn').addEventListener('click', saveTxtRule);
  $('ruleDefaultBtn').addEventListener('click', () => { $('ruleInput').value = ''; saveTxtRule(); });
  $('ruleModal').addEventListener('click', (event) => { if (event.target.id === 'ruleModal') closeRuleModal(); });

  $('statRange').addEventListener('change', () => {
    state.statsDays = Number($('statRange').value) || 30;
    loadStats();
  });
  $('statRefresh').addEventListener('click', loadStats);

  $('readingRefresh').addEventListener('click', loadReading);
  $('annotationKindFilter').addEventListener('change', () => {
    state.annotationKind = $('annotationKindFilter').value;
    renderAnnotations();
  });
  $('annotationBookFilter').addEventListener('change', () => {
    state.annotationBook = $('annotationBookFilter').value;
    renderAnnotations();
  });

  document.addEventListener('keydown', (event) => {
    if (state.reader) {
      if (event.key === 'Escape') { closeReader(); return; }
      const tag = (event.target && event.target.tagName) || '';
      if (/^(INPUT|TEXTAREA|SELECT)$/.test(tag)) return;
      if (event.key === 'ArrowLeft' && state.reader.index > 0) { loadReaderChapter(state.reader.index - 1); return; }
      if (event.key === 'ArrowRight' && state.reader.index < state.reader.chapters.length - 1) {
        loadReaderChapter(state.reader.index + 1);
        return;
      }
      return;
    }
    if (event.key !== 'Escape') return;
    if (!$('ruleModal').hidden) { closeRuleModal(); return; }
    if (!$('preview').hidden) { closePreview(); return; }
    if (!$('picker').hidden) { closePicker(null); return; }
    if (!$('drawer').hidden) closeDrawer();
  });

  loadProgress().then(() => { if (state.books.length) renderBooks(); });
  loadBooks(true);
  loadExcluded();
  resumeScanIfRunning();
}

init();
