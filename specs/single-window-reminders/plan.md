# FEAT-024 实施计划

## 现有结构
Rust `Settings` / `PersistedState` 位于 `src-tauri/src/lib.rs`；调度器维护 `RuntimeState.active`，每条提醒一扇 Tauri 窗口，窗口由 `show_popup_with_layout` 创建并用 `popup_label` 标识。现有 `popup.html/js` 有完成、延后、编辑和图片操作；测量链由 `fitPopup` 调用 `popup_resize`。主页保存通过 `state_save`，设置表单由 `frontend/renderer.js` 渲染与持久化。FEAT-023 的 `agent_control.rs` 直接更新 settings，需兼容新增字段。

## 实施
1. Settings 增加 `popup_display_mode` 与 `popup_order`，默认/旧 JSON 为 `multi`/空序列并清理无效 ID 与重复 ID。设置页新增简短模式选择。
2. 单窗口使用独立 `single.html/js/css` 和明确固定尺寸。列表项复用相同 Rust 命令，但按 ID 处理；图片打开、默认/明天/自定义延后、备注编辑等复用现有控件行为。无到期项时关闭。
3. Rust 调度与模式保存统一 reconcile 当前到期集合。切换成功后先准备目标窗口/内容，再退出旧窗口；记录迁移抑制标记避免 Destroyed 回调误删新 runtime。保存失败不动运行窗口。合成预览 ID 纳入单独路径。
4. 手动顺序持久化在设置内。排序 helper 将仍到期的旧序列与新到期条目合并；新条目按时间追加，重启按保存顺序恢复；排序保存失败回滚。multi 模式不应用该顺序。
5. 挂接托盘收起/展开、60 秒关闭冷却、折叠计时器、置顶更新和 Agent 设置编辑；单窗口关闭及空列表释放窗口和 runtime。
6. 加 Node/Rust 纯逻辑测试，更新需求记录、README、更新记录和版本报告；在隔离 identifier/state 下构建和启动，检查 DLL 依赖并生成独立便携目录；审查后提交并推送 main（不创建正式 Release）。

## 风险与决策
- 多个 Tauri 窗口销毁事件与迁移交错：先按 ID 检查当前主窗口/当前活跃映射，只有自然关闭且不存在新主窗口时做冷却/清理。
- 单窗口 UI 不复用 popup 的自动尺寸测量脚本，避免进入 BUG-013 已跟踪的测量反馈路径。
- 共享 Cargo target 但禁止并发 Cargo；测试与构建串行执行。
- 自动化测试与成功启动仅证明隔离环境加载，不等同人工 GUI、托盘、多屏或 BUG-013 验收。
