# Read 跨平台阅读软件架构设计

## 1. 目标与定位

打造一套面向个人与家庭场景的自托管跨平台阅读系统：

- **飞牛 NAS 端（fnOS，Docker Compose 部署）**：书库扫描、网页上传、元数据与封面管理、虚拟书架管理、阅读统计，以及资源分发与双向同步中心。
- **Android 端（一期主力阅读端）**：Kotlin + Jetpack Compose 原生阅读体验，底层通过 UniFFI 复用 Rust 共享核心；远程资源统一通过 `read-server` REST API 获取，并按需缓存到本地离线阅读。
- **HarmonyOS NEXT 端（二期扩展）**：ArkTS + ArkUI 原生界面，底层通过 NAPI 复用同一套 Rust 共享核心与同步协议。

产品边界：

- 不使用第三方文件共享协议直接拉取 NAS 资源，NAS 只通过 `read-server` 的 `/api/v1` 暴露能力。
- 不做网页爬虫书源与 RSS。
- 一期为单人多设备，可选 Bearer Token 访问控制；不做多用户账号隔离。

---

## 2. 总体架构

```text
+-----------------------------------------------------------------------+
|                           飞牛 NAS (fnOS)                              |
|                                                                       |
|  +-----------------------------------------------------------------+  |
|  | read-server (Docker Container)                                   |  |
|  | - Rust (Axum) + SQLite (WAL)                                     |  |
|  | - 复用 read-core：rf1 指纹 / EPUB+TXT 解析 / 同步合并            |  |
|  | - 书库扫描 + 网页上传 + 虚拟书架 + 阅读统计                      |  |
|  | - REST API (/api/v1) + 内嵌 Web 管理台                           |  |
|  +----------------------------+------------------------------------+  |
|                               |                                       |
|  /books (只读挂载)      /data (读写：read.db, covers/, uploads/)      |
+-------------------------------|---------------------------------------+
                                | HTTPS: 书架/元数据/同步 + Range 下载
                                v
+-----------------------------------------------------------------------+
|                    移动端 (Android / HarmonyOS NEXT)                   |
|  +-----------------------------------------------------------------+  |
|  | 原生 UI 与系统能力层 (Compose / ArkUI)                           |  |
|  | - EPUB/TXT 原生分页排版、翻页动画、主题字体、本地缓存            |  |
|  | - 本地书架（仅手机导入书）与远程书架（镜像 NAS 虚拟书架）        |  |
|  +--------------------------------+--------------------------------+  |
|                                   | FFI (UniFFI / NAPI)               |
|  +--------------------------------v--------------------------------+  |
|  | read-core (Rust 共享核心)                                        |  |
|  | - rf1 内容指纹             - 结构化正文管线 (ChapterDocument)     |  |
|  | - 正文净化替换 (ReplaceRule) - 全文搜索                          |  |
|  | - 进度 / 批注 / 书架 / 会话同步模型与冲突合并                     |  |
|  +-----------------------------------------------------------------+  |
+-----------------------------------------------------------------------+
```

### 为什么 NAS 服务端也采用 Rust

1. **单一事实来源**：`rf1` 指纹、EPUB/TXT 解析、正文结构化、净化替换、搜索与同步合并只在 `read-core` 实现一次，NAS 与移动端完全一致。
2. **低资源占用**：编译为单二进制运行在容器中，常驻内存低，适合低功耗 NAS 硬件。

---

## 3. 仓库结构（Monorepo）

```text
read/
├── Cargo.toml                 # Rust Workspace (read-core, read-server)
├── docs/
│   ├── ARCHITECTURE.md        # 本架构文档
│   ├── BOOK_FINGERPRINT.md    # 内容指纹规范 (rf1)
│   ├── SYNC_PROTOCOL.md       # 同步协议与数据模型规范
│   └── superpowers/           # 设计文档与实施计划
├── core/                      # read-core: 跨端共享核心库
│   └── src/
│       ├── fingerprint.rs     # 内容指纹计算
│       ├── model.rs           # ContentBlock / ChapterDocument / PositionAnchor
│       ├── parser/
│       │   ├── txt.rs         # TXT 编码探测与章节切分
│       │   ├── epub.rs        # EPUB 元数据、封面、spine 与 NCX/Nav 标题
│       │   └── content.rs     # 统一的章节结构化正文管线
│       ├── cleaning.rs        # 正则/文本净化替换与锚点定位
│       ├── search.rs          # 全书全文搜索
│       └── sync.rs            # 进度/批注/书架/规则/会话同步与合并
├── server/                    # read-server: 飞牛 NAS 服务端 + Web 管理台
│   ├── src/
│   │   ├── main.rs            # 环境变量、启动扫描、Axum 服务
│   │   ├── api.rs             # /api/v1 路由与鉴权
│   │   ├── db.rs              # SQLite 表结构与数据访问
│   │   └── scanner.rs         # /books + /data/uploads 双目录扫描
│   ├── web/index.html         # 内嵌 Web 管理台（无构建依赖）
│   ├── Dockerfile
│   └── docker-compose.yml     # 飞牛 NAS 一键部署编排
├── android/                   # Android 客户端 (Kotlin + Jetpack Compose)
└── harmony/                   # (二期) HarmonyOS NEXT 客户端
```

---

## 4. 一期功能边界（MVP）

### 4.1 支持格式

- `EPUB`（EPUB2/EPUB3，含 NCX/Nav 目录、封面、内嵌图片引用）。
- `TXT`（UTF-8 / UTF-16 / GB18030 自动探测，中英文常见章节标题切分）。

### 4.2 飞牛 NAS 端

- **存储边界**：`/books` 严格只读挂载，容器绝不改写；网页上传统一落在可写的 `/data/uploads/`。
- **索引**：同时扫描 `/books` 与 `/data/uploads/`，以 `rf1:<size>:<sha256>` 为唯一主键去重。
- **虚拟书架**：书架 / 多级文件夹 / 书架条目全部由数据库维护，与磁盘目录解耦；同一本书可放进多个书架。
- **元数据与封面**：Web 端可修改书名/作者/简介/语言、上传或更换封面。
- **删除语义**：
  - `/books` 来源：写入 `excluded_books` 忽略表并从索引移除，重新扫描不会复现，可在“已忽略书籍”中恢复。
  - `/data/uploads/` 来源：从索引移除，可选同时删除磁盘文件。
- **阅读统计**：按日、按远程书籍聚合阅读时长；纯本地书籍的会话只计入总时长。
- **同步中心**：书架、文件夹、条目、净化规则、阅读进度、批注、阅读会话统一走 `/api/v1/sync/pull|push`。

### 4.3 Android 端

- 严格区分本地书架（仅手机导入书，不上传）与远程书架（镜像 NAS 虚拟书架，可双端整理）。
- 远程书籍下载缓存后留在原远程书架，标记“已缓存/离线可读”。
- 原生分页阅读器：目录跳转、全文搜索、正文净化替换、字体/字号/行距/主题、翻页动画、阅读时长统计。

---

## 5. 鉴权与部署

- 可选 Bearer Token：设置环境变量 `READ_AUTH_TOKEN` 后，除 `/api/v1/health` 外的接口都要求 `Authorization: Bearer <token>`。
- 未设置时仅建议在局域网或 VPN（如飞牛 FN Connect / Tailscale）内使用。
- 部署方式见 `server/docker-compose.yml`，`/books` 必须保持 `:ro`，`/data` 需要持久化。
