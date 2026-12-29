//! Synthetic GLB-to-renderer CPU skinning regression. No window, GPU or
//! external content required. Directly exercises the production palette and
//! deformation used for posed triangles, not animation clip metadata alone.
use glam::{Mat3, Vec3};
use rbx_dom_weak::types::Variant;
use rustudio_core::{asset_import, assets, doc, math::Xform, mesh};
use rustudio_render::skin;
use std::collections::BTreeMap;
const FIXTURE: &[u8] = include_bytes!("../../rustudio-core/tests/fixtures/rig54/Rig54.glb");
const STUDS_PER_METER: f32 = 1.0 / 0.28;

#[test]
fn rig54_actual_cpu_renderer_deforms_shared_skin_after_reopen() {
    let imported = asset_import::import_local_bytes(
        "Rig54.glb",
        FIXTURE,
        None,
        asset_import::TargetKind::Workspace,
    )
    .unwrap();
    let mut d = doc::Document::new_place();
    d.try_paste_dom(imported, d.workspace().unwrap(), "Synthetic skin");
    let parts = |d: &doc::Document| -> BTreeMap<String, (rbx_dom_weak::types::Ref, String)> {
        d.dom
            .descendants()
            .filter(|i| i.class == "MeshPart")
            .map(|i| {
                let r = i.referent();
                let uri = doc::content_string(d.prop(r, "MeshId"))
                    .or_else(|| doc::content_string(d.prop(r, "MeshContent")))
                    .unwrap();
                (i.name.clone(), (r, uri))
            })
            .collect()
    };
    let before = parts(&d);
    assert_eq!(before.len(), 2);
    let payloads: BTreeMap<_, _> = before
        .values()
        .map(|(_, uri)| (uri.clone(), assets::generated(uri).unwrap()))
        .collect();
    let saved = d.encode_all(false).unwrap();
    for uri in payloads.keys() {
        assets::unregister_generated(uri);
    }
    let mut d = doc::Document::from_place_bytes(&saved, "Synthetic skin".into()).unwrap();
    let parts = parts(&d);
    assert_eq!(parts.len(), 2);
    for (name, (_, uri)) in &parts {
        assert_eq!(uri, &before[name].1);
        assert_eq!(
            assets::generated(uri).unwrap().as_slice(),
            payloads[uri].as_slice()
        );
    }
    let bone = d
        .dom
        .descendants()
        .find(|i| i.class == "Bone" && i.name == "Joint27")
        .unwrap()
        .referent();
    let mut bases = Vec::new();
    for name in ["RigMesh_0", "RigMesh_1"] {
        let (part, uri) = &parts[name];
        let bytes = assets::generated(uri).unwrap();
        let b = skin::base(uri, &bytes).expect("actual renderer parses the v4 skin");
        assert_eq!(b.skin.bones.len(), 54);
        assert!(b.whole);
        assert!(
            skin::posed_triangles(&d, *part, uri).is_none(),
            "at rest renderer draws the shared untouched mesh"
        );
        bases.push((*part, uri.clone(), b));
    }
    let tr = Xform {
        pos: Vec3::new(0.0, 0.1 * STUDS_PER_METER, 0.0),
        rot: Mat3::IDENTITY,
    };
    d.dom
        .get_by_ref_mut(bone)
        .unwrap()
        .properties
        .insert("Transform".into(), Variant::CFrame(tr.to_cframe()));
    d.mark_prop(bone, rbx_dom_weak::ustr("Transform"));
    let mut counts = [0usize; 3];
    for (pi, (part, uri, b)) in bases.iter().enumerate() {
        let raw = mesh::parse(&assets::generated(uri).unwrap()).unwrap();
        let posed = skin::posed_triangles(&d, *part, uri)
            .expect("shared host Bone must deform both material primitives");
        assert_eq!(posed.len(), 26);
        let xf = doc::xform_of(&d, *part).unwrap();
        let scale = skin::scale_of(&d, *part, b);
        let unit_to_stud = b.extent * scale;
        for (c, p) in posed.iter().flatten().enumerate() {
            // Production posed_triangles is normalized mesh space. Convert
            // back exactly as the renderer does, using its actual scale.
            let world = xf.apply(*p * unit_to_stud);
            let rest = xf.apply((raw.positions[c] - b.center) * scale);
            let delta = (world - rest) / STUDS_PER_METER;
            let j = 1 + pi * 26 + c / 3;
            let k = c % 3;
            let expect = if j == 27 {
                counts[2] += 1;
                0.1
            } else if j == 26 && k == 2 {
                counts[1] += 1;
                0.05
            } else {
                counts[0] += 1;
                0.0
            };
            let tol = if expect == 0.05 {
                0.1 / 255.0 + 1e-5
            } else {
                1e-5
            };
            assert!(
                delta.x.abs() < 1e-5 && delta.z.abs() < 1e-5 && (delta.y - expect).abs() <= tol,
                "primitive {pi}, corner {c}: {delta:?} instead of {expect}"
            );
        }
    }
    assert_eq!(counts, [152, 1, 3]);
}
