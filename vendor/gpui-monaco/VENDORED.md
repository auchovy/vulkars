# gpui-monaco (vendored)

- 上游：<https://github.com/ty-ler/gpui-monaco>，commit `6eb58188eeec7d09deb7fafdcd401d236b8cd6c6`（2026-10-23）
- 许可证：MIT（`LICENSE-MIT`）；`crates/gpui-monaco-codicons` 为 CC-BY-4.0（见该 crate 的 `NOTICE`）
- 拷贝范围：`crates/{text,syntax,gpui-monaco,gpui-monaco-languages,gpui-monaco-codicons}`，不含 LSP 桥接与示例

## 相对上游的改动

1. 依赖从上游的 `gpui-pre =0.3.8` / `gpui-pre-platform =0.3.8` / `gpui-pre-sum-tree =0.3.8`
   换为 vulkars 使用的 `gpui =0.3.0` / `gpui_platform =0.3.0` / `gpui_sum_tree =0.3.0`，
   适配两版本之间的少量 API 差异：
   - 删除 `EditorElement`、`SelectionRoot`、`SelectableBlock` 的 `impl IntoElement`
     （gpui 0.3.0 已为所有 `Element` 提供 blanket impl）
   - `KeyContext::new_with_defaults()` 传入 `cx.platform_info().os`
   - `Modifiers::secondary()` / `Keystroke::unparse()` 传入 `cx` / `os`
   - `KeyBinding::load(...)` 末尾参数从 `&DummyKeyboardMapper` 改为 `cx: &App`
   - gpui 0.3.0 的 `KeyBinding::new` 不解码 `secondary-`，`actions.rs` 的默认绑定改经
     `KeyBinding::load` 按平台解析（`binding` 辅助函数）
   - `ShapedGlyphs` 改为经 `into_vec()` / `from_vec()` 修改字形位置
   - `suggest_widget.rs` 的键名参数标注为 `&'static str`
   - gpui 0.3.0 已弃用的 `ScrollWheelEvent` / `on_scroll_wheel` 改为
     `ScrollEvent` / `on_scroll`（`editor.rs` 因导入本 crate 的 `ScrollEvent`
     而使用 `gpui::ScrollEvent`），并删除 `selectable_text.rs` 未使用的
     `IntoElement` 导入
2. `Cargo.toml` 去掉 `examples/`、`gpui-monaco-lsp` 与 dev profile 段，`publish = false`。
