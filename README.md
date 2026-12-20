# 番茄钟 · Pomodoro Rust（Tauri 2 升级版）

一个 Windows 桌面番茄钟浮窗：**无边框、透明、始终置顶**，带托盘图标与系统通知。

这个仓库原来基于 **Electron 44 + React 18**，现已用 **Rust + Tauri 2** 重构。界面继续复用
React 18 组件（`src/widget.js`），桌面壳、窗口管理、托盘、单实例、通知与自启动全部改由 Rust 负责，
WebView 使用 Windows 自带的 **WebView2 Runtime**。

![番茄钟浮窗](docs/screenshot.png)

[English](README.en.md) · [MIT License](LICENSE)

---

## 重构前后对比

| 项目 | Electron 版（v1.0.0） | Rust / Tauri 版（v2.0.0） |
| --- | --- | --- |
| 桌面运行时 | Electron 44（自带 Chromium + Node） | Rust + Tauri 2 + 系统 WebView2 |
| 主进程 | Node.js（`main.js` + `preload.js`） | Rust（`src-tauri/src/main.rs`） |
| 界面 | React 18 | React 18（复用同一套组件） |
| Windows 安装包 | 免安装便携包约 **98.44 MiB** | NSIS 安装包约 **1.4 MiB** |
| 单文件 exe | — | release 二进制约 **3.7 MiB** |
| 安装包体积变化 | 基准 | **缩小约 98.5%** |

> 体积对比基准：Electron 版 release `v1.0.0` 的 `Pomodoro-1.0.0-portable.exe`（103,220,259 字节）。
> 不同 Rust/NSIS 工具链版本会导致几十 KB 的差异。

---

## 功能

### 计时

- **专注 / 短休息 / 长休息** 三段循环，默认 25 / 5 / 15 分钟，均可调整
- **长休息间隔**可调（默认每完成 4 个番茄进入一次长休息）
- 开始 / 暂停 / 继续 / 重置 / 跳过
- **自动开始下一段**可关闭；关掉后每段结束会停在「未启动」状态等你手动开始
- 阶段结束时三音提示，用 WebAudio 现场合成，**不依赖任何音频文件**
- 同时弹一条 Windows 系统通知

### 交互规则

- **计时中 / 暂停中，最下面一排阶段按钮是禁用的**
- 换阶段只有两条正规路径：
  - **跳过** —— 结束当前阶段，按长休息节律进入下一阶段；专注被跳过**同样计入完成数**
  - **重置** —— 回到未启动状态，**此时**才能手动切阶段
- 副标题 `第 n/N 个番茄` 显示本轮进度

### 窗口

- 无边框 + 透明 + 始终置顶，**不占任务栏**
- 拖动标题栏移动窗口，位置与尺寸会被记住
- 点右上角 ⌄ 收起成小胶囊；**窗口会跟着缩到胶囊大小**
- 收起后**胶囊主体也是拖动区**，可直接拖动窗口
- 收起状态点胶囊右侧 **⌃ 箭头**展开
- 拖出屏幕会自动拉回工作区，始终保留一部分可见
- 每 2.5 秒重新申明一次置顶，且不抢焦点

### 托盘

| 菜单项 | 作用 |
| --- | --- |
| 显示 / 隐藏浮窗 | 左键单击托盘图标同效 |
| 始终置顶 | 关掉即变成普通窗口 |
| 开机自启 | 写入当前用户启动项（`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`） |
| 退出 | 真正退出（关窗口不会退出，托盘常驻） |

托盘悬浮提示实时显示 `番茄钟 · 专注 24:31` 这样的进度。

### 健壮性

- 刷新/重启后**正在跑的计时接着走**（持久化绝对时间戳，不是剩余量）
- 再次启动只保留一个实例：唤醒已有窗口、拉回工作区、展开并高亮
- 渲染页有语法错误时构建期直接失败，不会把白屏包发出去
- 渲染层就绪后会写 `renderer-ready.json`，方便排查白屏

---

## 技术架构

```
┌──────────────────── Rust 桌面壳（src-tauri/src/main.rs）────────────────────┐
│ Tauri 2：无边框/透明/置顶窗口 · 托盘菜单 · 单实例 · 通知 · 自启动          │
│ Win32：工作区 clamp · 原生拖动 · 置顶守护（2.5s） · ShowWindow 隐藏/显示    │
│ 数据目录：POMODORO_DATA_DIR / %LOCALAPPDATA%\Pomodoro / 可执行文件旁 app-data │
└───────────────┬─────────────────────────────────────────────────────────────┘
                │ Tauri IPC / event
┌───────────────▼──────────── WebView2（系统自带）─────────────────────────────┐
│ renderer/index.html（构建产物，自包含 HTML）                                │
│  React 18 UMD（内联） + src/widget.js（内联） + src/tokens.mjs（内联）       │
│  window.pomodoroShell.{ platform, reportSize, setTooltip, notify, startDrag }│
└──────────────────────────────────────────────────────────────────────────────┘
```

### 关键设计

- **界面源码只保留一份**：`src/widget.js` 与 `src/tokens.mjs` 继续作为唯一真源，
  `scripts/build-renderer.mjs` 把它们和 React UMD 内联成 `renderer/index.html`，Tauri 直接加载。
- **原生拖动**：标题栏与胶囊主体通过 `startDrag()` 调用 Tauri 的 `start_dragging()`；
  胶囊上的展开箭头排除在拖动区外，避免拖动时误触展开。
- **原生窗口控制**：显示/隐藏、置顶都使用 Win32 API，避免 Tauri/tao 内部可见标志与原生
  `ShowWindow` 不同步导致的「隐藏无效 / 切置顶时窗口消失」问题。
- **数据目录自适应**：优先 `POMODORO_DATA_DIR`，其次 `%LOCALAPPDATA%\Pomodoro`；
  如果受限环境拒绝写入 AppData，则退回可执行文件旁的 `app-data`，再退回系统临时目录。
  WebView2 的用户数据目录跟随同一个根目录。
- **单实例**：`tauri-plugin-single-instance` 触发 `reveal_main`，发出 `reveal` 事件让前端展开并高亮。

---

## 目录结构

```
pomodoro-rust/
├─ package.json                # 仅保留 React 构建依赖与脚本
├─ make-icons.py               # 生成 assets/ 与 src-tauri/icons/ 图标
├─ LICENSE                     # MIT
├─ src/
│  ├─ widget.js                # React 组件唯一真源：计时引擎 + 浮窗 UI + 样式
│  └─ tokens.mjs               # 设计 token：浅色 / 深色 CSS 变量
├─ scripts/
│  ├─ build-renderer.mjs       # 生成 Tauri 渲染页 renderer/index.html
│  ├─ dom-test.mjs             # 真实浏览器测试：组件本体（26 项）
│  ├─ dom-test-tauri.mjs       # 真实浏览器测试：Tauri 外壳契约（21 项）
│  ├─ check-assets.mjs         # 检查 Tauri 图标资源
│  ├─ make-screenshot.mjs      # 生成 docs/screenshot.png
│  └─ verify-all.mjs           # 一条命令跑完构建 + 测试（--package 追加打包）
├─ src-tauri/
│  ├─ Cargo.toml               # Rust 包与 Tauri 插件依赖
│  ├─ tauri.conf.json          # 窗口、bundle、图标配置
│  ├─ build.rs
│  ├─ capabilities/default.json
│  ├─ icons/                   # icon.ico / icon.png / tray.png
│  └─ src/main.rs              # Rust 桌面壳全部逻辑
├─ assets/                     # 原始图标与资源
├─ docs/screenshot.png         # 界面截图
└─ renderer/                   # 构建产物（gitignore）
```

---

## 构建与打包

### 环境要求

- **Windows 10 / 11 x64**
- **Rust**（stable；本项目在 Rust 1.100.1、GNU 工具链 `x86_64-pc-windows-gnu` 上构建）
- **Tauri CLI v2**：`cargo install tauri-cli --version "^2"`
- **Node.js ≥ 20**（只用于生成渲染页与运行 DOM 测试）
- **WebView2 Runtime**（Windows 10/11 通常已自带；NSIS 安装包配置为跳过自动安装）
- 可选：Python + Pillow（只在 `npm run icons` 重新生成图标时需要）
- 可选：Chrome / Edge（只在运行 DOM 测试时需要）

### 命令

```bash
npm install                # 安装 React UMD 构建依赖（不再安装 Electron）
npm run renderer           # 生成 renderer/index.html
npm run test               # 组件 DOM 测试 + Tauri 外壳 DOM 测试
npm run dev                # cargo tauri dev（开发运行）
npm run build              # cargo tauri build（release exe + NSIS 安装包）
node scripts/verify-all.mjs --package   # 构建 + 全部测试 + 打包
```

构建产物：

- `src-tauri/target/release/pomodoro.exe`
- `src-tauri/target/release/bundle/nsis/Pomodoro_2.0.0_x64-setup.exe`

> 如果所在网络访问 crates.io 很慢，可以在本机 `.cargo/config.toml`（已加入
> `.git/info/exclude`，不会提交）里配置 rsproxy 等国内镜像。

---

## 数据目录

运行时的 `window-state.json`、`app.log`、`renderer-ready.json` 与 WebView2 数据目录
统一放在应用数据根目录：

1. 环境变量 `POMODORO_DATA_DIR`（便携 / 隔离测试用）
2. `%LOCALAPPDATA%\Pomodoro`
3. 可执行文件旁的 `app-data\`（便携版）
4. 系统临时目录下的 `Pomodoro\`

原 Electron 版的 `%APPDATA%\番茄钟` 数据不会被修改或删除。

---

## 验证

- `scripts/dom-test.mjs`：26/26 通过（组件本体，真实浏览器）
- `scripts/dom-test-tauri.mjs`：21/21 通过（Tauri 外壳契约，真实浏览器）
- 真实运行对比：在同一台机器上同时运行 Electron 原版与 Rust/Tauri 版，通过 WebView2/Chromium
  DevTools 协议执行相同交互序列（开始 / 暂停 / 继续 / 重置 / 跳过 / 设置开关 / 收起 / 展开），
  两边界面文本、状态、按钮禁用规则、胶囊尺寸（136×60）与展开尺寸（264×298）一致；
  另外验证了单实例唤醒、关闭到托盘、显示/隐藏、置顶切换、重启后计时续跑与窗口位置恢复。

---

## License

[MIT](LICENSE)
