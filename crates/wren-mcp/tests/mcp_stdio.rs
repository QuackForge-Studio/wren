use serde_json::{Value, json};
use std::io::Cursor;
use tempfile::TempDir;
use wren_mcp::{McpSession, serve_reader_writer};

#[test]
fn mcp_stdio_end_to_end_spawn_step_snapshot_capture_and_assert() {
    let temp = TempDir::new().unwrap();
    let png_path = temp.path().join("mcp_capture.png");
    let png3d_path = temp.path().join("mcp_capture_3d.png");

    let requests = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": { "name": "test-agent", "version": "0.1" } }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "scene_patch",
                "arguments": {
                    "patches": [
                        {
                            "op": "spawn",
                            "entity": {
                                "name": "player",
                                "transform": { "position": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0] },
                                "velocity": { "linear": [120.0, 0.0], "angular": 0.0 },
                                "collider": { "shape": { "kind": "circle", "radius": 14.0 } },
                                "sprite": { "color": [0.85, 0.28, 0.15, 1.0], "size": [28.0, 28.0], "shape": "diamond" },
                                "tag": { "tags": ["player"] },
                                "health": { "current": 100.0, "max": 100.0 }
                            }
                        }
                    ]
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "sim_snapshot", "arguments": { "name": "t0" } }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "sim_step", "arguments": { "ticks": 30 } }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "world_inspect", "arguments": { "name": "player", "mode": "compact" } }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "viewport_capture",
                "arguments": {
                    "width": 320,
                    "height": 200,
                    "debug_overlay": true,
                    "output_path": png_path.display().to_string()
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "assert_world",
                "arguments": {
                    "assertions": [
                        { "kind": "entity_exists", "name": "player" },
                        { "kind": "within_bounds", "name": "player", "bounds": [-200.0, -200.0, 200.0, 200.0] },
                        { "kind": "no_nan_transforms" }
                    ]
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": { "name": "sim_restore", "arguments": { "name": "t0" } }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "scene_patch",
                "arguments": {
                    "patches": [
                        {
                            "op": "spawn",
                            "entity": {
                                "name": "box3d",
                                "transform3d": { "position": [0.0, 0.3, 0.0], "rotation_euler": [0.2, 0.5, 0.0], "scale": [1.0, 1.0, 1.0] },
                                "mesh3d": { "primitive": "cube", "color": [0.9, 0.24, 0.11, 1.0] }
                            }
                        }
                    ]
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "viewport_capture",
                "arguments": {
                    "mode": "3d",
                    "width": 320,
                    "height": 200,
                    "output_path": png3d_path.display().to_string()
                }
            }
        }),
    ];

    let input_stream = requests
        .into_iter()
        .map(|r| serde_json::to_string(&r).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let mut out_buf = Vec::new();
    let mut session = McpSession::new();
    serve_reader_writer(&mut session, Cursor::new(input_stream.into_bytes()), &mut out_buf).unwrap();

    let output_str = String::from_utf8(out_buf).unwrap();
    let lines: Vec<Value> = output_str
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 11);

    // Check tools/list returned all expected tools
    let tools = lines[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "viewport_capture"));
    assert!(tools.iter().any(|t| t["name"] == "hot_reload"));

    // Check player moved 60.0 units in 30 ticks (120 * 30 / 60 = 60.0)
    let inspect_text = lines[5]["result"]["content"][0]["text"].as_str().unwrap();
    let inspect_json: Value = serde_json::from_str(inspect_text).unwrap();
    let px = inspect_json["entities"][0]["pos"][0].as_f64().unwrap();
    assert!((px - 60.0).abs() < 1e-2, "expected x=60.0, got {px}");

    // Check PNG file was written and starts with PNG signature
    let png_bytes = std::fs::read(&png_path).unwrap();
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

    // Check assert_world passed
    assert_eq!(lines[7]["result"]["isError"], false);

    // Check sim_restore reset tick back to 0
    let restore_text = lines[8]["result"]["content"][0]["text"].as_str().unwrap();
    let restore_json: Value = serde_json::from_str(restore_text).unwrap();
    assert_eq!(restore_json["tick"], 0);

    // Check 3D viewport capture wrote a valid PNG
    let png3d_bytes = std::fs::read(&png3d_path).unwrap();
    assert_eq!(&png3d_bytes[..8], b"\x89PNG\r\n\x1a\n");
}
