# Android 客户端（Phase 2）

技术栈规划：
- **UI 层**：Kotlin + Jetpack Compose（Material 3），原生 Canvas 分页渲染（仿真/覆盖/平移/滚动翻页）。
- **本地存储**：Room / SQLite + 书籍本地缓存沙盒。
- **数据源**：只对接 `ReadServerSource`（OkHttp + `/api/v1` REST API，Range 断点下载）；不使用 SMB / WebDAV。
- **书架模型**：本地书架（仅手机导入书，不上传）与远程书架（镜像 NAS 虚拟书架与多级文件夹，双端可整理）。
- **共享核心**：通过 UniFFI 绑定 `../core` (`read-core`)，复用 `rf1` 指纹、结构化正文管线、净化替换、全文搜索与同步合并逻辑。

## 当前进度

### M0 基础版本

已包含：
- `app`：Compose Material 3 服务器配置页与原生核心验证界面。
- `core-network`：地址规范化、OkHttp `/api/v1/health` 自检、Kotlinx Serialization 响应模型。
- `core-db`：Room 持久化服务器地址与访问令牌。
- `core-native`：自动交叉编译 `read-core`、生成 UniFFI Kotlin 绑定并打包 arm64-v8a 动态库。

### M1 远程书库与按需缓存

- `core-network`：`/api/v1/books` 远程书库列表（Bearer Token 鉴权）与 `/api/v1/books/{fingerprint}/file` Range 断点续传下载。
- `core-db`：`cached_books` 缓存索引表（数据库版本 2，含 1→2 迁移），记录本地文件路径与缓存时间。
- `app`：书库页展示 NAS 远程书籍、搜索、下拉刷新入口、单本下载进度与「已缓存」标记；服务器不可达时回退展示已缓存书籍。

### M2 离线阅读闭环

- `read-core`：UniFFI 新增 `MobileBook` 对象（`openFile`/`title`/`author`/`chapterCount`/`chaptersJson`/`chapterJson`），章节列表在打开时解析一次，章节正文按需读取并输出结构化 JSON。
- `core-native`：`RustBook` 把 Rust 章节 JSON 映射为 `ChapterSummary` / `BookChapter` / `ReaderBlock`（标题、段落、粗斜体、链接、插图、分隔线）。
- `core-db`：`reading_progress` 阅读进度表（数据库版本 3，含 2→3 迁移）。
- `app`：阅读页使用纸张配色与衬线排版滚动阅读，支持目录跳转、上一章/下一章、打开时恢复上次章节并自动写回进度；书库中已缓存书籍点击即可阅读。

构建环境：JDK 17、Android SDK 35、NDK 27.2.12479018、Rust `aarch64-linux-android` target、`cargo-ndk` 3.5.4。

```bash
cd android
./gradlew :app:assembleDebug
./gradlew test
```

APK 输出：`app/build/outputs/apk/debug/app-debug.apk`。M0 仅支持 arm64-v8a 设备；后续里程碑再按需增加其他 ABI。
