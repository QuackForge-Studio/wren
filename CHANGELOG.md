# Changelog

All notable changes to **Wren** are documented in this file.

## [0.3.0] — 2026-12-14
### Added
- **3D Physics, Raycast3D & World-Space Text2D (`wren-core`, `wren-sim`, `wren-scene`):**
  - `ColliderShape3D` (`Aabb`, `Sphere`), `Collider3D`, `Velocity3D`, `Text2D`, plus `Mesh3D::mesh_asset` & `texture`.
  - Deterministic 3D integration, pairwise `Collider3D` solid impulse + trigger events (`Collision3D`, `TriggerOverlap3D`), and `raycast_3d`.
- **Multi-Texture Atlas, OBJ/glTF 3D Loader & Windowed Live Audio (`wren-render`):**
  - `TextureManager` deterministic shelf packer (`HeadlessRenderer::register_texture`, `load_texture_file`).
  - Pure-Rust `.obj` and `.gltf` 2.0 parsers (`MeshAssetStore`, `register_mesh_obj`, `register_mesh_gltf`, `load_mesh_file`) rendered on both `wgpu` 3D and CPU fallback.
  - `apply_text2d_overlays` for clean & debug frames; non-blocking `LiveAudioPlayer` wired into `run_windowed`.
- **MCP 3D Capture, Watch Mode & Studio Launcher (`wren-mcp`, `wren-cli`, `wren-studio`):**
  - `viewport_capture` extended with `mode: "2d" | "3d"` + `camera3d` (`eye`, `target`, `fov_y_deg`).
  - `wren run --watch` and `wren-studio --watch` auto-reload on file change; `wren studio` launcher subcommand.
- **Tiers 2, 3 & 4 Foundations (With Pending Cloud Infra Cleanly Gated):**
  - Tier 2 (`apps/wren-cloud-qa/src/saas.rs`): Hosted SaaS HTTP control plane (`--serve-saas`) returning `200 OK` on `/health` and `503 Service Unavailable` on hosted routes unless `WREN_CLOUD_INFRA_ENABLED=1`.
  - Tier 3 (`apps/wren-rl-cluster`): Local deterministic `WrenVecEnv` JSON-lines stdio runner + Python Gymnasium wrapper (`apps/wren-rl-cluster/python/wren_gym.py`); `--distributed` exits with code `2` and `unavailable` JSON.
  - Tier 4 (`apps/wren-ecosystem`): Local `ModuleManifest` schema validator + HTTP server gating Marketplace & Managed NPC Proxy routes with `503 Service Unavailable` unless `WREN_ECOSYSTEM_INFRA_ENABLED=1`.
- **Crates.io Release Prep & Website v0.3 (`website/`):**
  - Bumped all 9 publishable crates (`wren-core`..`wren-engine`) to `0.3.0` with full package metadata, `scripts/publish_crates.sh`, and `.github/workflows/release.yml`.
  - Upgraded `https://wren.quackforge.xyz` with `ViralDemoShowcase` (`wren_viral_demo_60s.mp4`), refreshed `wren_wasm.wasm`, and explicit tier availability badges.

## [0.2.0] — 2026-12-14
### Added
- **Engine v0.2 2D & 3D Primitives (`wren-core`, `wren-sim`, `wren-scene`, `wren-render`):**
  - `SpriteAnimation` (deterministic frame-by-frame UV stepping), `Tilemap2D` / `TileDef` (solid grid collision + tile rendering), `uv_rect` + texture atlas support (`HeadlessRenderer::set_texture_atlas` / `load_texture_atlas`).
  - `Collider2D` `mass`, `linear_damping`, `gravity_scale`, inverse-mass + Coulomb friction impulse resolution, and optional world `gravity_x` / `gravity_y`.
  - Pure-Rust deterministic WAV synthesis (`AudioEvent`, `AudioWaveform`, `synthesize_wav_pcm16`).
  - `Transform3D`, `Mesh3D` (`Cube`, `Sphere`, `Plane`, `Cylinder`), `Camera3D`, `shader3d.wgsl` (`wgpu` depth-buffered Blinn-Phong pipeline + pure-CPU z-buffered fallback).
- **Real Rust-to-WASM Simulation (`crates/wren-wasm` + `website/`):**
  - Compiled `wren-core`, `wren-sim`, `wren-scene`, and `wren-ai` to standalone `wasm32-unknown-unknown` (`website/public/wren_wasm.wasm`) with zero JS imports.
  - Upgraded the live Time-Travel Workbench on `https://wren.quackforge.xyz` to execute real Rust `ChaCha8Rng` ticks, full `WorldSnapshot` checkpointing, and `AssertionRunner` checks in browser.
- **Starter Templates & Public Meta-Crate:**
  - Expanded `wren new --template` to 5 verified templates: `minimal`, `arena`, `survivor`, `dungeon`, `tower_defense`.
  - Added `crates/wren-engine` public meta-crate (Zero-GPU default features + optional `render`, `hotreload`, `mcp`, `full`).
- **60-Second Viral Demo (`examples/viral_demo`):**
  - Generated `demos/wren_viral_demo_60s.mp4` (1280×720 @ 30fps H.264 + synthesized AAC audio) + 5 keyframe PNGs demonstrating schema load, 1,000-tick headless benchmark, visual bug detection, Rust Snapshot-on-Reload fix, and 2D/3D verification.
- **Tier 1 & Tier 2 Applications (`apps/`):**
  - `apps/wren-studio`: local Time-Travel Studio HTTP UI with tick scrubbing, clean/debug frames, pixel visual diffs, collision heatmaps, and live `ScenePatch` branching.
  - `apps/wren-cloud-qa`: parallel multi-seed headless QA farm with softlock detection, cross-seed collision heatmaps, regression comparison, and PR-ready Markdown/JSON reports.
- **OSS Infrastructure:**
  - Dual MIT / Apache-2.0 licenses, GitHub Actions CI + PR playtest QA workflows.

## [0.1.0] — 2026-12-14
- Initial release of all 8 core crates (`wren-core`, `wren-sim`, `wren-scene`, `wren-render`, `wren-hotreload`, `wren-ai`, `wren-mcp`, `wren-cli`), `examples/demo_arena` (*Starlight Relay*), and `https://wren.quackforge.xyz`.
