# HarmonyOS NEXT 客户端（Phase 4 预留）

技术栈规划：
- **UI 层**：ArkTS + ArkUI
- **共享核心**：通过 `ohos-rs` / NAPI 将 `../core` (`read-core`) 编译为 `aarch64-unknown-linux-ohos` 动态库供 ArkTS 调用。
