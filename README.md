# Wren

**AI-Agent-Native Game Engine in Rust** — *MIT OR Apache-2.0 Open Core*

Live WASM Simulator & Architecture Showcase: **[wren.quackforge.xyz](https://wren.quackforge.xyz)**

---

## Why Wren?

Wren is built from the ground up with **AI Agents as first-class developers and players**:

1. **AI-as-Developer (`wren-mcp` & `wren-cli`)**
   Built-in stdio JSON-RPC 2.0 MCP Server (13 tools: `schema_list`, `world_inspect`, `scene_*`, `sim_step`, `sim_snapshot`, `sim_restore`, `viewport_capture`, `assert_world`, `hot_reload`) plus a fast CLI for headless playtests, screenshots, and scaffolding.
2. **Deterministic Headless Simulation (`wren-sim`)**
   Zero-GPU core with fixed timestep (`dt`), seeded `ChaCha8Rng`, `StableId` entity addressing, snapshot/rollback, and `InputFrame` / `ReplayLog` determinism.
3. **Declarative Text-First Scenes (`wren-scene`)**
   Clean JSON/RON scene and prefab definitions with auto-generated JSON Schemas (`schemars`) from the component registry.
4. **AI-as-Player & Runtime NPC Agents (`wren-ai`)**
   Structured `ObservationEncoder`, schema-backed `ActionSpace`, `AgentController` (heuristic bot, IPC, async LLM), and `AssertionRunner` invariant verification.

## Workspace Crates

| Crate | Purpose |
| :--- | :--- |
| `wren-core` | `glam` math, `StableId`, seeded PRNG, core components, `ComponentRegistry` + JSON Schema |
| `wren-sim` | `hecs` + `StableId` 2-way map, fixed-step `World`, `WorldSnapshot`, `ReplayLog`, 2D/3D physics |
| `wren-scene` | JSON/RON scene & prefab loader, `ScenePatch` diffing, schema validator |
| `wren-render` | `wgpu` 2D & 3D renderer (headless offscreen PNG + `winit` window + debug overlays + CPU fallback) |
| `wren-hotreload` | Safe `cdylib` hot-reload (temp `.so` copy, Snapshot-on-Reload, structured `cargo` JSON diagnostics) |
| `wren-ai` | `ObservationEncoder`, `ActionSpace`, `AgentController`, `AssertionRunner` |
| `wren-mcp` | Stdio JSON-RPC 2.0 MCP Server (13 tools with token-efficient filtering) |
| `wren-cli` | `wren` CLI (`new` with 5 templates, `run`, `step`, `screenshot`, `test`, `schema`, `replay`, `mcp`) |
| `wren-engine` | Public meta-crate (`default` zero-GPU core; `render`, `hotreload`, `mcp`, `full` features) |
| `wren-wasm` | `wasm32-unknown-unknown` deterministic simulation bridge for browser workbenches |

## Quick Start

```bash
# Run full deterministic test suite
cargo test --workspace

# Scaffold a new game project (minimal | arena | survivor | dungeon | tower_defense)
cargo run -p wren-cli -- new my_game --template survivor

# Run automated headless agent verification on Starlight Relay
cargo run -p wren-cli -- test examples/demo_arena/scenes/arena.wren.json \
  --assertions examples/demo_arena/tests/invariants.json \
  --plugin-manifest examples/demo_arena/game_logic/Cargo.toml --bot

# Launch the stdio MCP server for Claude / Cursor / Antigravity
cargo run -p wren-cli -- mcp
```

## License

Dual-licensed under either:
- MIT License ([LICENSE-MIT](./LICENSE-MIT))
- Apache License, Version 2.0 ([LICENSE-APACHE](./LICENSE-APACHE))

at your option.
