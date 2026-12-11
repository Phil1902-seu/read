# Read 跨平台阅读系统设计文档

- **日期**：2026-12-11
- **状态**：已审批（Approved）
- **仓库**：[Phil1902-seu/read](https://github.com/Phil1902-seu/read)

---

## 1. 设计意图与背景（Intent & Why）

参考开源项目 [HapeLee/legado-with-MD3](https://github.com/HapeLee/legado-with-MD3) 的阅读体验，为个人自托管场景打造一套 **飞牛 NAS（fnOS）+ 移动端** 的跨平台阅读系统。

现有方案（如 Legado 搭配 WebDAV）在 NAS 场景下的核心痛点在于：书架以“手机本地”为中心，NAS 上的 WebDAV 目录只是一份扁平的远程文件浏览列表，用户必须手动逐本点击加入本地书架才能阅读，无法直接把 NAS 上已经按分类整理好的**书架与多级文件夹结构**呈现在手机端；同时 Legado 仅支持 Android，难以向后续的鸿蒙端延续。

本系统通过 **NAS 虚拟书架统一管理 + Rust 共享核心 + 原生分页渲染阅读器** 解决这一问题：
1. 手机端直连 NAS，直接呈现与同步 NAS 上整理好的远程书架和嵌套文件夹，点开单本书按需缓存阅读；
2. 书库资源整理与双端书架管理无缝互通，阅读进度与阅读时长跨设备同步；
3. 核心解析、指纹、净化替换、全文搜索与同步合并逻辑全部沉淀在 `read-core`（Rust），为二期扩展至 HarmonyOS NEXT 奠定零重复实现基础。

---

## 2. 目标、非目标与反目标（Goals, Non-Goals, Anti-Goals）

### 2.1 目标（Goals）
1. **飞牛 NAS 服务端（`read-server`，Docker Compose 部署）**
   - 扫描本地挂载书库目录并支持网页端直接上传 `.epub` / `.txt` 书籍，按内容指纹 `rf1` 自动去重。
   - Web 管理台支持编辑书籍封面、书名、作者、简介等元数据，并支持管理**虚拟书架与嵌套文件夹**。
   - 作为唯一资源分发与双向同步中心，提供 HTTP Range 断点下载、书架树双向同步、阅读进度与阅读时长统计同步。
2. **Android 客户端（`android/`，Kotlin + Jetpack Compose + Rust `read-core`）**
   - 严格区分 **本地书架**（本地导入书籍，支持自建书架与文件夹）与 **远程书架**（直连 NAS 镜像远程虚拟书架与文件夹；双端均可整理；远程书籍缓存后仍留在原远程书架并标“已缓存/离线可读”）。
   - 自绘原生分页阅读器（一期支持 EPUB + TXT），首期必须具备：
     - 特定翻页动画（仿真卷页、覆盖、平移、上下滚动）
     - 排版自定义（字体、字号、行距、段距、边距、配色主题/深色模式）
     - 书内目录跳转与全文搜索
     - 正文净化替换（支持全局与单书正则/文本替换规则）
     - 阅读时长统计（自动记录活跃阅读时间并同步回 NAS）
3. **跨端复用**
   - `read-core` 保持纯 Rust（无 C 依赖），Android 通过 UniFFI 调用，二期鸿蒙端通过 NAPI 复用同一核心。

### 2.2 非目标（Non-Goals）
- **不做第三方网页爬虫书源**（如 Legado 的 BookSource 规则引擎）、RSS 订阅。
- **不使用 SMB / WebDAV 拉取 NAS 资源**（统一走 `read-server` REST API）。
- **一期不做**：多用户账号隔离（先按单人多设备 + 可选 Bearer Token 访问控制）、划线批注/笔记、TTS 听书、PDF / 漫画（CBZ/CBR）格式、飞牛 `.fpk` 原生打包、HarmonyOS NEXT 客户端（均规划在二期及之后）。

### 2.3 反目标（Anti-Goals）
- 把远程书架做成“必须先手动逐本加入本地书架才能看”的传统文件浏览器。
- 使用 WebView 渲染导致仿真/覆盖翻页手势卡顿、体验割裂。
- 双端同时整理远程书架时出现静默覆盖、循环嵌套文件夹或丢书。
- 开关正文净化替换规则或切换字体字号后导致阅读进度定位漂移或丢失。

---

## 3. 关键约束（Constraints）

1. **硬件与部署约束**：飞牛 NAS 常见为低功耗 x86/ARM 设备，服务端须以单 Docker 容器通过 `docker-compose.yml` 部署，低内存常驻。
2. **共享核心纯 Rust 约束**：`read-core` 不引入 C/C++ 原生库依赖，确保可平滑交叉编译到 `aarch64-linux-android` 与未来 `aarch64-unknown-linux-ohos`。
3. **跨路径识别约束**：书库内每本书以 `rf1:<size>:<sha256>` 内容指纹为唯一主键（见 [BOOK_FINGERPRINT.md](file:///home/phil/Work/read/docs/BOOK_FINGERPRINT.md)），不依赖磁盘文件路径。
4. **现有仓库承接说明**：仓库当前已有 `read-core` 与 `read-server` 的初步骨架（含 `rf1` 指纹、基础 EPUB/TXT 解析、基础进度同步 SQLite）；原 [ARCHITECTURE.md](file:///home/phil/Work/read/docs/ARCHITECTURE.md) 和 [SYNC_PROTOCOL.md](file:///home/phil/Work/read/docs/SYNC_PROTOCOL.md) 中仍包含已决定弃用的 SMB/WebDAV 描述，将在实施阶段随本设计一并更新。

---

## 4. 技术方案对比与选择（Approaches）

针对一期核心诉求（**特定翻页动画、排版自定义、全文搜索、正文净化替换、后续扩展鸿蒙**），对比了三条渲染与核心分工路线：

1. **方案一（已选定）：Rust 统一结构化内容管线 + Android 原生 Canvas 自绘分页渲染**
   - **架构**：`read-core`（Rust）负责将 TXT 章节与 EPUB XHTML 统一解析为结构化内容块（保留标题、段落、粗斜体、插图等语义），并在 Rust 层统一执行正则净化替换与全文搜索；Android 端参考 `legado-with-MD3` 思路使用原生文本测量与 `Canvas` 切页渲染，驱动仿真/覆盖/平移/滚动动画；未来鸿蒙端直接复用 Rust 管线，仅用 ArkUI 重写绘制层。
   - **取舍**：在翻页动画跟手度、排版响应速度、净化替换与全文搜索一致性、鸿蒙核心复用率上最优；代价是遇到极少数依赖复杂 CSS（如多栏杂志、复杂表格）的 EPUB 时，只做基础语义样式还原，不做完整浏览器级 CSS 排版。
2. **方案二（放弃）：TXT 原生自绘 + EPUB WebView/Readium 双引擎**
   - 复杂 EPUB CSS 还原度高，但翻页手势体验割裂，净化替换与搜索需在两套引擎各写一套，不利于鸿蒙复用。
3. **方案三（放弃）：全部统一进 WebView + JS 分页**
   - 跨端界面复用容易，但 WebView 做仿真卷页/跟手覆盖动画的手感与响应延迟明显劣于原生自绘阅读器。

---

## 5. 系统详细设计（已确认的架构与协议部分）

### 5.1 虚拟书架与文件夹模型（双端可整理）

磁盘目录 `/books` 仅用于存放原始文件，**远程书架层级完全由数据库驱动**：

- **书架（`shelves`）**
  - `id` (UUID), `name`, `sort_order`, `updated_at`, `deleted_at`
- **书架内文件夹（`shelf_folders`）**
  - `id` (UUID), `shelf_id`, `parent_folder_id` (可空，支持多级嵌套), `name`, `sort_order`, `updated_at`, `deleted_at`
- **书架条目（`shelf_items`）**
  - `id` (UUID), `shelf_id`, `folder_id` (可空，空表示直接在书架根目录), `book_fingerprint`, `sort_order`, `created_at`, `updated_at`, `deleted_at`
- **全局书库视图**：未归入任何书架的新扫描/上传书籍可在 NAS Web 与移动端“全部书籍 / 未归类”视图中看到并分配进书架。
- **双端同步冲突策略**：
  - 所有书架、文件夹、条目均使用客户端生成的 `UUID` + `updated_at`（UTC 毫秒时间戳）+ 软删除 `deleted_at` 墓碑。
  - 若文件夹移动产生环路（例如 A 移到 B 下同时 B 移到 A 下），服务端/合并器按最新 `updated_at` 胜出并自动打断成环引用（回退到父级为空的根目录）。
  - 若某书架或文件夹被软删除，客户端展示时自动隐藏其下孤立引用并允许在“未归类/全部书籍”中重新找到对应书籍。

### 5.2 本地书架与远程书架的客户端隔离及同步边界

- **本地书架（Local）**：仅存放从手机本地存储导入的书籍；本地书架与文件夹仅存在手机 Room 数据库中，不上传至 NAS。
- **远程书架（Remote）**：
  - 镜像 NAS 上的 `shelves` / `shelf_folders` / `shelf_items`。
  - 未缓存书籍显示“云端”状态；点开阅读时从 NAS `/api/v1/books/{fingerprint}/file` 断点下载至本地缓存目录，完成后标为“已缓存/离线可读”，**条目始终留在原远程书架原位置，不自动复制到本地书架**。
  - 用户在手机端对远程书架/文件夹的新建、重命名、移动、移出操作先写本地缓存库并进入待推送队列（Outbox），联网后调用 `/api/v1/sync/push` 同步回 NAS。
- **本地书籍与 NAS 的同步边界**（已确认）：
  - 若手机本地导入的书籍与 NAS 书库存在相同 `rf1` 指纹（已匹配远程书库），则其 `reading_progress` 与单书 `ReplaceRule` 正常参与 NAS 双向同步，跨端无缝衔接；
  - 若手机本地书籍在 NAS 书库中不存在（纯本地书籍），则**不向 NAS 上传其书名、指纹、阅读进度或单书净化规则**，仅在手机本地保留。
  - **阅读时长例外（总时长汇总）**：纯本地书籍产生的 `reading_sessions` 上报至 NAS 时置空书籍关联（`book_fingerprint = null`, `is_local_only = true`），从而在不暴露本地书名与隐私的前提下，保证 NAS 与各设备看到的每日/总阅读时长完全一致；纯本地书籍的单书时长明细仅在手机本地展示。

### 5.3 正文结构化管线、净化替换与锚点稳定性（`read-core`）

1. **结构化章节块（`ChapterDocument`）**
   - TXT（支持 UTF-8 / UTF-16 / GB18030 自动探测及章节切分）与 EPUB（ZIP + container/OPF + Spine + NCX/Nav 目录 + XHTML 解析）统一产出 `Vec<ContentBlock>`：
     - `Heading { level, text, source_offset }`
     - `Paragraph { runs: Vec<InlineRun>, source_offset }`（`InlineRun` 支持普通文本、加粗、斜体、链接标记）
     - `Image { resource_path, alt, source_offset }`
     - `Separator { source_offset }`
2. **正文净化替换（`ReplaceRule`）**
   - 字段：`id` (UUID), `name`, `pattern`, `replacement`, `is_regex`, `scope_fingerprint` (可空，空表示全局规则，非空表示仅作用于指定书籍), `enabled`, `sort_order`, `updated_at`, `deleted_at`。
   - 替换规则同样纳入双向同步（可在手机端配置，同步至 NAS 保存供多端共享）。
   - **锚点稳定性设计**：阅读进度锚点中的偏移量（TXT 为原始文本字节偏移、EPUB 为 `spine_index + block_source_offset + char_offset`）绑定到**净化前的源内容坐标（`source_offset`）**，每个渲染块保留映射关系。因此开关净化规则或修改字体字号后，重排分页仍能定位到同一段原文。
3. **全文搜索**
   - 在 `read-core` 中对当前书各章节净化后的文本块做流式检索，返回命中列表 `(chapter_index, chapter_title, snippet, source_anchor)`，点击直接定位到对应页面。

### 5.4 阅读时长统计（`reading_sessions`）

- 客户端记录每次活跃阅读会话：`id` (UUID), `book_fingerprint` (可空：远程书库匹配书籍填 `rf1`；纯本地书籍本地保留 `rf1`，同步上报 NAS 时置为 `null`), `is_local_only` (bool), `device_id`, `started_at`, `ended_at`, `duration_ms`, `updated_at`。
- 超过闲置阈值（如 60 秒无翻页/交互）自动暂停计时，避免息屏/挂后台虚增时长。
- 会话记录通过 `/api/v1/sync/push` 上报 NAS；NAS 端提供统计聚合接口 `GET /api/v1/stats`（按日、按远程书库书籍、总阅读时长与最近阅读时间轴），手机端统计页以本地已同步+待同步会话与云端统计汇总去重展示（按会话 `id` 幂等，不重复计数）。

### 5.5 NAS 服务端（`read-server`）存储挂载、扩展接口与 Web 管理台

**存储与权限边界（已确认）**：
- `/books` 挂载保持只读（`:ro`），严格保护飞牛 NAS 既有整理目录不被容器改写或误删。
- 网页端上传的书籍统一存放在可写数据目录 `/data/uploads/` 下（按 `<fingerprint>.<ext>` 或原始文件名去重存放）；`read-server` 扫描时同时扫描 `/books` 与 `/data/uploads/`。
- `DELETE /api/v1/books/{fingerprint}` 行为：
  - 若书籍来源于 `/books`（只读区）：仅写入 SQLite `excluded_books` 忽略表并从当前书库索引移除，后续启动扫描或手动扫描会自动跳过该指纹/路径；Web 管理台提供“已忽略书籍”列表支持一键恢复重新入库。
  - 若书籍来源于 `/data/uploads/`（可写区）：从索引移除并支持可选删除 `/data/uploads/` 下的磁盘文件（`?delete_file=true`）。

在现有 `/api/v1` 基础上扩展：

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `POST` | `/api/v1/books/upload` | Web 端 Multipart 上传 `.epub`/`.txt` 至 `/data/uploads/`，计算 `rf1` 去重入库 |
| `PATCH` | `/api/v1/books/{fingerprint}` | 修改书名、作者、简介、语言等元数据 |
| `PUT` | `/api/v1/books/{fingerprint}/cover` | 上传/更换书籍封面图片 |
| `DELETE` | `/api/v1/books/{fingerprint}` | `/books` 书籍加入忽略表；`/data/uploads` 书籍可同时删除文件 |
| `POST` | `/api/v1/books/{fingerprint}/restore` | 将从 `/books` 忽略的书籍恢复入库 |
| `GET` | `/api/v1/books/{fingerprint}/chapters/{index}` | （可选/调试用）获取单章信息或 EPUB 内部资源 |
| `GET` | `/api/v1/stats` | 获取按日/按书阅读时长统计与阅读记录时间轴 |
| `GET` | `/api/v1/sync/pull?since=<ms>` | 拉取书架、文件夹、书架条目、净化规则、进度、阅读会话增量 |
| `POST` | `/api/v1/sync/push` | 批量推送上述实体的本地变更增量 |

Web 管理台（内嵌在 `read-server` 中）提供三个核心页面视图：
1. **书库管理**：拖拽/选择文件网页上传、搜索过滤、点击书籍抽屉编辑封面/书名/作者/简介。
2. **虚拟书架整理**：左侧书架与多级文件夹树（新建/重命名/拖拽移动/删除），右侧书籍列表批量归入指定书架/文件夹。
3. **阅读统计**：总阅读时长、近期阅读书籍与时间轴。

---

## 6. 留给实施阶段决定的细节（What's Left to the Builder）

以下工程细节不影响架构与产品边界，由实施计划与编码阶段直接敲定：
- SQLite 与 Android Room 的具体表迁移版本号与索引细节。
- Android 端 `read-core` UniFFI 具体接口签名（`proc-macro` vs `.udl`）、相邻章节预分页缓存窗口大小。
- 仿真翻页动画的贝塞尔曲线折角几何参数与阴影渐变数值。
- Web 管理台前端实现形态（无构建依赖的原生 ESM/HTML 或轻量构建产物内嵌）。
- 阅读器默认内置配色主题（日间、护眼绿、羊皮纸、夜间深色）的具体色值。
