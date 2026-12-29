//! Independent authored synthetic skin fixture, no private project, runtime
//! network, account or real Studio dependency. Tests actual importer, v4
//! encoder, parser, saved payload and Bone world transforms. The weighted
//! matrix oracle is not a GPU/renderer playback test.
use super::*;
use crate::attachment;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
const RIG54: &[u8] = include_bytes!("../tests/fixtures/rig54/Rig54.glb");
const EXPECTED_SHA: &str = "836b4a1e7a91e0ebe3fa6dce526908061e20c91bc87fa70d665fb593fce30dba";
fn imported(bytes: &[u8]) -> Result<WeakDom, String> {
    import_local_bytes("Rig54.glb", bytes, None, TargetKind::Workspace)
}
fn glb_modified(f: impl FnOnce(&mut serde_json::Value, &mut Vec<u8>)) -> Vec<u8> {
    let (mut json, bin) = parse_glb(RIG54).unwrap();
    let mut bin = bin.unwrap().to_vec();
    f(&mut json, &mut bin);
    json["buffers"][0]["byteLength"] = serde_json::json!(bin.len());
    let mut j = serde_json::to_vec(&json).unwrap();
    while j.len() % 4 != 0 {
        j.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((28 + j.len() + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(j.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&j);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}
fn mesh_uris(dom: &WeakDom) -> BTreeMap<String, String> {
    dom.descendants()
        .filter(|i| i.class == "MeshPart")
        .map(|i| {
            (
                i.name.clone(),
                doc::content_string(i.properties.get(&"MeshId".into()).cloned())
                    .or_else(|| {
                        doc::content_string(i.properties.get(&"MeshContent".into()).cloned())
                    })
                    .unwrap_or_else(|| panic!("missing mesh content on {}", i.name)),
            )
        })
        .collect()
}
fn assert_rig_dom(dom: &WeakDom) {
    let bones: Vec<_> = dom.descendants().filter(|i| i.class == "Bone").collect();
    assert_eq!(bones.len(), 54);
    let names: HashSet<_> = bones.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names.len(), 54);
    assert!(names.contains("Root") && names.contains("ZeroLeaf") && names.contains("Joint27"));
    let root = bones.iter().find(|b| b.name == "Root").unwrap();
    let host = dom.get_by_ref(root.parent()).unwrap();
    assert_eq!(host.class, "MeshPart");
    for b in bones.iter().filter(|b| b.name != "Root") {
        assert_eq!(b.parent(), root.referent());
    }
    let parts: Vec<_> = dom
        .descendants()
        .filter(|i| i.class == "MeshPart")
        .collect();
    assert_eq!(parts.len(), 2);
    let wrapper = dom.get_by_ref(parts[0].parent()).unwrap();
    assert_eq!(wrapper.class, "Model");
    assert_eq!(wrapper.name, "RigMesh_Node");
    assert_eq!(parts[1].parent(), wrapper.referent());
    let other = parts
        .iter()
        .find(|p| p.referent() != host.referent())
        .unwrap();
    let welds: Vec<_> = dom
        .descendants()
        .filter(|i| i.class == "WeldConstraint")
        .collect();
    assert_eq!(welds.len(), 1);
    assert_eq!(
        welds[0].properties.get(&"Part0".into()),
        Some(&Variant::Ref(host.referent()))
    );
    assert_eq!(
        welds[0].properties.get(&"Part1".into()),
        Some(&Variant::Ref(other.referent()))
    );
    let clips: Vec<_> = dom
        .descendants()
        .filter(|i| i.class == "KeyframeSequence")
        .collect();
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].name, "Joint27_Up");
    assert_eq!(
        dom.descendants().filter(|i| i.class == "Keyframe").count(),
        2
    );
    assert!(dom
        .descendants()
        .any(|i| i.class == "Pose" && i.name == "Joint27"));
}
#[test]
fn rig54_import_save_reopen_rest_and_weighted_pose_oracle() {
    assert_eq!(format!("{:x}", Sha256::digest(RIG54)), EXPECTED_SHA);
    let dom = imported(RIG54).unwrap();
    assert_rig_dom(&dom);
    let uris = mesh_uris(&dom);
    let payloads: BTreeMap<_, _> = uris
        .values()
        .map(|u| (u.clone(), assets::generated(u).unwrap()))
        .collect();
    let mut d = doc::Document::new_place();
    d.try_paste_dom(dom, d.workspace().unwrap(), "Synthetic skin");
    let saved = d.encode_all(false).unwrap();
    for uri in payloads.keys() {
        assets::unregister_generated(uri);
    }
    let mut d = doc::Document::from_place_bytes(&saved, "Synthetic skin".into()).unwrap();
    assert_rig_dom(&d.dom);
    assert_eq!(mesh_uris(&d.dom), uris);
    for (uri, bytes) in &payloads {
        assert_eq!(assets::generated(uri).unwrap().as_slice(), bytes.as_slice());
    }
    let bone_refs: BTreeMap<_, _> = d
        .dom
        .descendants()
        .filter(|i| i.class == "Bone")
        .map(|i| (i.name.clone(), i.referent()))
        .collect();
    let move_bone = bone_refs["Joint27"];
    let tr = crate::math::Xform {
        pos: Vec3::new(0.0, 0.1 * GLTF_STUDS_PER_METER, 0.0),
        rot: Mat3::IDENTITY,
    };
    d.dom
        .get_by_ref_mut(move_bone)
        .unwrap()
        .properties
        .insert("Transform".into(), Variant::CFrame(tr.to_cframe()));
    d.mark_prop(move_bone, rbx_dom_weak::ustr("Transform"));
    let mut counts = [0usize; 3];
    let mut corners = 0;
    for (part_index, name) in ["RigMesh_0", "RigMesh_1"].iter().enumerate() {
        let bytes = assets::generated(&uris[*name]).unwrap();
        assert!(bytes.starts_with(b"version 4.00\n"));
        let subsets = u16::from_le_bytes(bytes[33..35].try_into().unwrap());
        assert_eq!(subsets, if part_index == 0 { 2 } else { 1 });
        let parsed = mesh::parse(&bytes).unwrap();
        let skin = parsed.skin.unwrap();
        assert_eq!(skin.bones.len(), 54);
        assert_eq!(parsed.positions.len(), 78);
        assert_eq!(skin.corner_bones.len(), 78);
        assert!(skin
            .vertex_weights
            .iter()
            .all(|w| w.iter().map(|&x| x as u16).sum::<u16>() == 255));
        let mut used = HashSet::new();
        for (c, p) in parsed.positions.iter().enumerate() {
            // Independent generator oracle. The stored triangle order and
            // exact rest positions must agree with the original authored GLB.
            let joint = 1 + part_index * 26 + c / 3;
            let k = c % 3;
            let (dx, dz) = [(0.0, 0.0), (0.0, 0.1), (0.1, 0.0)][k];
            let expected = Vec3::new(
                ((joint - 1) % 13) as f32 * 0.25 + dx,
                0.0,
                ((joint - 1) / 13) as f32 * 0.25 + dz,
            ) * GLTF_STUDS_PER_METER;
            assert!((*p - expected).abs().max_element() < 1e-4);
            let mut moved = Vec3::ZERO;
            let mut has_joint = false;
            let mut has27 = false;
            for (&bi, &w) in skin.corner_bones[c].iter().zip(&skin.corner_weights[c]) {
                if w == 0.0 {
                    continue;
                }
                let b = &skin.bones[bi as usize];
                used.insert(b.name.clone());
                has_joint |= b.name == format!("Joint{joint:02}");
                has27 |= b.name == "Joint27";
                let r = bone_refs[&b.name];
                let rest = attachment::world(&d, r, false).unwrap();
                let current = attachment::world(&d, r, true).unwrap();
                assert!((rest.pos - b.pos).length() < 1e-4 && rest.rot.abs_diff_eq(b.rot, 1e-4));
                moved += current.apply(rest.to_local_point(*p)) * w;
            }
            assert!(has_joint);
            let delta = (moved - *p) / GLTF_STUDS_PER_METER;
            let expect = if joint == 27 {
                counts[2] += 1;
                0.1
            } else if joint == 26 && k == 2 {
                counts[1] += 1;
                assert!(has27);
                0.05
            } else {
                counts[0] += 1;
                assert!(!has27);
                0.0
            };
            let tol = if expect == 0.05 {
                0.1 / 255.0 + 1e-5
            } else {
                1e-5
            };
            assert!(
                delta.x.abs() < 1e-5 && delta.z.abs() < 1e-5 && (delta.y - expect).abs() <= tol,
                "corner {c} delta {delta:?} expected {expect}"
            );
            corners += 1;
        }
        assert_eq!(used.len(), if part_index == 0 { 27 } else { 26 });
        assert!(!used.contains("ZeroLeaf") && !used.contains("Root"));
    }
    assert_eq!(corners, 156);
    assert_eq!(counts, [152, 1, 3]);
}
#[test]
fn rig54_ignores_skinned_mesh_node_transform() {
    let baseline = imported(RIG54).unwrap();
    let changed = glb_modified(|j, _| {
        j["nodes"][54]["translation"] = serde_json::json!([13.0, -7.0, 4.0]);
        j["nodes"][54]["rotation"] =
            serde_json::json!([0.0, 0.7071067811865475, 0.0, 0.7071067811865475]);
    });
    let dom = imported(&changed).unwrap();
    assert_rig_dom(&dom);
    // Same exact content-addressed geometry/skin despite unrelated node placement.
    assert_eq!(mesh_uris(&baseline), mesh_uris(&dom));
}
#[test]
fn rig54_rejects_malformed_skin_and_unsupported_layout() {
    for case in 0..15 {
        let b = glb_modified(|j, bin| match case {
            0 => {
                j["skins"][0]["joints"][1] = serde_json::json!(0);
            }
            1 => {
                j["nodes"][27]["name"] = serde_json::json!("Joint26");
            }
            2 => {
                j["nodes"][27]["translation"][1] = serde_json::json!(0.1);
            }
            3 => {
                let a = j["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"]
                    .as_u64()
                    .unwrap() as usize;
                j["accessors"][a]["normalized"] = serde_json::json!(true);
            }
            4 => {
                let a = j["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"]
                    .as_u64()
                    .unwrap() as usize;
                let v = j["accessors"][a]["bufferView"].as_u64().unwrap() as usize;
                let off = j["bufferViews"][v]["byteOffset"].as_u64().unwrap() as usize;
                bin[off] = 255;
            }
            5 => {
                let a = j["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"]
                    .as_u64()
                    .unwrap() as usize;
                j["accessors"][a]["count"] = serde_json::json!(77);
            }
            6 => {
                let attr = j["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"].clone();
                j["meshes"][0]["primitives"][0]["attributes"]["JOINTS_1"] = attr;
            }
            7 => {
                j["nodes"][27]["children"] = serde_json::json!([0]);
            }
            8 => {
                let a = j["skins"][0]["inverseBindMatrices"].as_u64().unwrap() as usize;
                j["accessors"][a]["type"] = serde_json::json!("VEC4");
            }
            9 => {
                j["meshes"][0]["primitives"][0]["attributes"]
                    .as_object_mut()
                    .unwrap()
                    .remove("WEIGHTS_0");
            }
            10 => {
                let a = j["meshes"][0]["primitives"][0]["attributes"]["POSITION"]
                    .as_u64()
                    .unwrap() as usize;
                j["accessors"][a]["type"] = serde_json::json!("VEC4");
            }
            11 => {
                j["meshes"][0]["primitives"][0]["indices"] = serde_json::json!("not-an-index");
            }
            12 => {
                j["meshes"][0]["primitives"][0]["targets"] = serde_json::json!([{}]);
            }
            13 => {
                let a = j["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"]
                    .as_u64()
                    .unwrap() as usize;
                let v = j["accessors"][a]["bufferView"].as_u64().unwrap() as usize;
                let off = j["bufferViews"][v]["byteOffset"].as_u64().unwrap() as usize;
                bin[off..off + 4].copy_from_slice(&0.0f32.to_le_bytes());
            }
            14 => {
                j["nodes"][54]["weights"] = serde_json::json!([0.5]);
            }
            _ => unreachable!(),
        });
        let e = imported(&b).expect_err("must not produce an unskinned fallback");
        assert!(e.contains("skin"), "case {case}: {e}");
    }
}
#[test]
fn rig54_skin_preserves_pbr_payloads_and_primitives() {
    let png = |rgba| {
        let mut b = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(1, 1, image::Rgba(rgba)))
            .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png)
            .unwrap();
        b
    };
    let color = png([120, 40, 220, 255]);
    let normal = png([128, 128, 255, 255]);
    let mr = png([0, 72, 199, 255]);
    let b = glb_modified(|j, bin| {
        let mut images = Vec::new();
        let mut textures = Vec::new();
        for bytes in [&color, &normal, &mr] {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            let off = bin.len();
            bin.extend_from_slice(bytes);
            let views = j["bufferViews"].as_array_mut().unwrap();
            let v = views.len();
            views.push(serde_json::json!({"buffer":0,"byteOffset":off,"byteLength":bytes.len()}));
            let id = images.len();
            images.push(serde_json::json!({"bufferView":v,"mimeType":"image/png"}));
            textures.push(serde_json::json!({"source":id}));
        }
        j["images"] = serde_json::json!(images);
        j["textures"] = serde_json::json!(textures);
        j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] =
            serde_json::json!({"index":0});
        j["materials"][0]["pbrMetallicRoughness"]["metallicRoughnessTexture"] =
            serde_json::json!({"index":2});
        j["materials"][0]["normalTexture"] = serde_json::json!({"index":1});
    });
    let dom = imported(&b).unwrap();
    assert_rig_dom(&dom);
    let sa = dom
        .descendants()
        .find(|i| i.class == "SurfaceAppearance")
        .unwrap();
    assert_eq!(dom.get_by_ref(sa.parent()).unwrap().name, "RigMesh_0");
    let data = |name: &str| {
        let uri = doc::content_string(sa.properties.get(&name.into()).cloned()).unwrap();
        assets::generated(&uri).unwrap()
    };
    assert_eq!(data("ColorMapContent").as_slice(), color.as_slice());
    assert_eq!(data("NormalMapContent").as_slice(), normal.as_slice());
    assert_eq!(
        texture::decode(&data("RoughnessMapContent"))
            .unwrap()
            .pixels
            .as_slice(),
        [72, 72, 72, 255]
    );
    assert_eq!(
        texture::decode(&data("MetalnessMapContent"))
            .unwrap()
            .pixels
            .as_slice(),
        [199, 199, 199, 255]
    );
    let uri = mesh_uris(&dom);
    for u in uri.values() {
        assert!(mesh::parse(&assets::generated(u).unwrap())
            .unwrap()
            .skin
            .is_some());
    }
}
