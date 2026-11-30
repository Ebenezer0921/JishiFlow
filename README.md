# 及时提醒

一个完全本地运行的 Windows 桌面提醒程序，使用 Tauri、Rust 和 Windows WebView2 构建。

当前版本：`2.6.0`（FEAT-024 验收候选，未正式发布）

## 功能

- 可在设置切换多窗口提醒与单窗口集中列表，集中列表支持拖动手柄与 Alt＋上下键排序
- 手动顺序仅影响展示，重启恢复仍到期事项；新到期事项追加，不修改时间与优先级


- 单条或批量创建提醒
- 可选紧急 / 中等 / 一般分级，独立显示、配色和排序
- 默认分钟与明天指定时间快捷延后
- 日期时间分段滚轮，数字框滚轮不会穿透页面
- 自动排列卡片的间距与屏幕工作区边距可配置
- 为提醒添加本地图片，支持选择、拖入或 Ctrl+V 粘贴
- 到点弹窗、延后提醒、完成与无需提醒
- 四角定位，多条提醒按显示器工作区纵向排列并智能换列，或重叠堆叠
- 托盘驻留与开机启动
- 提醒位置、卡片大小、文字大小、字体和透明度设置
- 设置效果预览与倒计时进度条
- 事项与备注搜索、定位高亮
- JSON 导入与导出
- 数据仅保存在本机，无需登录
- 本机 Agent 控制通道：在程序运行时，允许同一台电脑上的 Agent 通过命令行查询和操作提醒

## 本机 Agent 控制

程序启动后，运行 `tools/jishi-control.ps1`。它通过本机端口调用程序，不直接修改提醒数据文件；程序不用联网，也不需要在程序里配置 AI 密钥。示例：

```powershell
powershell -File tools/jishi-control.ps1 -Action list -ArgumentsJson '{"status":"pending"}'
powershell -File tools/jishi-control.ps1 -Action create -ArgumentsJson '{"title":"取快递","dueAt":"2026-12-01T19:00:00+08:00"}'
powershell -File tools/jishi-control.ps1 -Action snooze -ArgumentsJson '{"id":"提醒ID","dueAt":"2026-12-01T20:00:00+08:00"}'
```

参数复杂时可将 JSON 对象写入 UTF-8 文件并使用 `-InputFile 路径`。支持 `list`、`get`、`create`、`update`、`delete`、`complete`、`disable`、`reopen`、`snooze`、`active`、`show_main`、`collapse_all`、`expand_all`、`get_settings`、`set_setting`。删除须传入 `confirm: true`；创建过期提醒须传入 `allowPast: true`。`set_setting` 当前支持 `defaultSnooze`、`collapseMinutes`、`popupPosition`、`popupAlwaysOnTop`。时间必须是带时区的 ISO 8601 格式。每次只按唯一 ID 修改一条，避免同名事项被误操作。

本机控制令牌保存在当前用户应用数据目录的 `agent-control.json` 中，程序每次启动都会更换。请勿将该文件、提醒数据或包含令牌的命令输出上传到仓库。只有能在本机运行命令的 Agent 才能使用此接口；仅在网页对话里的 Agent 无法直接连接本机。

## 项目结构

- `frontend/`：HTML、CSS 和 JavaScript 界面
- `src-tauri/`：Rust 桌面端、托盘和提醒调度逻辑

## 本地构建

需要 Windows、Rust 工具链、Cargo、Tauri 依赖和 WebView2 Runtime。

```powershell
cd src-tauri
cargo build --release
```

生成的程序位于 `src-tauri/target/release/jishi-reminder.exe`。

## 数据与隐私

提醒数据写入系统应用数据目录，不保存在仓库内，也不会自动上传或同步。

## Codex Cloud

仓库包含 [Codex Cloud 配置说明](docs/CODEX_CLOUD.md) 和可复用的环境准备脚本 `.codex/cloud-setup.sh`。Codex Cloud 可以进行源码修改、前端语法检查和跨平台静态检查；Windows EXE 的最终构建与实机托盘/弹窗验证仍需在 Windows 上完成。
