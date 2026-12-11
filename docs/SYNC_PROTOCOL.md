# 同步协议与数据结构规范（Sync Protocol v1）

所有实体使用客户端生成的 UUID `id`、UTC 毫秒时间戳 `updated_at` 与软删除墓碑 `deleted_at`。
合并规则统一为 **Last Write Wins**：同一 `id` 取 `updated_at` 较大者，墓碑同样参与比较。

## 1. 阅读位置锚点（Position Anchor）

不同屏幕尺寸、字体和行距下页码不固定，因此同步进度禁止只传“第几页”，必须传语义化锚点。

### EPUB 锚点

```json
{
  "format": "epub",
  "spine_index": 4,
  "href": "Text/chapter04.xhtml",
  "cfi": "epubcfi(/6/10!/4/2/12/1:45)",
  "char_offset": 1240,
  "progress": 0.3425
}
```

- `progress` 为全书估算百分比 `[0.0, 1.0]`，用于跨端直观展示与粗略兜底定位。
- `cfi` / `spine_index + char_offset` 用于精确还原段落与字符位置。

### TXT 锚点

```json
{
  "format": "txt",
  "byte_offset": 184320,
  "chapter_index": 12,
  "chapter_title": "第十二章",
  "progress": 0.4180
}
```

- `byte_offset` 始终指向**净化前的源文本**，因此开关净化规则、修改字体字号后仍能稳定跳转。

### CBZ 漫画锚点

```json
{
  "format": "comic",
  "page_index": 18,
  "page_locator": "第02卷/019.jpg",
  "progress": 0.1525
}
```

- `page_index` 使用服务端按文件名自然排序后的页面序号，从 0 开始。
- `page_locator` 记录压缩包内页面路径，便于在文件名变化时做兜底匹配。
- 漫画页面尺寸固定，`page_index` 本身即可稳定还原位置。

---

## 2. 同步数据模型

### 2.1 阅读进度（ReadingProgress）

```json
{
  "book_fingerprint": "rf1:1572864:a3f8...",
  "device_id": "pixel8-a1b2",
  "device_name": "Pixel 8",
  "anchor": { "...": "..." },
  "updated_at": 1797049200000
}
```

服务端按 `book_fingerprint` 保存最新一条记录。

### 2.2 书签与划线批注（Annotation）

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "book_fingerprint": "rf1:1572864:a3f8...",
  "kind": "highlight",
  "anchor_start": { "...": "..." },
  "anchor_end": { "...": "..." },
  "quote": "摘录原文...",
  "note": "我的批注...",
  "color": "#FFE082",
  "created_at": 1797049100000,
  "updated_at": 1797049200000,
  "deleted_at": null
}
```

### 2.3 虚拟书架（VirtualShelf / ShelfFolder / ShelfItem）

书架与磁盘目录解耦，完全由数据库驱动：

```json
{
  "id": "shelf-uuid",
  "name": "科幻",
  "sort_order": 0,
  "updated_at": 1797049200000,
  "deleted_at": null
}
```

```json
{
  "id": "folder-uuid",
  "shelf_id": "shelf-uuid",
  "parent_folder_id": null,
  "name": "三体系列",
  "sort_order": 0,
  "updated_at": 1797049200000,
  "deleted_at": null
}
```

```json
{
  "id": "item-uuid",
  "shelf_id": "shelf-uuid",
  "folder_id": "folder-uuid",
  "book_fingerprint": "rf1:1572864:a3f8...",
  "sort_order": 0,
  "created_at": 1797049100000,
  "updated_at": 1797049200000,
  "deleted_at": null
}
```

**文件夹环路处理**：双端并发把 A 移到 B 下、同时把 B 移到 A 下时，服务端在合并后检测 `parent_folder_id` 环路，把环中 `updated_at` 最旧（同时间按 `id` 字典序）的文件夹回退为根目录，保证客户端永远能渲染出有限树。

### 2.4 正文净化规则（ReplaceRule）

```json
{
  "id": "rule-uuid",
  "name": "去广告",
  "pattern": "【广告：[^】]+】",
  "replacement": "",
  "is_regex": true,
  "scope_fingerprint": null,
  "enabled": true,
  "sort_order": 0,
  "updated_at": 1797049200000,
  "deleted_at": null
}
```

- `scope_fingerprint` 为空表示全局规则，非空表示仅作用于指定书籍。
- 规则在 `read-core` 中按 `sort_order` 顺序应用，替换后保留每个内容块的 `source_offset`，从而保证阅读锚点稳定。

### 2.5 阅读会话（ReadingSession）

```json
{
  "id": "session-uuid",
  "book_fingerprint": "rf1:1572864:a3f8...",
  "is_local_only": false,
  "device_id": "pixel8-a1b2",
  "started_at": 1797049100000,
  "ended_at": 1797049200000,
  "duration_ms": 100000,
  "updated_at": 1797049200000
}
```

**隐私边界**：纯本地书籍（NAS 书库中不存在）上报时 `is_local_only = true` 且 `book_fingerprint = null`。
服务端在写入时强制清空 `book_fingerprint`，这类会话只计入每日与总阅读时长，不进入按书排行。
同一 `id` 重复推送幂等，不会重复累计。

---

## 3. 冲突解决策略

1. **阅读进度**：
   - 服务端按 `book_fingerprint` 保存最新一条进度。
   - 客户端拉取对比：若远端 `updated_at` 更新且进度差大于 `0.5%`，在用户正在阅读时弹窗提示是否跳转；后台同步时直接更新本地记录。
2. **书架 / 文件夹 / 条目 / 规则 / 会话**：按 `id` 做 LWW 合并，墓碑不复活。
3. **净化规则与进度锚点**：进度偏移始终基于净化前的源内容坐标，规则启停不改变锚点语义。

---

## 4. NAS Server REST API（`/api/v1`）

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/api/v1/health` | 健康检查与服务端版本信息 |
| `GET` | `/api/v1/books` | 分页查询书库，支持 `q`、`format`、`source`、`sort`、`order`、`unassigned`、`limit`、`offset` |
| `GET` | `/api/v1/books/count` | 按相同筛选条件返回书库总数（`{"total": N}`） |
| `POST` | `/api/v1/books/scan` | 异步启动 `/books` 与 `/data/uploads/` 扫描，立即返回 `202`；同一时间只允许一个扫描任务 |
| `GET` | `/api/v1/books/scan/status` | 查询扫描状态：`running`、`started_at`/`finished_at`、实时 `progress`、`last_report` 与 `error` |
| `POST` | `/api/v1/books/upload` | Multipart 上传 `.epub`/`.txt`/`.cbz`，按 `rf1` 去重 |
| `GET` | `/api/v1/books/{fingerprint}` | 获取单本书元数据与章节/页面信息 |
| `GET` | `/api/v1/books/{fingerprint}/chapters/{index}` | 获取单章结构化正文 `ChapterDocument`；漫画返回单页图片块 |
| `GET` | `/api/v1/books/{fingerprint}/pages/{index}` | 获取 CBZ 漫画单页图片二进制（带 `Content-Type`） |
| `PATCH` | `/api/v1/books/{fingerprint}` | 修改书名/作者/简介/语言 |
| `PUT` | `/api/v1/books/{fingerprint}/cover` | 上传/更换封面（`Content-Type: image/*`） |
| `GET` | `/api/v1/books/{fingerprint}/cover` | 获取封面图片 |
| `DELETE` | `/api/v1/books/{fingerprint}` | 只读书籍加入忽略表；上传书籍可 `?delete_file=true` 删除磁盘文件 |
| `POST` | `/api/v1/books/{fingerprint}/restore` | 从忽略表恢复只读书籍 |
| `GET` | `/api/v1/excluded` | 查看已忽略书籍列表 |
| `GET` | `/api/v1/books/{fingerprint}/file` | 下载书籍文件（HTTP Range 断点续传） |
| `GET` | `/api/v1/stats?days=30` | 总时长、完整每日时间轴、按书排行与最近 20 条阅读记录 |
| `GET` | `/api/v1/sync/pull?since=<ms>` | 拉取增量：进度、批注、书架、文件夹、条目、规则、会话 |
| `POST` | `/api/v1/sync/push` | 推送上述实体的本地变更，返回各类应用条数 |

### 书库查询参数

| 参数 | 取值 | 说明 |
| :--- | :--- | :--- |
| `q` | 任意文本 | 模糊匹配书名或作者 |
| `format` | `epub` / `txt` / `cbz` | 按格式过滤 |
| `source` | `books_ro` / `upload` | 按来源过滤 |
| `sort` | `recent` / `title` / `author` / `size` | 排序字段，默认 `recent` |
| `order` | `asc` / `desc` | 排序方向；`recent`/`size` 默认 `desc`，`title`/`author` 默认 `asc` |
| `unassigned` | `true` / `false` | 仅返回未被任何书架条目引用的书籍 |
| `assigned` | `true` / `false` | 仅返回已被书架条目引用的书籍 |
| `limit` | `1..500` | 单页数量，默认 50 |
| `offset` | 非负整数 | 偏移量 |

### `stats` 返回补充

- `daily` 始终返回完整的 `days` 天窗口（无阅读记录的日期为 0），便于网页绘制稳定时间轴。
- `recent` 返回最近 20 条阅读会话；纯本地书籍的会话 `title` 为空且 `is_local_only = true`，只展示时长与设备。

### 上传安全约定

- 文件名只允许 `.epub` / `.txt`，拒绝包含路径分隔符或 `..` 的文件名（返回 `400 Bad Request`）。
- 上传先写入临时文件、解析并计算 `rf1`，重复指纹直接返回已有书籍（`200 OK`，`deduplicated: true`）。

### 鉴权约定

- 设置环境变量 `READ_AUTH_TOKEN` 后，除 `/api/v1/health` 外的接口都要求 `Authorization: Bearer <token>`。
- 未设置时仅建议在局域网或 VPN 内使用。
