//! Bounded native GLB/glTF skin binding. This is intentionally a first
//! supported subset: one shared skeleton, a conventional common bind shape,
//! four influences per vertex, and representable rigid bind frames.
//! Unsupported skin data is an error, never an unskinned fallback.
use super::{gltf_accessor_layout, gltf_node_matrix, GLTF_STUDS_PER_METER};
use crate::{fbx, math::Xform};
use glam::{Mat3, Mat4, Vec3};
use rbx_dom_weak::{
    types::{Ref, Variant},
    InstanceBuilder, WeakDom,
};
use serde_json::Value;
use std::collections::HashSet;

const MAX_NODES: usize = 65_535;
const MAX_DEPTH: usize = 256;
const MAX_BONES: usize = 1024;
pub(super) const MAX_CORNERS: usize = 300_000;

fn bad<T>(s: &str) -> Result<T, String> {
    Err(format!("Unsupported glTF skin: {s}"))
}
fn idx(v: &Value) -> Option<usize> {
    usize::try_from(v.as_u64()?).ok()
}
fn affine(m: Mat4) -> bool {
    m.is_finite()
        && m.x_axis.w.abs() <= 1e-6
        && m.y_axis.w.abs() <= 1e-6
        && m.z_axis.w.abs() <= 1e-6
        && (m.w_axis.w - 1.0).abs() <= 1e-6
        && m.determinant().abs() > 1e-12
}
fn strict_matrix(node: &Value) -> Result<Mat4, String> {
    if node.get("matrix").is_some()
        && ["translation", "rotation", "scale"]
            .iter()
            .any(|k| node.get(k).is_some())
    {
        return bad("node defines both matrix and TRS");
    }
    for (name, len) in [
        ("matrix", 16),
        ("translation", 3),
        ("rotation", 4),
        ("scale", 3),
    ] {
        if let Some(value) = node.get(name) {
            let a = value
                .as_array()
                .ok_or_else(|| format!("Unsupported glTF skin: invalid {name} array"))?;
            if a.len() != len
                || a.iter()
                    .any(|v| !v.as_f64().is_some_and(|x| (x as f32).is_finite()))
            {
                return bad("invalid node transform values");
            }
            if name == "rotation" {
                let norm: f64 = a.iter().map(|x| x.as_f64().unwrap().powi(2)).sum();
                if (norm - 1.0).abs() > 1e-3 {
                    return bad("invalid joint quaternion");
                }
            }
        }
    }
    let m = gltf_node_matrix(node);
    if !affine(m) {
        return bad("singular or non-affine node transform");
    }
    Ok(m)
}
fn close_matrix(a: Mat4, b: Mat4) -> bool {
    a.to_cols_array()
        .into_iter()
        .zip(b.to_cols_array())
        .all(|(x, y)| (x - y).abs() <= 1e-4 * (1.0 + x.abs().max(y.abs())))
}
fn rigid_rotation(m: Mat4) -> Result<Mat3, String> {
    let a = m.x_axis.truncate();
    let b = m.y_axis.truncate();
    let c = m.z_axis.truncate();
    let (x, y, z) = (a.length(), b.length(), c.length());
    if x < 1e-6 || y < 1e-6 || z < 1e-6 || (x - y).abs().max((x - z).abs()) > 1e-4 * x.max(y).max(z)
    {
        return bad("joint bind scale is non-uniform or singular");
    }
    let r = Mat3::from_cols(a / x, b / y, c / z);
    if !r.is_finite()
        || (r.determinant() - 1.0).abs() > 1e-4
        || r.x_axis
            .dot(r.y_axis)
            .abs()
            .max(r.x_axis.dot(r.z_axis).abs())
            .max(r.y_axis.dot(r.z_axis).abs())
            > 1e-4
    {
        return bad("joint bind frame is sheared or mirrored");
    }
    Ok(r)
}

/// The exact single shared skin, remapped into parent-before-child order.
pub(super) struct Binding {
    pub skin_index: usize,
    pub geometry_transform: Mat4,
    pub bones: Vec<fbx::MeshSkinBone>,
    remap: Vec<u16>,
}
impl Binding {
    pub fn build(
        json: &Value,
        nodes: &[Value],
        roots: &mut Vec<usize>,
        buffers: &[Vec<u8>],
        views: &[Value],
        accessors: &[Value],
    ) -> Result<Option<Self>, String> {
        if !nodes.iter().any(|n| n.get("skin").is_some()) {
            return Ok(None);
        }
        if nodes.len() > MAX_NODES {
            return bad("node count exceeds bound");
        }
        let mut parents = vec![None; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            if let Some(children) = node.get("children") {
                let children = children
                    .as_array()
                    .ok_or("Unsupported glTF skin: invalid children array")?;
                for child in children {
                    let c = idx(child)
                        .filter(|c| *c < nodes.len())
                        .ok_or("Unsupported glTF skin: node index out of bounds")?;
                    if c == i || parents[c].replace(i).is_some() {
                        return bad("invalid or multiply-parented node hierarchy");
                    }
                }
            }
        }
        // Validate even unselected node parent chains before the existing clip
        // parser walks target ancestors; a malformed cyclic graph must not loop.
        for start in 0..nodes.len() {
            let mut cur = Some(start);
            let mut n = 0;
            while let Some(i) = cur {
                n += 1;
                if n > MAX_DEPTH + 1 {
                    return bad("cyclic or excessive node ancestry");
                }
                cur = parents[i];
            }
        }
        // Static import historically traverses all nodes when no scene is
        // specified. Skins need a unique world frame; infer true roots instead.
        if json.get("scenes").is_none() {
            *roots = parents
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.is_none().then_some(i))
                .collect();
        }
        let mut world = vec![None; nodes.len()];
        let mut depth = vec![0usize; nodes.len()];
        let mut stack = Vec::new();
        for &r in roots.iter().rev() {
            if r >= nodes.len() || parents[r].is_some() {
                return bad("invalid scene root");
            }
            stack.push((r, Mat4::IDENTITY, 0usize));
        }
        let mut used_skin = None;
        while let Some((i, parent, d)) = stack.pop() {
            if d > MAX_DEPTH || world[i].is_some() {
                return bad("cycle, duplicate root or excessive hierarchy depth");
            }
            let n = &nodes[i];
            let m = parent * strict_matrix(n)?;
            if !affine(m) {
                return bad("invalid world transform");
            }
            world[i] = Some(m);
            depth[i] = d;
            if let Some(skin) = n.get("skin") {
                let skin = idx(skin).ok_or("Unsupported glTF skin: invalid skin index")?;
                if n.get("mesh").and_then(idx).is_none() {
                    return bad("skin node has no mesh");
                }
                if n.get("weights").is_some() {
                    return bad("morph target weights on a skin node are not yet supported");
                }
                if used_skin.is_some_and(|s| s != skin) {
                    return bad("multiple different skeletons are not yet supported");
                }
                used_skin = Some(skin);
            }
            if let Some(children) = n.get("children").and_then(Value::as_array) {
                for c in children.iter().rev() {
                    stack.push((idx(c).unwrap(), m, d + 1));
                }
            }
        }
        let Some(skin_index) = used_skin else {
            // Refuse a nonselected cyclic skeleton when the file has no scene
            // roots, rather than letting an invalid graph fall into a static import.
            if json.get("scenes").is_none()
                && nodes
                    .iter()
                    .enumerate()
                    .any(|(i, n)| n.get("skin").is_some() && world[i].is_none())
            {
                return bad("skin graph has no valid root");
            }
            return Ok(None);
        };
        let skin = json
            .get("skins")
            .and_then(Value::as_array)
            .and_then(|v| v.get(skin_index))
            .ok_or("Unsupported glTF skin: missing skin definition")?;
        let joints = skin
            .get("joints")
            .and_then(Value::as_array)
            .ok_or("Unsupported glTF skin: missing joints")?;
        if joints.is_empty() || joints.len() > MAX_BONES {
            return bad("joint count outside supported bounds");
        }
        let mut joint_ids = Vec::with_capacity(joints.len());
        let mut node_slot = vec![None; nodes.len()];
        for j in joints {
            let node = idx(j)
                .filter(|i| *i < nodes.len() && world[*i].is_some())
                .ok_or("Unsupported glTF skin: joint not in selected scene")?;
            if node_slot[node].replace(joint_ids.len()).is_some() {
                return bad("duplicate joint index");
            }
            joint_ids.push(node);
        }
        let ancestor = |root: usize, j: usize| {
            let mut cur = Some(j);
            while let Some(i) = cur {
                if i == root {
                    return true;
                }
                cur = parents[i];
            }
            false
        };
        if let Some(root) = skin.get("skeleton") {
            let root = idx(root)
                .filter(|i| *i < nodes.len() && world[*i].is_some())
                .ok_or("Unsupported glTF skin: skeleton root not in selected scene")?;
            if !joint_ids.iter().all(|&j| ancestor(root, j)) {
                return bad("skeleton root is not an ancestor of every joint");
            }
        } else {
            let mut cur = Some(joint_ids[0]);
            let mut common = false;
            while let Some(root) = cur {
                if joint_ids.iter().all(|&j| ancestor(root, j)) {
                    common = true;
                    break;
                }
                cur = parents[root];
            }
            if !common {
                return bad("joints have no shared scene ancestor");
            }
        }
        let mut ibm = vec![Mat4::IDENTITY; joints.len()];
        if let Some(accessor) = skin.get("inverseBindMatrices") {
            let a = idx(accessor).ok_or("Unsupported glTF skin: invalid inverse-bind accessor")?;
            let layout = layout(buffers, views, accessors, a, "MAT4", 64, 4, 5126, false)?;
            if layout.count < joints.len() || layout.count > MAX_BONES {
                return bad("inverse-bind matrix count mismatch");
            }
            for (i, out) in ibm.iter_mut().enumerate() {
                let row = layout.row(i);
                let mut values = [0.0; 16];
                for (k, v) in values.iter_mut().enumerate() {
                    *v = f32::from_le_bytes(row[k * 4..k * 4 + 4].try_into().unwrap());
                }
                *out = Mat4::from_cols_array(&values);
                if !affine(*out) {
                    return bad("non-affine or singular inverse-bind matrix");
                }
            }
        }
        // glTF skin equations are in source world coordinates. Mesh-node
        // transforms are NOT applied. The simple bind subset requires a
        // common bind shape J_rest * I_j; this lets the existing rigid mesh
        // palette represent the glTF deformation without baking a fake pose.
        let bind = world[joint_ids[0]].unwrap() * ibm[0];
        if !affine(bind) {
            return bad("invalid common bind shape");
        }
        for (j, &node) in joint_ids.iter().enumerate() {
            let frame = world[node].unwrap() * ibm[j];
            if !affine(frame) || !close_matrix(frame, bind) {
                return bad("joint/default pose does not share a common bind shape");
            }
        }
        let mut order: Vec<_> = (0..joint_ids.len()).collect();
        order.sort_by_key(|&slot| (depth[joint_ids[slot]], slot));
        let mut remap = vec![0u16; joint_ids.len()];
        for (i, &slot) in order.iter().enumerate() {
            remap[slot] = i as u16;
        }
        let mut names = HashSet::new();
        let mut bones = Vec::with_capacity(joints.len());
        for (i, &slot) in order.iter().enumerate() {
            let node = joint_ids[slot];
            let m = world[node].unwrap();
            let name = nodes[node]
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Bone_{node}"));
            if name.len() > 256 || name.chars().any(char::is_control) || !names.insert(name.clone())
            {
                return bad("ambiguous or invalid joint name");
            }
            let mut cur = parents[node];
            let mut parent = None;
            while let Some(p) = cur {
                if let Some(old_slot) = node_slot[p] {
                    parent = Some(remap[old_slot] as usize);
                    break;
                }
                cur = parents[p];
            }
            if parent.is_some_and(|p| p >= i) {
                return bad("invalid joint parent ordering");
            }
            let pos = m.w_axis.truncate() * GLTF_STUDS_PER_METER;
            if !pos.is_finite() {
                return bad("nonfinite converted joint position");
            }
            bones.push(fbx::MeshSkinBone {
                name,
                parent,
                pos,
                rot: rigid_rotation(m)?,
            });
        }
        let geometry_transform = Mat4::from_scale(Vec3::splat(GLTF_STUDS_PER_METER)) * bind;
        if !affine(geometry_transform) {
            return bad("invalid converted bind shape");
        }
        Ok(Some(Self {
            skin_index,
            geometry_transform,
            bones,
            remap,
        }))
    }
    /// Preflight source geometry before any accessor allocation or corner
    /// expansion. Static imports keep their previous compatibility behavior.
    pub fn validate_primitive(
        &self,
        prim: &Value,
        attrs: &serde_json::Map<String, Value>,
        buffers: &[Vec<u8>],
        views: &[Value],
        accessors: &[Value],
    ) -> Result<(), String> {
        if prim.get("mode").is_some_and(|m| m.as_u64() != Some(4)) || prim.get("targets").is_some()
        {
            return bad("only triangle primitives without morph targets are supported");
        }
        let pos = attrs
            .get("POSITION")
            .and_then(idx)
            .ok_or("Unsupported glTF skin: missing POSITION accessor")?;
        let p = layout(buffers, views, accessors, pos, "VEC3", 12, 4, 5126, false)?;
        if let Some(normal) = attrs.get("NORMAL") {
            let normal = idx(normal).ok_or("Unsupported glTF skin: invalid NORMAL accessor")?;
            if layout(
                buffers, views, accessors, normal, "VEC3", 12, 4, 5126, false,
            )?
            .count
                != p.count
            {
                return bad("normal count does not match positions");
            }
        }
        if let Some(uv) = attrs.get("TEXCOORD_0") {
            let uv = idx(uv).ok_or("Unsupported glTF skin: invalid UV accessor")?;
            let ct = accessors
                .get(uv)
                .and_then(|a| a.get("componentType"))
                .and_then(Value::as_u64)
                .ok_or("Unsupported glTF skin: invalid UV type")?;
            let size = match ct {
                5121 => 1,
                5123 => 2,
                5126 => 4,
                _ => return bad("unsupported UV type"),
            };
            if layout(
                buffers,
                views,
                accessors,
                uv,
                "VEC2",
                2 * size,
                size,
                ct,
                ct != 5126,
            )?
            .count
                != p.count
            {
                return bad("UV count does not match positions");
            }
        }
        let count = if let Some(indices) = prim.get("indices") {
            let i = idx(indices).ok_or("Unsupported glTF skin: invalid index accessor")?;
            let ct = accessors
                .get(i)
                .and_then(|a| a.get("componentType"))
                .and_then(Value::as_u64)
                .ok_or("Unsupported glTF skin: invalid index type")?;
            let size = match ct {
                5121 => 1,
                5123 => 2,
                5125 => 4,
                _ => return bad("unsupported triangle index format"),
            };
            layout(
                buffers, views, accessors, i, "SCALAR", size, size, ct, false,
            )?
            .count
        } else {
            p.count
        };
        if count < 3 || count % 3 != 0 || count > MAX_CORNERS {
            return bad("invalid or oversized triangle index count");
        }
        Ok(())
    }
    pub fn vertex_weights(
        &self,
        attrs: &serde_json::Map<String, Value>,
        vertices: usize,
        buffers: &[Vec<u8>],
        views: &[Value],
        accessors: &[Value],
    ) -> Result<Vec<([u16; 4], [u8; 4])>, String> {
        if vertices == 0 || vertices > MAX_CORNERS {
            return bad("skinned vertex count exceeds bound");
        }
        if attrs.keys().any(|k| {
            (k.starts_with("JOINTS_") && k != "JOINTS_0")
                || (k.starts_with("WEIGHTS_") && k != "WEIGHTS_0")
        }) {
            return bad("more than one joint/weight set is not yet supported");
        }
        let ji = attrs
            .get("JOINTS_0")
            .and_then(idx)
            .ok_or("Unsupported glTF skin: missing JOINTS_0")?;
        let wi = attrs
            .get("WEIGHTS_0")
            .and_then(idx)
            .ok_or("Unsupported glTF skin: missing WEIGHTS_0")?;
        let jt = accessors
            .get(ji)
            .and_then(|a| a.get("componentType"))
            .and_then(Value::as_u64)
            .ok_or("Unsupported glTF skin: invalid joint accessor")?;
        let wt = accessors
            .get(wi)
            .and_then(|a| a.get("componentType"))
            .and_then(Value::as_u64)
            .ok_or("Unsupported glTF skin: invalid weight accessor")?;
        let js = match jt {
            5121 => 1,
            5123 => 2,
            _ => return bad("unsupported JOINTS_0 component type"),
        };
        let ws = match wt {
            5121 => 1,
            5123 => 2,
            5126 => 4,
            _ => return bad("unsupported WEIGHTS_0 component type"),
        };
        let j = layout(buffers, views, accessors, ji, "VEC4", 4 * js, js, jt, false)?;
        let w = layout(
            buffers,
            views,
            accessors,
            wi,
            "VEC4",
            4 * ws,
            ws,
            wt,
            wt != 5126,
        )?;
        if j.count != vertices || w.count != vertices {
            return bad("joint/weight count does not match positions");
        }
        let mut out = Vec::with_capacity(vertices);
        for i in 0..vertices {
            let jr = j.row(i);
            let wr = w.row(i);
            let mut inf = [(0u16, 0f64); 4];
            let mut raw_sum = 0u32;
            for k in 0..4 {
                let ji = if jt == 5121 {
                    jr[k] as usize
                } else {
                    u16::from_le_bytes(jr[2 * k..2 * k + 2].try_into().unwrap()) as usize
                };
                let remapped = *self
                    .remap
                    .get(ji)
                    .ok_or("Unsupported glTF skin: vertex joint index out of range")?;
                let weight = match wt {
                    5121 => {
                        let x = wr[k] as u32;
                        raw_sum += x;
                        x as f64 / 255.0
                    }
                    5123 => {
                        let x = u16::from_le_bytes(wr[2 * k..2 * k + 2].try_into().unwrap()) as u32;
                        raw_sum += x;
                        x as f64 / 65535.0
                    }
                    _ => f32::from_le_bytes(wr[4 * k..4 * k + 4].try_into().unwrap()) as f64,
                };
                if !weight.is_finite() || weight < 0.0 || weight > 1.0 {
                    return bad("nonfinite or out-of-range skin weight");
                }
                if weight > 0.0 && inf[..k].iter().any(|&(b, w)| b == remapped && w > 0.0) {
                    return bad("duplicate nonzero joint influence");
                }
                inf[k] = (remapped, weight);
            }
            let sum: f64 = inf.iter().map(|&(_, w)| w).sum();
            if (wt == 5121 && raw_sum != 255)
                || (wt == 5123 && raw_sum != 65535)
                || (sum - 1.0).abs() > 1e-3
            {
                return bad("weights are not normalized");
            }
            let q = fbx::quantize_weights(&inf);
            if q.1.iter().map(|&w| w as u16).sum::<u16>() != 255 {
                return bad("weight quantization failed");
            }
            out.push(q);
        }
        Ok(out)
    }
    pub fn empty_skin(&self) -> fbx::MeshSkin {
        fbx::MeshSkin {
            bones: self.bones.clone(),
            corner_bones: Vec::new(),
            corner_weights: Vec::new(),
        }
    }
}
struct Layout<'a> {
    data: &'a [u8],
    count: usize,
    stride: usize,
    elem: usize,
}
impl Layout<'_> {
    fn row(&self, i: usize) -> &[u8] {
        let o = i * self.stride;
        &self.data[o..o + self.elem]
    }
}
fn layout<'a>(
    buffers: &'a [Vec<u8>],
    views: &[Value],
    accessors: &[Value],
    i: usize,
    ty: &str,
    elem: usize,
    component_bytes: usize,
    component_type: u64,
    normalized: bool,
) -> Result<Layout<'a>, String> {
    let a = accessors
        .get(i)
        .ok_or("Unsupported glTF skin: accessor missing")?;
    if a.get("type").and_then(Value::as_str) != Some(ty)
        || a.get("componentType").and_then(Value::as_u64) != Some(component_type)
        || a.get("normalized").is_some_and(|n| !n.is_boolean())
        || a.get("normalized")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            != normalized
        || a.get("sparse").is_some()
    {
        return bad("unsupported accessor shape, normalization or sparse data");
    }
    let v = a
        .get("bufferView")
        .and_then(idx)
        .and_then(|i| views.get(i))
        .ok_or("Unsupported glTF skin: missing buffer view")?;
    if a.get("byteOffset").is_some_and(|v| idx(v).is_none())
        || v.get("byteOffset").is_some_and(|v| idx(v).is_none())
        || v.get("buffer").and_then(idx).is_none()
        || v.get("byteLength").and_then(idx).is_none()
    {
        return bad("invalid accessor offset or buffer view");
    }
    let off = a.get("byteOffset").and_then(idx).unwrap_or(0);
    let voff = v.get("byteOffset").and_then(idx).unwrap_or(0);
    if off % component_bytes != 0
        || off
            .checked_add(voff)
            .is_none_or(|o| o % component_bytes != 0)
    {
        return bad("misaligned accessor");
    }
    if a.get("count")
        .and_then(idx)
        .is_none_or(|c| c == 0 || c > MAX_CORNERS)
    {
        return bad("accessor count outside supported bounds");
    }
    if let Some(stride) = v.get("byteStride") {
        let stride = idx(stride).ok_or("Unsupported glTF skin: invalid byte stride")?;
        if stride < elem || stride % component_bytes != 0 {
            return bad("invalid accessor stride");
        }
    }
    let (data, count, stride, ct) = gltf_accessor_layout(buffers, views, accessors, i, elem)
        .ok_or("Unsupported glTF skin: accessor exceeds buffer bounds")?;
    if ct != component_type || stride % component_bytes != 0 {
        return bad("invalid accessor component layout");
    }
    Ok(Layout {
        data,
        count,
        stride,
        elem,
    })
}

/// One shared skeleton on the first skin part; sibling mesh primitives are
/// joined exactly once. Preserve all authored joints (including weightless
/// root/leaf); this is an intentional rig-preservation import mode.
pub(super) fn attach(
    dom: &mut WeakDom,
    bones: &[fbx::MeshSkinBone],
    parts: &[(Ref, Vec3)],
) -> Result<(), String> {
    let &(host, centre) = parts
        .first()
        .ok_or("Unsupported glTF skin: no skinned MeshPart")?;
    let mut made = Vec::with_capacity(bones.len());
    for (i, b) in bones.iter().enumerate() {
        let (parent, frame) = match b.parent {
            Some(p) if p < i => (
                made[p],
                Xform {
                    pos: bones[p].pos,
                    rot: bones[p].rot,
                },
            ),
            Some(_) => return bad("invalid bone hierarchy"),
            None => (
                host,
                Xform {
                    pos: centre,
                    rot: Mat3::IDENTITY,
                },
            ),
        };
        let inv = frame.rot.transpose();
        let local = Xform {
            pos: inv * (b.pos - frame.pos),
            rot: inv * b.rot,
        };
        let r = dom.insert(
            parent,
            InstanceBuilder::new("Bone")
                .with_name(b.name.clone())
                .with_property("CFrame", Variant::CFrame(local.to_cframe())),
        );
        made.push(r);
    }
    for &(part, _) in parts.iter().skip(1) {
        dom.insert(
            part,
            InstanceBuilder::new("WeldConstraint")
                .with_name("WeldConstraint")
                .with_property("Part0", Variant::Ref(host))
                .with_property("Part1", Variant::Ref(part))
                .with_property("Enabled", Variant::Bool(true)),
        );
    }
    Ok(())
}
