// 管理台前端单元测试：node --test server/web/app.test.js
// app.js 是无模块的浏览器脚本，这里用 vm 沙盒 + 轻量 DOM 桩加载，
// 只测纯函数与渲染/交互行为，不发起真实网络请求（fetch 默认挂起）。
const { describe, it } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const APP_PATH = path.join(__dirname, 'app.js');

function makeElement(tag = 'div') {
  return {
    tagName: tag.toUpperCase(),
    innerHTML: '',
    textContent: '',
    value: '',
    hidden: false,
    disabled: false,
    checked: false,
    dataset: {},
    style: {},
    listeners: {},
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    removeEventListener() {},
    querySelectorAll: () => [],
    querySelector: () => null,
    closest: () => null,
    appendChild() {},
    remove() {},
    click() {},
    focus() {},
  };
}

// grid 需要按选择器返回带事件记录的卡片/复选框桩，其余选择器返回空。
function makeGrid() {
  const el = makeElement('div');
  let html = '';
  Object.defineProperty(el, 'innerHTML', {
    get: () => html,
    set(value) {
      html = String(value);
      el._cards = [...html.matchAll(/<article class="card" data-fp="([^"]+)"/g)].map((m) => {
        const card = makeElement('article');
        card.dataset.fp = m[1];
        return card;
      });
      el._boxes = [...html.matchAll(/data-pick-book="([^"]+)"/g)].map((m) => {
        const box = makeElement('input');
        box.dataset.pickBook = m[1];
        return box;
      });
    },
  });
  el.querySelectorAll = (selector) => {
    if (selector === '.card') return el._cards;
    if (selector === '[data-pick-book]') return el._boxes;
    return [];
  };
  return el;
}

const jsonResponse = (data) => ({
  ok: true,
  status: 200,
  headers: { get: () => 'application/json' },
  json: async () => data,
});

function createHarness() {
  const elements = new Map();
  const document = {
    getElementById(id) {
      if (!elements.has(id)) elements.set(id, id === 'grid' ? makeGrid() : makeElement());
      return elements.get(id);
    },
    querySelectorAll: () => [],
    createElement: (tag) => makeElement(tag),
    createTextNode: (text) => ({ text }),
    addEventListener() {},
    body: makeElement('body'),
  };
  const storage = new Map();
  let fetchHandler = () => new Promise(() => {}); // 默认挂起，init() 不产生副作用
  const context = vm.createContext({
    console,
    URLSearchParams,
    setTimeout,
    clearTimeout,
    document,
    localStorage: {
      getItem: (key) => (storage.has(key) ? storage.get(key) : null),
      setItem: (key, value) => storage.set(key, String(value)),
      removeItem: (key) => storage.delete(key),
    },
    fetch: (...args) => fetchHandler(...args),
    crypto: { randomUUID: () => 'test-uuid' },
    URL: { createObjectURL: () => 'blob:test', revokeObjectURL() {} },
    confirm: () => true,
    alert() {},
  });
  vm.runInContext(fs.readFileSync(APP_PATH, 'utf8'), context, { filename: 'app.js' });
  const refs = vm.runInContext(`({
    state, escapeHtml, fmtSize, fmtDuration, fmtDateTime,
    bookCover, renderSkeletons, renderBooks, loadBooks,
    syncLibBatchBar, openDrawer, closeDrawer,
  })`, context);
  return {
    ...refs,
    el: (id) => document.getElementById(id),
    setFetch: (fn) => { fetchHandler = fn; },
  };
}

function sampleBook(overrides = {}) {
  return {
    fingerprint: 'fp-1',
    title: '示例书籍',
    author: '示例作者',
    format: 'txt',
    file_size: 2048,
    source_kind: 'books_ro',
    has_cover: false,
    ...overrides,
  };
}

function withBooks(harness, books, total = books.length) {
  harness.state.books = books;
  harness.state.bookTotal = total;
  harness.state.bookQuery = '';
  harness.state.bookFormat = '';
  harness.state.bookSource = '';
  harness.state.bookAssigned = '';
  harness.state.selectedBooks.clear();
  harness.state.progressByBook = new Map();
  harness.renderBooks();
}

describe('格式化与转义', () => {
  it('escapeHtml 转义全部特殊字符', () => {
    const h = createHarness();
    assert.equal(
      h.escapeHtml('<img src=x onerror="alert(1)">&\''),
      '&lt;img src=x onerror=&quot;alert(1)&quot;&gt;&amp;&#39;',
    );
    assert.equal(h.escapeHtml(null), '');
  });

  it('fmtSize 按 KB / MB 展示', () => {
    const h = createHarness();
    assert.equal(h.fmtSize(0), '0 KB');
    assert.equal(h.fmtSize(2048), '2 KB');
    assert.equal(h.fmtSize(1.5 * 1024 * 1024), '1.5 MB');
    assert.equal(h.fmtSize(5 * 1024 * 1024), '5.0 MB');
  });

  it('fmtDuration 组合小时与分钟', () => {
    const h = createHarness();
    assert.equal(h.fmtDuration(0), '0 分钟');
    assert.equal(h.fmtDuration(30 * 60000), '30 分钟');
    assert.equal(h.fmtDuration(90 * 60000), '1 小时 30 分钟');
  });

  it('fmtDateTime 输出 YYYY-MM-DD HH:mm', () => {
    const h = createHarness();
    assert.equal(h.fmtDateTime(new Date(2026, 2, 5, 7, 8).getTime()), '2026-03-05 07:08');
    assert.equal(h.fmtDateTime(0), '');
  });
});

describe('书库渲染', () => {
  it('renderSkeletons 渲染指定数量的骨架卡片且不含真实书籍', () => {
    const h = createHarness();
    h.renderSkeletons(6);
    const html = h.el('grid').innerHTML;
    assert.equal((html.match(/card skeleton/g) || []).length, 6);
    assert.match(html, /aria-hidden="true"/);
    assert.match(html, /sk-cover/);
    assert.equal(h.el('grid')._cards.length, 0);
  });

  it('空书库显示引导空状态', () => {
    const h = createHarness();
    withBooks(h, [], 0);
    const html = h.el('grid').innerHTML;
    assert.match(html, /empty-state/);
    assert.match(html, /书库还是空的/);
    assert.match(html, /📚/);
    assert.match(html, /扫描书库/);
    assert.equal(h.el('status').textContent, '');
    assert.equal(h.el('bookCount').textContent, '共 0 本');
    assert.equal(h.el('loadMoreBtn').hidden, true);
  });

  it('筛选无结果时显示筛选空状态', () => {
    const h = createHarness();
    withBooks(h, [], 0);
    h.state.bookQuery = 'zzz';
    h.renderBooks();
    const html = h.el('grid').innerHTML;
    assert.match(html, /没有匹配的书籍/);
    assert.match(html, /🔍/);
    assert.match(html, /调整搜索关键词/);
    assert.equal(h.el('loadMoreBtn').hidden, true);
  });

  it('卡片包含无障碍属性、格式徽标与阅读进度', () => {
    const h = createHarness();
    const cbz = sampleBook({
      fingerprint: 'fp-cbz',
      title: '冒险漫画',
      format: 'cbz',
      source_kind: 'upload',
      has_cover: true,
      file_size: 5 * 1024 * 1024,
    });
    const txt = sampleBook({ fingerprint: 'fp-txt', title: '纯文本', format: 'txt' });
    withBooks(h, [cbz, txt], 2);
    h.state.progressByBook = new Map([
      ['fp-cbz', { book_fingerprint: 'fp-cbz', anchor: { progress: 0.42 } }],
    ]);
    h.renderBooks();
    const html = h.el('grid').innerHTML;

    assert.match(html, /tabindex="0"/);
    assert.match(html, /role="button"/);
    assert.match(html, /aria-label="冒险漫画"/);
    assert.match(html, /data-pick-book="fp-cbz"/);
    assert.match(html, /aria-label="选择《冒险漫画》"/);
    assert.match(html, /badge upload">已上传/);
    assert.match(html, /badge ">只读书库/);
    assert.match(html, /CBZ · 5\.0 MB · 42%/);
    assert.equal((html.match(/card-progress/g) || []).length, 1, '仅对有进度的书籍渲染进度条');
    assert.match(html, /style="width:42%"/);
    assert.match(html, /\/api\/v1\/books\/fp-cbz\/cover/);
    assert.match(html, /<div class="cover">TXT<\/div>/, '无封面时展示格式文本');
    assert.equal(h.el('loadMoreBtn').hidden, true, '全部加载后隐藏加载更多');
    assert.equal(h.el('grid')._cards.length, 2);
  });

  it('书籍标题中的 HTML 被转义，不注入标签', () => {
    const h = createHarness();
    withBooks(h, [sampleBook({ title: '<img src=x onerror=alert(1)>' })], 1);
    const html = h.el('grid').innerHTML;
    assert.ok(!html.includes('<img src=x onerror'));
    assert.match(html, /&lt;img src=x onerror=alert\(1\)&gt;/);
  });

  it('加载更多按钮随剩余书籍切换', () => {
    const h = createHarness();
    withBooks(h, [sampleBook(), sampleBook({ fingerprint: 'fp-2' })], 5);
    assert.equal(h.el('loadMoreBtn').hidden, false);
    withBooks(h, [sampleBook()], 1);
    assert.equal(h.el('loadMoreBtn').hidden, true);
  });

  it('复选框选中状态渲染并同步批量操作栏', () => {
    const h = createHarness();
    withBooks(h, [sampleBook()], 1);
    h.state.selectedBooks.add('fp-1');
    h.renderBooks();
    assert.match(h.el('grid').innerHTML, /data-pick-book="fp-1"[^>]*checked/);

    const box = h.el('grid')._boxes[0];
    assert.equal(box.listeners.click.length, 1);
    box.checked = false;
    box.listeners.change[0]();
    assert.equal(h.state.selectedBooks.has('fp-1'), false);
    assert.equal(h.el('libBatchBar').hidden, true);

    box.checked = true;
    box.listeners.change[0]();
    assert.equal(h.state.selectedBooks.has('fp-1'), true);
    assert.equal(h.el('libBatchBar').hidden, false);
    assert.equal(Number(h.el('libBatchCount').textContent), 1);
  });
});

describe('加载流程', () => {
  it('loadBooks 先渲染骨架屏，成功后替换为真实卡片', async () => {
    const h = createHarness();
    h.setFetch((url) => Promise.resolve(
      url.includes('/books/count')
        ? jsonResponse({ total: 1 })
        : jsonResponse([sampleBook()]),
    ));
    const pending = h.loadBooks(true);
    assert.match(h.el('grid').innerHTML, /card skeleton/, '请求进行中展示骨架屏');
    assert.equal(h.el('status').textContent, '正在加载书库...');
    assert.equal(h.el('loadMoreBtn').disabled, true);

    await pending;
    assert.match(h.el('grid').innerHTML, /data-fp="fp-1"/);
    assert.ok(!h.el('grid').innerHTML.includes('card skeleton'));
    assert.equal(h.el('loadMoreBtn').disabled, false);
    assert.equal(h.el('status').textContent, '已显示 1 / 共 1 本');
  });

  it('loadBooks 失败时展示错误并清空网格', async () => {
    const h = createHarness();
    h.setFetch(() => Promise.resolve({
      ok: false,
      status: 500,
      headers: { get: () => 'application/json' },
      json: async () => ({ error: '服务器错误' }),
    }));
    await h.loadBooks(true);
    assert.equal(h.el('status').textContent, '加载失败：服务器错误');
    assert.equal(h.el('grid').innerHTML, '');
    assert.equal(h.el('loadMoreBtn').disabled, false);
  });
});

describe('卡片交互', () => {
  it('点击、Enter 与空格均可打开抽屉，其他键不触发', () => {
    const h = createHarness();
    withBooks(h, [sampleBook()], 1);
    const card = h.el('grid')._cards[0];
    assert.equal(card.listeners.click.length, 1);
    assert.equal(card.listeners.keydown.length, 1);
    h.closeDrawer();
    assert.equal(h.el('drawer').hidden, true);

    let prevented = false;
    card.listeners.keydown[0]({ key: 'Enter', preventDefault: () => { prevented = true; } });
    assert.equal(prevented, true);
    assert.equal(h.el('drawer').hidden, false, 'Enter 打开抽屉');
    assert.equal(h.state.editing.fingerprint, 'fp-1');
    assert.equal(h.el('editTitle').value, '示例书籍');
    assert.equal(h.el('editAuthor').value, '示例作者');

    h.closeDrawer();
    card.listeners.keydown[0]({ key: 'a', preventDefault: () => { throw new Error('不应触发'); } });
    assert.equal(h.el('drawer').hidden, true, '非 Enter/空格键不打开抽屉');

    card.listeners.keydown[0]({ key: ' ', preventDefault() {} });
    assert.equal(h.el('drawer').hidden, false, '空格打开抽屉');

    h.closeDrawer();
    card.listeners.click[0]();
    assert.equal(h.el('drawer').hidden, false, '点击打开抽屉');
  });
});
