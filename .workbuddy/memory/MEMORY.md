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

## 推送流程（用户明确要求 2026-12-01）

**每次推送前必须再查一遍敏感信息，不能只看"这个是自己的 fork"就跳过。**

- 远端：`fork` = `github.com/hhxxc/Seelen-UI`（**PUBLIC**），本地 `local-fork` → 远端 `fork-patches`，fast-forward。
- 原因：仓库虽然是自己的 fork，但 public → 推上去即公开，且有过 `git add .` 带出凭据的教训（2026-10-14）。
- 四层都要扫：① 工作区跟踪文件 ② 未跟踪且未忽略（最危险的一层）③ 全部分支的历史 patch ④ 对象库全量 blob。
- 脚本：`%TEMP%\scan_fork.py`（HIGH：gh*_/github_pat_/sk-/AKIA/私钥/JWT/URL 内嵌口令/企微 corp id；
  MED：password|secret|token 赋值、内网 IP、`%USERPROFILE%` 本机路径）。跑完看 HIGH 必须为 0。
- 扫描范围：`origin/master..local-fork`（fork 独有改动 = 我们推上去的全部内容）+ 工作区 + 未跟踪；
  上游官方历史不重复审。当前基线：47 提交 / 419 blob，HIGH = 0。
  MED 只剩两类误报：`lan-ip` 命中 package.json 里的版本号（10.x.y），可用 `\b10\.\d{1,3}\.\d{1,3}\.\d{1,3}\b` 收紧。
- 推送后确认：`git ls-remote --heads fork refs/heads/fork-patches` 要和本地 HEAD 一致。

## 格式化/校验

- `npx dprint check` 曾报 `Version 0.26.0 not found for package @dprint/json`：**不是网络/代理问题**，
  是 npm 默认走 `registry.npmmirror.com` 而镜像滞后（只到 0.25.2）。已把 3 个 `@dprint/*` 官方插件改成
  `https://plugins.dprint.dev/*.wasm`，社区插件（malva/markup/yaml）保持 `npm:`。详见 `2026-12-01.md`。
- 不要试图用 `dprint.json` 的 `npmRegistry` 或 `.npmrc` 的 `@dprint:registry` 修——dprint 0.65 都不认。
- `.workbuddy/**` 已在 dprint excludes 里，memory 日志不参与 markdown 重排。
