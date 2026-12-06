# TypeScript 到 Rust 迁移包

[English](README.md) | 中文

由 `9` 个 TypeScript 源文件生成。

- `types.generated.rs`：机械翻译的接口/枚举/类型别名；使用前审查型变、可空性、品牌类型与确切的 serde 表示。
- `functions.generated.rs`：函数、箭头函数与类方法签名，函数体为 `todo!`；从 IR 翻译函数体，不要凭记忆。
- `components.generated.jsxmap`：schema 版本化的确定性 JSX 树/props/表达式映射，用于 GPUI 或 Leptos 重建。
- `skeleton-index.json`：清单与覆盖核对表。
- `type-conversion-notes.json`：显式的有损转换说明。未知类型有意回退到 `serde_json::Value`，而不是编造标识符。

不要把这些生成的文件盲目提交为实现。把它们当作机械的起点，然后对照 TypeScript 测试/oracle 验证。
