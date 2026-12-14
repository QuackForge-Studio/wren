use crate::render3d::Vertex3D;
use base64::Engine as _;
use glam::Vec3;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Registry storing parsed `.obj` and `.gltf` custom 3D meshes by asset name.
#[derive(Clone, Debug, Default)]
pub struct MeshAssetStore {
    meshes: BTreeMap<String, (Vec<Vertex3D>, Vec<u32>)>,
}

impl MeshAssetStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: impl Into<String>, verts: Vec<Vertex3D>, indices: Vec<u32>) {
        self.meshes.insert(name.into(), (verts, indices));
    }

    pub fn get(&self, name: &str) -> Option<&(Vec<Vertex3D>, Vec<u32>)> {
        self.meshes.get(name)
    }

    pub fn load_file(&mut self, name: impl Into<String>, path: &Path) -> Result<(), String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (verts, indices) = match ext.as_str() {
            "obj" => parse_obj_str(&raw)?,
            "gltf" => parse_gltf_str(&raw)?,
            other => return Err(format!("unsupported 3D mesh format '.{other}'")),
        };
        self.insert(name, verts, indices);
        Ok(())
    }
}

/// Parses Wavefront `.obj` geometry (`v`, `vn`, and triangular or n-gon `f` faces).
pub fn parse_obj_str(src: &str) -> Result<(Vec<Vertex3D>, Vec<u32>), String> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut verts: Vec<Vertex3D> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for line in src.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first().copied() {
            Some("v") if parts.len() >= 4 => {
                let x = parts[1].parse::<f32>().map_err(|e| e.to_string())?;
                let y = parts[2].parse::<f32>().map_err(|e| e.to_string())?;
                let z = parts[3].parse::<f32>().map_err(|e| e.to_string())?;
                positions.push([x, y, z]);
            }
            Some("vn") if parts.len() >= 4 => {
                let x = parts[1].parse::<f32>().map_err(|e| e.to_string())?;
                let y = parts[2].parse::<f32>().map_err(|e| e.to_string())?;
                let z = parts[3].parse::<f32>().map_err(|e| e.to_string())?;
                normals.push([x, y, z]);
            }
            Some("f") if parts.len() >= 4 => {
                let mut face_verts: Vec<([f32; 3], Option<[f32; 3]>)> = Vec::new();
                for token in &parts[1..] {
                    let mut segs = token.split('/');
                    let vi_raw = segs
                        .next()
                        .and_then(|s| s.parse::<isize>().ok())
                        .ok_or_else(|| format!("invalid obj face vertex '{token}'"))?;
                    let _ti = segs.next();
                    let ni_raw = segs.next().and_then(|s| s.parse::<isize>().ok());

                    let p_idx = resolve_obj_idx(vi_raw, positions.len())?;
                    let n_val = match ni_raw {
                        Some(ni) => Some(normals[resolve_obj_idx(ni, normals.len())?]),
                        None => None,
                    };
                    face_verts.push((positions[p_idx], n_val));
                }

                for i in 1..(face_verts.len() - 1) {
                    let (p0, n0) = face_verts[0];
                    let (p1, n1) = face_verts[i];
                    let (p2, n2) = face_verts[i + 1];
                    let flat_n = {
                        let e1 = Vec3::from_array(p1) - Vec3::from_array(p0);
                        let e2 = Vec3::from_array(p2) - Vec3::from_array(p0);
                        let c = e1.cross(e2).normalize_or_zero();
                        if c.length_squared() < 1e-6 {
                            [0.0, 1.0, 0.0]
                        } else {
                            c.to_array()
                        }
                    };
                    let base = verts.len() as u32;
                    verts.push(Vertex3D {
                        pos: p0,
                        normal: n0.unwrap_or(flat_n),
                    });
                    verts.push(Vertex3D {
                        pos: p1,
                        normal: n1.unwrap_or(flat_n),
                    });
                    verts.push(Vertex3D {
                        pos: p2,
                        normal: n2.unwrap_or(flat_n),
                    });
                    indices.extend_from_slice(&[base, base + 1, base + 2]);
                }
            }
            _ => {}
        }
    }

    if verts.is_empty() {
        return Err("obj contains no faces".to_string());
    }
    Ok((verts, indices))
}

fn resolve_obj_idx(raw: isize, len: usize) -> Result<usize, String> {
    let idx = if raw > 0 {
        (raw - 1) as usize
    } else if raw < 0 {
        let off = (-raw) as usize;
        len.checked_sub(off)
            .ok_or_else(|| "obj negative index out of bounds".to_string())?
    } else {
        return Err("obj index 0 is invalid".to_string());
    };
    if idx >= len {
        return Err(format!("obj index {idx} out of bounds ({len})"));
    }
    Ok(idx)
}

/// Parses a glTF 2.0 JSON document with embedded base64 buffer URI (`POSITION`, optional `NORMAL`, and `indices`).
pub fn parse_gltf_str(src: &str) -> Result<(Vec<Vertex3D>, Vec<u32>), String> {
    let doc: Value = serde_json::from_str(src).map_err(|e| e.to_string())?;
    let buffers = doc
        .get("buffers")
        .and_then(Value::as_array)
        .ok_or("gltf missing buffers")?;
    let mut decoded_buffers: Vec<Vec<u8>> = Vec::with_capacity(buffers.len());
    for buf in buffers {
        let uri = buf
            .get("uri")
            .and_then(Value::as_str)
            .ok_or("gltf buffer missing uri")?;
        let Some((_, b64)) = uri.split_once(";base64,") else {
            return Err("gltf only supports embedded data:;base64, buffer URIs".to_string());
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| e.to_string())?;
        decoded_buffers.push(bytes);
    }

    let accessors = doc
        .get("accessors")
        .and_then(Value::as_array)
        .ok_or("gltf missing accessors")?;
    let views = doc
        .get("bufferViews")
        .and_then(Value::as_array)
        .ok_or("gltf missing bufferViews")?;
    let prim = doc
        .get("meshes")
        .and_then(Value::as_array)
        .and_then(|m| m.first())
        .and_then(|m| m.get("primitives"))
        .and_then(Value::as_array)
        .and_then(|p| p.first())
        .ok_or("gltf missing meshes[0].primitives[0]")?;

    let pos_acc_idx = prim
        .get("attributes")
        .and_then(|a| a.get("POSITION"))
        .and_then(Value::as_u64)
        .ok_or("gltf primitive missing POSITION accessor")? as usize;
    let positions = read_vec3_accessor(pos_acc_idx, accessors, views, &decoded_buffers)?;

    let normals = if let Some(norm_idx) = prim
        .get("attributes")
        .and_then(|a| a.get("NORMAL"))
        .and_then(Value::as_u64)
    {
        read_vec3_accessor(norm_idx as usize, accessors, views, &decoded_buffers)?
    } else {
        vec![[0.0, 1.0, 0.0]; positions.len()]
    };

    let indices: Vec<u32> = if let Some(idx_acc) = prim.get("indices").and_then(Value::as_u64) {
        read_index_accessor(idx_acc as usize, accessors, views, &decoded_buffers)?
    } else {
        (0..positions.len() as u32).collect()
    };

    let verts = positions
        .into_iter()
        .zip(normals)
        .map(|(pos, normal)| Vertex3D { pos, normal })
        .collect();
    Ok((verts, indices))
}

fn accessor_slice<'a>(
    acc_idx: usize,
    accessors: &[Value],
    views: &[Value],
    buffers: &'a [Vec<u8>],
) -> Result<(&'a [u8], usize, u64, usize), String> {
    let acc = accessors.get(acc_idx).ok_or("gltf accessor out of range")?;
    let view_idx = acc
        .get("bufferView")
        .and_then(Value::as_u64)
        .ok_or("accessor missing bufferView")? as usize;
    let count = acc
        .get("count")
        .and_then(Value::as_u64)
        .ok_or("accessor missing count")? as usize;
    let component_type = acc
        .get("componentType")
        .and_then(Value::as_u64)
        .ok_or("accessor missing componentType")?;
    let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let view = views.get(view_idx).ok_or("gltf bufferView out of range")?;
    let buf_idx = view
        .get("buffer")
        .and_then(Value::as_u64)
        .ok_or("bufferView missing buffer")? as usize;
    let view_off = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = view.get("byteStride").and_then(Value::as_u64).unwrap_or(0) as usize;

    let buf = buffers.get(buf_idx).ok_or("gltf buffer out of range")?;
    let start = view_off + acc_off;
    if start > buf.len() {
        return Err("gltf accessor offset past buffer end".to_string());
    }
    Ok((&buf[start..], count, component_type, stride))
}

fn read_vec3_accessor(
    acc_idx: usize,
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 3]>, String> {
    let (slice, count, comp_type, stride) = accessor_slice(acc_idx, accessors, views, buffers)?;
    if comp_type != 5126 {
        return Err("gltf VEC3 accessor must be FLOAT (5126)".to_string());
    }
    let step = stride.max(12);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * step;
        if off + 12 > slice.len() {
            return Err("gltf VEC3 slice truncated".to_string());
        }
        let x = f32::from_le_bytes(slice[off..off + 4].try_into().unwrap());
        let y = f32::from_le_bytes(slice[off + 4..off + 8].try_into().unwrap());
        let z = f32::from_le_bytes(slice[off + 8..off + 12].try_into().unwrap());
        out.push([x, y, z]);
    }
    Ok(out)
}

fn read_index_accessor(
    acc_idx: usize,
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
) -> Result<Vec<u32>, String> {
    let (slice, count, comp_type, stride) = accessor_slice(acc_idx, accessors, views, buffers)?;
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5123 => {
            let step = stride.max(2);
            for i in 0..count {
                let off = i * step;
                if off + 2 > slice.len() {
                    return Err("gltf U16 index slice truncated".to_string());
                }
                out.push(u16::from_le_bytes(slice[off..off + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            let step = stride.max(4);
            for i in 0..count {
                let off = i * step;
                if off + 4 > slice.len() {
                    return Err("gltf U32 index slice truncated".to_string());
                }
                out.push(u32::from_le_bytes(slice[off..off + 4].try_into().unwrap()));
            }
        }
        other => return Err(format!("unsupported gltf index componentType {other}")),
    }
    Ok(out)
}
