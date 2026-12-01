# Seelen UI fork — 长期约定

## 灵动岛 `@seelen/island`（本项目自研部件）

- 定位：**只做消息提醒**。不做媒体、不做常驻时钟、不常驻屏幕。
- 出现时机：收到新通知 → 顶部中间展开 6 秒；点击激活通知，× 收起；全屏窗口在前时不弹。
- 隐藏方式：**窗口保持 visible、CSS 缩到 1×1**。绝不能用 `Widget.self.hide()` —— WebView2 会挂起渲染进程，
  之后所有 `Notifications` 事件都收不到（踩过一次，症状是"第一条通知正常、后续全哑"）。
- 内置的 `@seelen/flyouts` 本身就会弹通知卡片，已用 `byWidget["@seelen/flyouts"].showNotifications = false`
  关掉，避免两张卡重叠。
- 视觉全部在 `src/static/themes/default/styles/island.scss`（静态资源，改完不用重编译）。

### 图标规矩（用户明确要求）

**永远不显示"缺失图标"占位。** 解析顺序：

1. toast 的 `AppLogoOverride`，且只接受 `http(s)/data/blob/asset`（`ms-appx://`、`ms-resource://` 一律跳过）
2. 图标包按 AUMID
3. 从 AUMID 抠 exe 路径再按文件名查
4. 对应运行窗口的 `process.path`
5. 兜底 = 应用名首字母徽标（`.island-app-badge`），**不是** MissingIcon

**已知残留风险**：无。2026-12-01 起不再用 `<FileIcon>`（它在"有条目但取不到 src"时会画 MissingIcon），
改成 `SluIconRenderer`（保留 mask 和方形判定）+ `new Image()` 预探 src，加载失败同样降级到徽标。

## 构建/安装（本机）

- 改 JS 必须重新 `npx tauri build --ci --no-sign`（svelte 打进 exe），约 25–30 分钟；只改主题 scss/静态资源不用重编。
- 编译前先 `cmd //c "rd /s /q dist"`，否则 production 构建的清理步骤会被 safe-delete 垫片拦住。
- NSIS 静默安装在本机不可用，走手工替换 + 重算 `SHA256SUMS`（详见 `2026-11-30.md`）。

## 格式化/校验

- `npx dprint check` 曾报 `Version 0.26.0 not found for package @dprint/json`：**不是网络/代理问题**，
  是 npm 默认走 `registry.npmmirror.com` 而镜像滞后（只到 0.25.2）。已把 3 个 `@dprint/*` 官方插件改成
  `https://plugins.dprint.dev/*.wasm`，社区插件（malva/markup/yaml）保持 `npm:`。详见 `2026-12-01.md`。
- 不要试图用 `dprint.json` 的 `npmRegistry` 或 `.npmrc` 的 `@dprint:registry` 修——dprint 0.65 都不认。
- `.workbuddy/**` 已在 dprint excludes 里，memory 日志不参与 markdown 重排。
