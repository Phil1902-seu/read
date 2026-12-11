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
    openReader, loadReaderChapter, closeReader, savedReaderIndex,
    openRuleModal, closeRuleModal, testTxtRule, saveTxtRule,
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

/* 阅读器与 TXT 目录规则：沿真实代码路径驱动（loadBooks → openReader / openRuleModal）。 */

function readerHarness(captures = [], settingsPuts = []) {
  const h = createHarness();
  const book = sampleBook({ fingerprint: 'fp-txt', title: '测试小说' });
  h.setFetch((url, options = {}) => {
    const ok = (data) => Promise.resolve(jsonResponse(data));
    if (url.includes('/sync/push')) { captures.push(JSON.parse(options.body)); return ok({}); }
    if (url.includes('/sync/pull')) {
      return ok({ progress: [{ book_fingerprint: 'fp-txt', anchor: { format: 'txt', chapter_index: 1, progress: 1 }, updated_at: 1 }] });
    }
    if (url.includes('/books/count')) return ok({ total: 1 });
    if (url === '/api/v1/books/fp-txt/chapters/0') return ok({ title: '第一章 风起', blocks: [{ kind: 'paragraph', runs: [{ Text: '正文一' }] }] });
    if (url === '/api/v1/books/fp-txt/chapters/1') return ok({ title: '第二章 落幕', blocks: [{ kind: 'paragraph', runs: [{ Text: '正文二' }] }] });
    if (url === '/api/v1/books/fp-txt') {
      return ok({ ...book, chapters: [
        { index: 0, title: '第一章 风起', byte_offset: 0 },
        { index: 1, title: '第二章 落幕', byte_offset: 12 },
      ] });
    }
    if (url.includes('/books?')) return ok([book]);
    if (url === '/api/v1/settings/txt-rule/preview') return ok({ total: 2, chapters: ['卷一 风起', '卷二 落幕'] });
    if (url === '/api/v1/settings') {
      if (options.method === 'PUT') {
        const body = JSON.parse(options.body);
        settingsPuts.push(body);
        return ok({ txt_chapter_rule: body.txt_chapter_rule, reparsed: 1 });
      }
      return ok({ txt_chapter_rule: '^第.+章', default_txt_chapter_rule: 'DEFAULT-RE' });
    }
    return new Promise(() => {});
  });
  return h;
}

describe('阅读器', () => {
  it('打开书籍按进度续读、渲染章节并上报阅读进度', async () => {
    const captures = [];
    const h = readerHarness(captures);
    await h.loadBooks(true);
    // 模拟已有阅读进度：第二章（loadProgress 由页面初始化触发，这里直接注入）
    h.state.progressByBook.set('fp-txt', { anchor: { format: 'txt', chapter_index: 1, progress: 1 } });
    await h.openReader('fp-txt');

    assert.equal(h.el('reader').hidden, false);
    assert.match(h.el('readerTitle').textContent, /测试小说/);
    // 从已保存的第二章继续
    assert.match(h.el('readerBody').innerHTML, /第二章 落幕/);
    assert.match(h.el('readerBody').innerHTML, /正文二/);
    assert.equal(h.el('readerPos').textContent, '2 / 2');
    assert.match(h.el('readerChapterSelect').innerHTML, /第一章 风起/);
    assert.match(h.el('readerChapterSelect').innerHTML, /第二章 落幕/);
    assert.equal(h.el('readerNext').disabled, true);
    assert.equal(h.el('readerPrev').disabled, false);

    const pushed = captures.find((p) => p.progress);
    assert.ok(pushed, '应上报阅读进度');
    const entry = pushed.progress[0];
    assert.equal(entry.book_fingerprint, 'fp-txt');
    assert.equal(entry.anchor.format, 'txt');
    assert.equal(entry.anchor.chapter_index, 1);
    assert.equal(entry.anchor.progress, 1);
    assert.equal(entry.anchor.chapter_title, '第二章 落幕');

    // 上一章 → 回到第一章，进度 50%，下一章恢复可用
    await h.loadReaderChapter(0);
    assert.match(h.el('readerBody').innerHTML, /正文一/);
    assert.equal(h.el('readerPos').textContent, '1 / 2');
    assert.equal(h.el('readerPrev').disabled, true);
    assert.equal(h.el('readerNext').disabled, false);
    const last = captures.filter((p) => p.progress).pop().progress[0];
    assert.equal(last.anchor.progress, 0.5);

    h.closeReader();
    assert.equal(h.el('reader').hidden, true);
    assert.equal(h.state.reader, null);
  });

  it('savedReaderIndex：合法锚点续读，越界或缺失回退到开头', () => {
    const h = createHarness();
    const book = { fingerprint: 'fp-txt', format: 'txt' };
    assert.equal(h.savedReaderIndex(book, 2), 0);
    h.state.progressByBook.set('fp-txt', { anchor: { chapter_index: 1 } });
    assert.equal(h.savedReaderIndex(book, 2), 1);
    h.state.progressByBook.set('fp-txt', { anchor: { chapter_index: 9 } });
    assert.equal(h.savedReaderIndex(book, 2), 0);
    h.state.progressByBook.set('fp-txt', { anchor: { page_index: 1 } });
    assert.equal(h.savedReaderIndex({ fingerprint: 'fp-txt', format: 'cbz' }, 4), 1);
    assert.equal(h.savedReaderIndex(book, 4), 0, 'txt 不使用漫画页锚点');
  });
});

describe('TXT 目录规则设置', () => {
  it('读取设置、测试预览、保存后重载书库', async () => {
    const puts = [];
    const h = readerHarness([], puts);
    await h.loadBooks(true);
    await h.openRuleModal();
    assert.equal(h.el('ruleModal').hidden, false);
    assert.equal(h.el('ruleInput').value, '^第.+章');
    assert.match(h.el('ruleBookSelect').innerHTML, /测试小说/);
    assert.equal(h.el('ruleDefault').textContent, 'DEFAULT-RE', '展示内置默认规则');
    assert.equal(h.el('ruleTestBtn').disabled, false);

    // DOM 桩不会像浏览器那样自动选中第一项，显式赋值
    h.el('ruleBookSelect').value = 'fp-txt';
    await h.testTxtRule();
    assert.match(h.el('rulePreview').innerHTML, /匹配到 2 章/);
    assert.match(h.el('rulePreview').innerHTML, /卷二 落幕/);

    await h.saveTxtRule();
    assert.equal(puts.length, 1);
    assert.deepEqual(puts[0], { txt_chapter_rule: '^第.+章' });
    assert.equal(h.el('ruleModal').hidden, true);
    assert.match(h.el('toast').textContent, /重新解析了 1 本 TXT/);
  });

  it('恢复默认：清空规则后保存为空字符串', async () => {
    const puts = [];
    const h = readerHarness([], puts);
    await h.loadBooks(true);
    await h.openRuleModal();
    h.el('ruleInput').value = '';
    await h.saveTxtRule();
    assert.deepEqual(puts[0], { txt_chapter_rule: '' });
    assert.match(h.el('toast').textContent, /已恢复默认规则/);
  });
});

describe('TXT 目录规则异常路径', () => {
  it('书库没有 TXT 书籍时禁用测试按钮并提示', async () => {
    const h = createHarness();
    h.setFetch((url) => {
      if (url.includes('/books/count')) return Promise.resolve(jsonResponse({ total: 1 }));
      if (url.includes('/books?')) {
        return Promise.resolve(jsonResponse([sampleBook({ fingerprint: 'fp-epub', format: 'epub', title: '仅 EPUB' })]));
      }
      if (url === '/api/v1/settings') return Promise.resolve(jsonResponse({ txt_chapter_rule: '' }));
      return new Promise(() => {});
    });
    await h.loadBooks(true);
    await h.openRuleModal();
    assert.equal(h.el('ruleTestBtn').disabled, true);
    assert.match(h.el('ruleBookSelect').innerHTML, /当前列表没有 TXT 书籍/);
    // 没有可选书籍时测试直接返回，不写预览区
    await h.testTxtRule();
    assert.equal(h.el('rulePreview').innerHTML, '');
  });

  it('规则测试失败时展示服务端错误信息', async () => {
    const h = readerHarness();
    await h.loadBooks(true);
    await h.openRuleModal();
    h.el('ruleBookSelect').value = 'fp-txt';
    h.setFetch(() => Promise.resolve({
      ok: false,
      status: 422,
      headers: { get: () => 'application/json' },
      json: async () => ({ error: 'invalid txt chapter rule: unclosed character class' }),
    }));
    await h.testTxtRule();
    assert.match(h.el('rulePreview').innerHTML, /测试失败/);
    assert.match(h.el('rulePreview').innerHTML, /unclosed character class/);
    // 失败不改变弹窗与输入状态
    assert.equal(h.el('ruleModal').hidden, false);
  });

  it('保存失败时 toast 报错且弹窗保持打开', async () => {
    const h = readerHarness();
    await h.loadBooks(true);
    await h.openRuleModal();
    h.setFetch(() => Promise.resolve({
      ok: false,
      status: 422,
      headers: { get: () => 'application/json' },
      json: async () => ({ error: 'invalid txt chapter rule' }),
    }));
    await h.saveTxtRule();
    assert.match(h.el('toast').textContent, /保存失败：invalid txt chapter rule/);
    assert.equal(h.el('ruleModal').hidden, false);
  });
});

describe('样式回归', () => {
  it('阅读器覆盖层带 [hidden] 守卫，隐藏时不会被 display:flex 顶开', () => {
    const css = fs.readFileSync(path.join(__dirname, 'styles.css'), 'utf8');
    // #reader 是 fixed 全屏覆盖层且 display:flex，必须有 hidden 守卫，
    // 否则页面加载后阅读器直接盖住管理台（0.2.0 的实际事故）
    assert.match(css, /#reader\s*\{\s*[^}]*display:\s*flex/);
    assert.match(css, /#reader\[hidden\]\s*\{\s*display:\s*none/);
  });
});

describe('目录规则入口（书籍抽屉二级菜单）', () => {
  it('TXT 书籍抽屉显示目录规则按钮，弹窗预选当前书', async () => {
    const h = readerHarness();
    await h.loadBooks(true);
    await h.openDrawer('fp-txt');
    assert.equal(h.el('drawerRuleBtn').hidden, false, 'TXT 书籍显示入口');
    await h.openRuleModal('fp-txt');
    assert.equal(h.el('ruleModal').hidden, false);
    assert.equal(h.el('ruleBookSelect').value, 'fp-txt', '测试书籍预选当前书');
  });

  it('EPUB 书籍抽屉隐藏目录规则按钮', async () => {
    const h = createHarness();
    const book = sampleBook({ fingerprint: 'fp-epub', format: 'epub', title: '仅 EPUB' });
    h.setFetch((url) => {
      if (url.includes('/books/count')) return Promise.resolve(jsonResponse({ total: 1 }));
      if (url === '/api/v1/books/fp-epub') return Promise.resolve(jsonResponse({ ...book, chapters: [] }));
      if (url.includes('/books?')) return Promise.resolve(jsonResponse([book]));
      return new Promise(() => {});
    });
    await h.loadBooks(true);
    await h.openDrawer('fp-epub');
    assert.equal(h.el('drawerRuleBtn').hidden, true, '非 TXT 不显示入口');
  });

  it('首页工具栏不再有 TXT 目录规则按钮', () => {
    const html = fs.readFileSync(path.join(__dirname, 'index.html'), 'utf8');
    const js = fs.readFileSync(APP_PATH, 'utf8');
    assert.ok(!html.includes('txtRuleBtn'), '工具栏入口已移除');
    assert.ok(!js.includes('txtRuleBtn'), 'JS 中无残留绑定');
    assert.ok(html.includes('drawerRuleBtn'), '入口位于书籍抽屉');
  });
});
