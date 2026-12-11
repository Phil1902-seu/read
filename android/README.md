# Android 客户端（Phase 2）

技术栈规划：
- **UI 层**：Kotlin + Jetpack Compose（Material 3），原生 Canvas 分页渲染（仿真/覆盖/平移/滚动翻页）。
- **本地存储**：Room / SQLite + 书籍本地缓存沙盒。
- **数据源**：只对接 `ReadServerSource`（OkHttp + `/api/v1` REST API，Range 断点下载）；不使用 SMB / WebDAV。
- **书架模型**：本地书架（仅手机导入书，不上传）与远程书架（镜像 NAS 虚拟书架与多级文件夹，双端可整理）。
- **共享核心**：通过 UniFFI 绑定 `../core` (`read-core`)，复用 `rf1` 指纹、结构化正文管线、净化替换、全文搜索与同步合并逻辑。

## M0 基础版本

当前包含：
- `app`：Compose Material 3 服务器配置页与原生核心验证界面。
- `core-network`：地址规范化、OkHttp `/api/v1/health` 自检、Kotlinx Serialization 响应模型。
- `core-db`：Room 持久化服务器地址与访问令牌。
- `core-native`：自动交叉编译 `read-core`、生成 UniFFI Kotlin 绑定并打包 arm64-v8a 动态库。

构建环境：JDK 17、Android SDK 35、NDK 27.2.12479018、Rust `aarch64-linux-android` target、`cargo-ndk` 3.5.4。

```bash
cd android
./gradlew :app:assembleDebug
./gradlew test
```

APK 输出：`app/build/outputs/apk/debug/app-debug.apk`。M0 仅支持 arm64-v8a 设备；后续里程碑再按需增加其他 ABI。
