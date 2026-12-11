# Read

面向飞牛 NAS（fnOS）与移动端的跨平台阅读系统。

- **飞牛 NAS 端（`server/`）**：Rust (Axum) + SQLite + 内嵌 Web 管理台，支持书库扫描、网页上传 EPUB/TXT、元数据与封面编辑、虚拟书架与多级文件夹、阅读统计，以及进度/批注/书架双向同步；Docker Compose 一键部署。
- **共享核心（`core/`）**：Rust 纯静态库，统一实现 `rf1` 书籍内容指纹、EPUB/TXT 元数据与章节解析、结构化正文管线、正文净化替换、全文搜索，以及进度/批注/书架/阅读会话的冲突合并。
- **Android 端（`android/`）**：Kotlin + Jetpack Compose 原生客户端，严格区分本地书架与远程书架，通过 Read Server 拉取资源并同步阅读记录。
- **鸿蒙端（`harmony/`）**：后续通过 NAPI 复用 `core/` 扩展至 HarmonyOS NEXT。

## 文档索引

- [架构设计](docs/ARCHITECTURE.md)
- [书籍内容指纹规范 (rf1)](docs/BOOK_FINGERPRINT.md)
- [同步协议与数据结构规范](docs/SYNC_PROTOCOL.md)

## 快速启动飞牛 NAS 服务端（Docker Compose）

```bash
cd server
# 编辑 docker-compose.yml，把 /books 卷挂载到你的飞牛 NAS 电子书目录
docker compose up -d --build
```

启动后访问 `http://<NAS-IP>:8080` 进入书库管理台：

- **书库管理**：拖拽上传，按书名/作者搜索，按格式、来源、书架归属（已归类/未归类）筛选与排序，分页加载；后台异步扫描并实时显示进度；卡片展示阅读进度，支持多选批量加入书架或删除；编辑书名/作者/简介/语言与封面，抽屉内可下载原文件，删除或恢复已忽略书籍。
- **书架**：新建书架与多级文件夹，把书加入指定书架/文件夹；支持拖动书籍移动/排序、拖动书架与同层文件夹排序，以及多选批量移动/移出，提供“未归类”视图集中整理新书。
- **阅读**：查看每本书的同步阅读进度（进度条、设备、更新时间）以及书签/划线标注，支持按类型和书籍筛选，点击可打开书籍详情。
- **阅读统计**：总阅读时长、每日时长时间轴（可选 7/30/90/365 天窗口）、远程书籍排行与最近阅读记录。
- **章节预览**：在书籍抽屉中查看解析出的章节目录，并预览结构化正文，便于核对 EPUB/TXT 解析结果。

`/books` 始终只读挂载；网页上传的书籍写入 `/data/uploads/`，两者都会参与扫描并按内容指纹去重。

## 本地开发与测试

```bash
cargo test --workspace
```

## 鉴权

设置环境变量 `READ_AUTH_TOKEN` 后，除 `/api/v1/health` 外的接口都要求 `Authorization: Bearer <token>`；未设置时建议只在局域网或 VPN 内使用。
