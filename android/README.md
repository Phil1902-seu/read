# Android 客户端（Phase 2）

技术栈规划：
- **UI 层**：Kotlin + Jetpack Compose（Material 3），原生 Canvas 分页渲染（仿真/覆盖/平移/滚动翻页）。
- **本地存储**：Room / SQLite + 书籍本地缓存沙盒。
- **数据源**：只对接 `ReadServerSource`（OkHttp + `/api/v1` REST API，Range 断点下载）；不使用 SMB / WebDAV。
- **书架模型**：本地书架（仅手机导入书，不上传）与远程书架（镜像 NAS 虚拟书架与多级文件夹，双端可整理）。
- **共享核心**：通过 UniFFI 绑定 `../core` (`read-core`)，复用 `rf1` 指纹、结构化正文管线、净化替换、全文搜索与同步合并逻辑。
