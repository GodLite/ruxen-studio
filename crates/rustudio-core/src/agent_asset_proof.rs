//! Read-only proof of a real native locally embedded mesh, from a newly opened place.
use crate::doc::{self, Document};
use rbx_dom_weak::{
    types::{CFrame, Ref, Variant, Vector3},
    ustr,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
pub fn apply_origin(d: &mut Document, roots: &[Ref], pos: [f32; 3]) -> Result<(), String> {
    if roots.len() != 1
        || !d
            .dom
            .get_by_ref(roots[0])
            .is_some_and(|x| x.class == "Model")
    {
        return Err("import-at requires one Model root".into());
    }
    let v = Vector3::new(pos[0], pos[1], pos[2]);
    let mut cf = CFrame::identity();
    cf.position = v;
    let mut edits = vec![(
        roots[0],
        ustr("WorldPivotData"),
        Variant::OptionalCFrame(Some(cf)),
    )];
    for i in d.dom.descendants_of(roots[0]) {
        if doc::is_a(i.class.as_str(), "BasePart") {
            let id = i.referent();
            let Some(Variant::CFrame(mut cf)) = d.prop(id, "CFrame") else {
                return Err("mesh missing CFrame".into());
            };
            cf.position = Vector3::new(
                cf.position.x + v.x,
                cf.position.y + v.y,
                cf.position.z + v.z,
            );
            edits.push((id, ustr("CFrame"), Variant::CFrame(cf)));
        }
    }
    d.set_props("Place imported model at explicit local origin", edits, None);
    Ok(())
}
pub fn evidence(d: &Document, name: &str) -> Result<Value, String> {
    let ws = d.workspace().ok_or("no workspace")?;
    let ws = d.dom.get_by_ref(ws).ok_or("no workspace")?;
    let mut ids = ws
        .children()
        .iter()
        .filter_map(|r| d.dom.get_by_ref(*r))
        .filter(|i| i.name == name);
    let root = ids.next().ok_or("missing imported model")?;
    if ids.next().is_some() || root.class != "Model" {
        return Err("ambiguous or wrong model".into());
    }
    let pivot = match d.prop(root.referent(), "WorldPivotData") {
        Some(Variant::OptionalCFrame(Some(cf))) => {
            Some([cf.position.x, cf.position.y, cf.position.z])
        }
        _ => None,
    };
    let mut parts = Vec::new();
    let mut payloads = BTreeMap::<String, Value>::new();
    let mut surfaces = Vec::new();
    for i in d.dom.descendants_of(root.referent()) {
        let id = i.referent();
        let keys = match i.class.as_str() {
            "MeshPart" => vec!["MeshId", "TextureID"],
            "SurfaceAppearance" => vec![
                "ColorMap",
                "NormalMap",
                "RoughnessMap",
                "MetalnessMap",
                "EmissiveMaskContent",
            ],
            _ => continue,
        };
        let mut links = BTreeMap::new();
        for k in keys {
            let Some(uri) = doc::content_string(d.prop(id, k)) else {
                continue;
            };
            let path = uri
                .strip_prefix("rbxtemp://rustudio/import/")
                .ok_or("external asset URI")?;
            let (digest, slot) = path.split_once('/').ok_or("invalid local URI")?;
            let bytes = crate::assets::generated(&uri).ok_or("payload absent after reopening")?;
            let actual = blake3::hash(&bytes).to_hex().to_string();
            if digest != actual {
                return Err("payload checksum mismatch".into());
            }
            if !payloads.contains_key(&uri) {
                let mut v = json!({"blake3":actual,"size":bytes.len(),"slot":slot});
                if slot.ends_with(".mesh") {
                    let mesh = crate::mesh::parse(&bytes)?;
                    v["triangles"] = json!(mesh.positions.len() / 3);
                    v["mesh_min"] = json!(mesh.min.to_array());
                    v["mesh_max"] = json!(mesh.max.to_array());
                    v["uvs"] = json!(mesh.uvs.len());
                }
                if slot.ends_with(".png") {
                    let img = image::load_from_memory(&bytes)
                        .map_err(|e| e.to_string())?
                        .to_rgba8();
                    v["pixels"] = json!([img.width(), img.height()]);
                    v["rgba8_blake3"] = json!(blake3::hash(img.as_raw()).to_hex().to_string());
                }
                payloads.insert(uri.clone(), v);
            }
            links.insert(k, uri);
        }
        if i.class == "MeshPart" {
            let Some(Variant::Vector3(s)) = d.prop(id, "Size") else {
                return Err("no native part Size".into());
            };
            let Some(Variant::CFrame(c)) = d.prop(id, "CFrame") else {
                return Err("no native part CFrame".into());
            };
            parts.push(json!({"name":i.name,"size":[s.x,s.y,s.z],"center":[c.position.x,c.position.y,c.position.z],"links":links}));
        } else {
            surfaces
                .push(json!({"parent":d.dom.get_by_ref(i.parent()).map(|x|&x.name),"links":links}));
        }
    }
    if parts.is_empty() {
        return Err("model has no mesh parts".into());
    }
    Ok(
        json!({"model":name,"pivot_studs":pivot,"mesh_parts":parts,"surfaces":surfaces,"payloads":payloads,"storage":"embedded; local RuStudio URI, not a Roblox asset id"}),
    )
}
