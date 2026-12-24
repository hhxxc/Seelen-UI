# Seelen UI fork — 长期约定

## 灵动岛 `@seelen/island`（本项目自研部件）

> **2026-12-19：已停用。** 用户在 `settings.json` 里 `byWidget["@seelen/island"].enabled = false`
> （备份 `settings.json.bak-20261219-disable-island`），改用外部独立应用 **NodeLane Island**
> （程序目录 `D:\soft-install\NodeLane Island\island.exe`；配置 `%APPDATA%\Island\config.toml`）
> 承担灵动岛。以下旧说明仅备查，别再去改它。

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

## 壁纸库（用户数据，非仓库代码）

- 库目录 `%APPDATA%\com.seelen.seelen-ui\wallpapers\<id>\`，每个壁纸一个文件夹：图片 + `metadata.yml`
  （等价于 `metadata.slu`，二选一即可被识别；**不要手写 SLU 二进制**）。
- 加壁纸不用重编译：运行中落盘即可，notify watcher 会 reload 并 emit。
  细节（id 必须以 `@user/` 开头、`thumbnailFilename` 对图片必填等）见 `2026-12-06.md`。
- 用户的 4K 收藏原图在 `F:\ThinkbookUserData\Pictures\壁纸_4K`（附 `来源说明.txt` 台账），
  导入库时**只复制、不动原图**。
- **自动导入（2026-12-19 起）**：`src/background/state/application/wallpaper_import.rs` 监听
  `%APPDATA%\com.seelen.seelen-ui\wallpaper-import-folders.txt` 里列的目录（现为上面的 `壁纸_4K`），
  新下载的图/视频自动复制进库（去 `【…】` 前缀作 displayName）、生成缩略图、追加进所有可见集合，
  状态记在 `wallpaper-import-state.json`（按源路径+size+mtime 去重；库里已有同名同大小文件只记录不导）。
  以后用户说"又加了壁纸"：若文件已在源目录 → 走自动导入，查日志 `wallpaper_import` 行 + 集合数量即可；
  若要手工命名/描述仍可手动落盘（见 `2026-12-06.md`）。

## 构建/安装（本机）

- **只改前端**（svelte/react/ts/scss 里的 widget 逻辑）：`npm run build:ui -- --production`（约 4s）
  → 只把受影响的 `dist/<app>/` 拷到安装目录的同名位置 → `slu.exe restart`。**不用重编 Rust**。
  （`dist/**` 是运行时从磁盘加载的，不进 exe，也不参与 `SHA256SUMS` 校验。）
- **改了 Rust**（`src/background/**`、`src/service/**`）：必须 `npx tauri build --ci --no-sign`，约 25–30 分钟。
  只改主题 scss/静态资源不用重编。
- **构建前必须** `[System.IO.Directory]::Delete("D:\Seelen-UI\dist", $true)`
  （`cmd //c "rd /s /q dist"` 也行但带空格路径会失败；UI 构建自己 `rm dist` 会撞 safe-delete 阈值）。
- 运行中换 exe：`mv` 旧 exe 改名 → `cp` 新的 → `slu.exe restart`（`cp` 直接覆盖会 Device or resource busy）。
- 换 `slu-service.exe` 后 `taskkill` 会被拒（计划任务 `\Seelen\Seelen UI Service` 高权限拉起），
  要用 `Stop-ScheduledTask -TaskPath "\Seelen\"` + `Start-ScheduledTask`。
- 手工装包要同时换 `dist/`（UI 产物）和 `static/`，`SHA256SUMS` 只覆盖 `static/**`；
  从 2026-12-06 起，`static/static/...` 这类**嵌套副本会在启动时自动删除**，不再卡在完整性弹窗。
- ⚠️ **手拷任何 `static/**` 文件后，必须重算 `SHA256SUMS`**（`<sha256>  <相对路径>` 格式）。
  否则下次启动弹「文件完整性检查失败」拒绝运行（2026-12-12 因手拷 toolbar-plugin.js + fancy-toolbar.scss
  忘重算踩了一次）。重算脚本 `%TEMP%\recalc_sums.py`（比对 walk static 与 SUMS，输出不一致/新增/已删三类），
  改完复核 0 不一致再 `slu.exe restart`。详见 `2026-12-11.md`。
- NSIS 静默安装在本机不可用，走手工替换 + 重算 `SHA256SUMS`（详见 `2026-11-30.md`）。
- **2026-12-24 v2.9.0 合并后备查**：
  - 手工装包时 `static/` 要从 **`src/static`** 镜像（344 文件，与构建期 `SHA256SUMS` 一一对应），
    **别用 `target/release/static`** —— 那里混着 22 个旧 icons 残留，不在 SUMS 里会触发完整性失败。
  - 上游 2.9 改了 `src/slu`（`slu event`）和 `src/service`：除了 `npx tauri build --ci --no-sign`，
    还要 `cargo build --release --bin slu --bin slu-service`，安装时 4 个文件一起换
    （seelen-ui.exe / slu.exe / slu-service.exe / sluhk.dll）+ dist + static + SHA256SUMS(.sig)。
  - 换 slu-service 前要先 `slu.exe quit` + `Stop-ScheduledTask -TaskPath '\Seelen\'`，之后 `Start-ScheduledTask` 再启动 exe。

## 上游 v2.9.0 合并后备查（2026-12-24，merge 12d4e7023）

- **AppBar 恢复**：上游改为单线程队列 `APP_BAR_QUEUE` / `BarReservation` / `restore_app_bars`，
  `app.rs` 启动调 `listen_for_shell_restart()`；fork 旧的 `REGISTERED_BARS` / `reapply_app_bars` /
  `watch_for_lost_app_bars` 已删。fork 的恢复触发器在 `listen_for_shell_restart` 里：
  TaskbarCreated(settle 2s) / sleep resume(3s) / session unlock(3s) → `RestoreAll` + settled retry。
  **别再引入第二套 appbar 注册表**。
- **widget 生命周期**：上游用 `WebviewCreation`，`start_all_webviews()` 返回 creations **必须在锁外 `.execute()`**
  （直接丢掉返回值 = 不创建也不编译过，`#[must_use]`）。fork 的 `Arc<WidgetDeployment>` 快照、锁外 suspend/删陈旧、
  探活 `is_locked` 守卫、wedged webview 重建都在，但走 creations 模式。
- **上游已自带**：DDC/CI 内屏跳过(#2052，fork 额外保留 `SIMULATED_` 虚拟屏跳过)、explorer 重启 appbar 恢复、
  tray 闪烁(#2045)、webview 锁外创建/冷启动加固。`checksums.rs` 上游改用 `crate::is_local_dev()`，
  fork 跳签名补丁仍保留。
- **seasonal events（默认开）**：`christmas (25/12)` 到 12-25 自动接管主题+壁纸并锁选择器，结束恢复；
  不想用去 设置 → Extras → Seasonal events 关掉。`slu event list / set <name> / clear` 可手动控制。

## 换壁纸的性能链路（用户明确抱怨过 3 次，务必别退化）

桌面卡顿的唯一真凶是**系统强调色跟随**（`useAccentColor`），不是渲染：

- `--system-accent-*` 由 WebView2/Chromium 直接读系统 → 跟随壁纸**必须**写注册表 + 全局广播
  `ImmersiveColorSet` → Explorer/DWM/所有应用重绘 → 鼠标拖不动（实测掉帧 54–300ms）。
- ✅ **2026-12-07 已改成"只改 Seelen 内部"**：`useAccentColor` 现在只把取色结果发给 Seelen 自己的组件
  （新命令 `SystemSetWallpaperAccentColor` + 事件 `wallpaper::accent-changed`），
  **完全不写 Windows 强调色** → 切换壁纸零掉帧，系统色 `#7B5426` 全程不变。
  组件侧壁纸色优先、系统色兜底（`theming.ts`）。**6s 延迟 + 10min 冷却已删**（它们只为压制系统广播）。
- 其它已修的卡点：原生壁纸交 shell 的必须是**按屏幕分辨率缩放过的副本**（不是 4K/8K 原图）；
  取色必须走 `createImageBitmap(blob,{resizeWidth})` 离线解码 + 按 src 缓存 + 确定性种子；
  画廊缩略图必须是 640px 真缩略图（`background/resources/thumbnails.rs` 生成 + 启动回填）。

### 壁纸集合的坑（`slu wallpaper next` 不换图的真正原因）

- `settings.json` → `byWidget["@seelen/wallpaper-manager"].defaultCollection` 指向哪个集合，
  `next/prev` 就在哪个集合里轮播。**集合只有 1 张 = 永远不换图**。
- 在设置页"应用/启用"某张壁纸时，会**自动建一个 hidden 的单壁纸集合**并把 `default_collection` 指过去
  → 用户随手点一张壁纸，`next/prev` 就废了。**两处来源**：后端 `src/background/resources/mod.rs:365`
  （集合名写死 `"-"`）和前端 `settings/modules/resources/Widget/Wall/application.ts:180`
  `getOrCreateHiddenCollection()`（集合名 = 壁纸名）。看到 name 是壁纸名 → 是前端那条路径。
  排查判据：`next` 不换图时先看 `defaultCollection` 指向的集合有几张。
- 库里有几张壁纸就建几个成员的集合（2026-12-14 起 14 张，集合 `75cc5941-…` 已改名「全部壁纸」，可见）。
- ⚠️ **壁纸主色可能和系统强调色撞色**（`a980b709` 取出来正好是 `#7B5426`），
  看起来像"回落到系统色"，其实是壁纸自己的颜色 —— 判断"是否回落"要看**后端 accent 是不是 null**，
  不能只看 CSS 变量的颜色。
- 删除壁纸要走 `invoke("remove_resource", {kind:"Wallpaper", id})`（bundled widget 调用不弹权限框），
  **它不会清理 `settings.json` 里的 `wallpaperCollections`** → 集合里的 id 要自己剔掉，否则悬空引用。


## 术语澄清（2026-12-11）

用户说的**"顶部 dock" = fancy-toolbar**（`position: Top`），不是 `@seelen/weg`。
当前 weg 是 `position: Bottom` + `hideMode: Always`，跟顶栏问题无关。别再往 weg 上查。

### 顶栏微信未读提示：右上角红点角标（2026-12-14 定，用户两次否决闪烁/圆点）

`button[style*="--tb-tray-weixin"]::after` 画 **5px 红色**（`--color-red-600`）角标压在图标右上角，
外加 1.5px `--slu-std-bg-color` 镂空描边；开关是 `:root[data-weixin-unread]`
（`fancy-toolbar/App.svelte` 用 `toggleAttribute` 写）。**常亮不闪。**

**别再改回动效或图标下方的点**：① 最初的 outline 圆环比按钮大 4px、被 `.ft-bar` 的 `overflow: hidden`
裁成 `{ }`，再加 900ms 频闪 → 用户说"太丑"；② 换成图标下方强调色小圆点 → 用户说"不美观、不直观"。
成熟做法是右上角角标（macOS/手机/Win11 徽章）。**别用强调色**：用户强调色是棕黄，压绿色图标看不清。
角标不能超出按钮的 4px padding（超出即被裁）。详见 `2026-12-14.md`。

#### 历史：`.ft-image-mask` 黑块机制（已确认，未复现）

`Unknown.svelte` 里 `isMask` 图标渲染 `<span class="ft-image-mask">`，底色由主题给
`var(--slu-std-fg-color)` = **`oklch(0.18 0 0)` 近黑`** → **mask 一失效就是一块纯黑方块**。
当时的闪烁把 `filter: drop-shadow` 加在祖先 Button 上，"祖先 filter + 后代 mask" 是 Chromium 里
mask 最易丢的组合。现在按钮上已无任何 filter/opacity 动画，这条路径不再触发。详见 `2026-12-11.md`。

⚠️ **别再造合成样本复现**：10 轮探针（真实关键帧+全按钮、opacity 淡入淡出、mask 重载窗口期）
全部无黑块。合成 span 走不到真实 `convertFileSrc`/`asset.localhost` + 主题 scoped class 路径。
要复现必须**让真实微信图标进入未读状态**。

## 排查手法（本项目屡试不爽）

- `dist` 不参与完整性校验 → 可直接往安装目录 `dist/**/index.html` 注入探针，测完用干净构建覆盖回去。
- 探针：`new Image().src='http://127.0.0.1:18777/<kind>?m='+encodeURIComponent(msg)` + rAF 测帧间隔 +
  包一层 `console.log` 转发，配合 python `http.server`，可与后端日志**对齐到毫秒**。
- ⚠️ `settings.json` 的**外部修改不热生效**（watcher 那段被注释了），改完必须重启应用。


## 推送流程（用户明确要求 2026-12-01）

**每次推送前必须再查一遍敏感信息，不能只看"这个是自己的 fork"就跳过。**

- 远端：`fork` = `github.com/hhxxc/Seelen-UI`（**PUBLIC**），本地 `local-fork` → 远端 `fork-patches`，fast-forward。
- 原因：仓库虽然是自己的 fork，但 public → 推上去即公开，且有过 `git add .` 带出凭据的教训（2026-10-14）。
- 四层都要扫：① 工作区跟踪文件 ② 未跟踪且未忽略（最危险的一层）③ 全部分支的历史 patch ④ 对象库全量 blob。
- 脚本：`%TEMP%\scan_fork.py`（HIGH：gh*_/github_pat_/sk-/AKIA/私钥/JWT/URL 内嵌口令/企微 corp id；
  MED：password|secret|token 赋值、内网 IP、`%USERPROFILE%` 本机路径）。跑完看 HIGH 必须为 0。
- 扫描范围：`origin/master..local-fork`（fork 独有改动 = 我们推上去的全部内容）+ 工作区 + 未跟踪；
  上游官方历史不重复审。**实际要推的范围看 `fork/fork-patches..local-fork`**。
  当前基线：2026-12-24 推到 `12d4e7023`（merge 上游 v2.9.0；7 个改动提交 + 1 个合并提交），HIGH = 0。
  `%TEMP%\scan_fork.py` 在 2026-12-24 已重建（TEMP 被清过）：层 1 HEAD 树全文件、层 2 未跟踪、层 3 fork 提交 patch、
  层 4 `rev-list --objects fork/fork-patches..HEAD` 的 blob（stdin 喂 batch-check）。
  待推送范围含 fork 树里的 memory 笔记 → MED 大量 `%APPDATA%`/`%LOCALAPPDATA%` 占位符（已公开，误报可忽略）；
  另有 hash.yml 的 `password: "9c06d432"` 等 i18n 哈希误报。
- ⚠️ `scan_fork.py` 的 blob 层要用 **stdin** 喂 sha（`git cat-file --batch-check` 不吃位置参数），
  否则 blobs=0 假通过。
- ⚠️ **本机 GitHub 直连不通**（github.com:443 TCP 失败，国内站点正常）。
  代理端口是**变的**，别记死：本地 `9696` / `7890` / 路由器上的代理全挂时，
  clash-verge 的 mihomo 实际监听在 **`127.0.0.1:45097`**（2026-12-07 实测有效）。
  找法：`Get-NetTCPConnection -State Listen` 按 `verge-mihomo`/`clash-verge` 的 PID 反查端口，
  再 `git -c http.proxy=http://127.0.0.1:<port> ls-remote` 试。**用 `-c` 临时指定，别写进 git config。**
  2026-12-24 实测：mihomo 监听 `127.0.0.1:7897`；`curl -x http://127.0.0.1:7897` schannel 握手失败，
  但 `curl -x socks5h://127.0.0.1:7897` 与 `git fetch` 直连都通（直连时好时坏，先试直连再试 socks5h / openssl）。

- 推送后确认：`git ls-remote --heads fork refs/heads/fork-patches` 要和本地 HEAD 一致。

## 格式化/校验

- `npx dprint check` 曾报 `Version 0.26.0 not found for package @dprint/json`：**不是网络/代理问题**，
  是 npm 默认走 `registry.npmmirror.com` 而镜像滞后（只到 0.25.2）。已把 3 个 `@dprint/*` 官方插件改成
  `https://plugins.dprint.dev/*.wasm`，社区插件（malva/markup/yaml）保持 `npm:`。详见 `2026-12-01.md`。
- 不要试图用 `dprint.json` 的 `npmRegistry` 或 `.npmrc` 的 `@dprint:registry` 修——dprint 0.65 都不认。
- `.workbuddy/**` 已在 dprint excludes 里，memory 日志不参与 markdown 重排。

## 待办 / 已知未修（2026-12-07 立）

1. **`fancy-toolbar/state/system.svelte.ts` 的 `THRESHOLD = 2`**：和 dock 那份一模一样的边带判定，
   只判 Top/Bottom。当前工具栏是 `hideMode: Never`，所以没影响；**一旦给它开自动隐藏就会重演
   "鼠标贴边不出来"**。修法照抄 dock：`band = round(8 * monitor.scaleFactor)`。
2. **`weg/App.svelte` 用 `Widget.self.hide()/show()` 处理全屏窗口**：和灵动岛踩过的
   "WebView2 隐藏后渲染进程挂起、之后事件全哑"同一类风险。判据：出现 **dock 彻底不响应、
   只能重启 Seelen 才恢复** → 就是这个，不是阈值问题。修法照抄灵动岛：窗口保持 visible，
   用 CSS / `data-widget-hidden` 收起来。

已修备查（别再重复排查）：dock 的"贴边弹出"触发带原来只有 3 个物理像素（2560×1600@159% 下约 2 CSS px），
`5dc3bc831` 已改成 `EDGE_BAND_CSS_PX = 8` × `scaleFactor`。注意 `PhysicalMonitor` 的 TS 字段是
**`scaleFactor`** 不是 `scale_factor`。

## 排查手法补充（2026-12-07）

- **`PrintWindow(hwnd, hdc, PW_RENDERFULLCONTENT)` 对 WebView2 的 layered 窗口返回全白**，验证"到底有没有画出来"
  必须用 `PIL.ImageGrab.grab(bbox, all_screens=True)` 截真实屏幕。
- 判断"看不见是窗口状态问题还是渲染问题"：查 `WS_EX_TOPMOST/TRANSPARENT/LAYERED`、
  `DwmGetWindowAttribute(DWMWA_CLOAKED)`、`GetLayeredWindowAttributes`（dock 正常态是
  ex=`0x080c0038`、alpha=255、cloaked=0）。
- 探针可以直接读 DOM 几何：`#root` 的 `getBoundingClientRect` + `getComputedStyle().transform`、
  `.taskbar` 的 class、`.weg-items` 子元素数 —— 比猜 CSS 快得多。
- ⚠️ **截图取证前先确认屏幕是亮的**：2026-12-11 排查中途屏幕熄屏/锁屏，
  `ImageGrab.grab` 返回**全黑**（Seelen + explorer 进程都正常存活），白跑好几轮。
  判据：全屏采样绝大多数像素为 `(0,0,0)` → 是熄屏，不是渲染问题。
