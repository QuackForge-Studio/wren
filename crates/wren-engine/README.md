# wren-engine

Official meta-crate for **Wren** — the AI-Agent-Native Rust game engine.

## Feature Flags
- **Default (`[]`)**: Zero-GPU deterministic core (`core`, `sim`, `scene`, `ai`). Safe for headless CI, cloud QA farms, RL clusters, and WASM.
- **`render`**: Adds `wren-render` (`wgpu` 2D/3D offscreen PNG + `winit` windowed runner + CPU fallback).
- **`hotreload`**: Adds `wren-hotreload` (`cdylib` Snapshot-on-Reload + Cargo JSON diagnostics).
- **`mcp`**: Adds `wren-mcp` (Stdio JSON-RPC 2.0 MCP Server with 13 tools).
- **`full`**: Enables `render`, `hotreload`, and `mcp`.
