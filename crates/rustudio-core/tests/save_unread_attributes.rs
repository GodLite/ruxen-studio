// Adapted from rustudio-org/rustudio commit
// 2a89a65be4fe9dfb088e814cdc43d0e26671c117 (GPL-3.0-only).
// Additional checks cover effective defaults, explicit style and repeated saves.
use rbx_dom_weak::types::{Attributes, BinaryString, Enum, Ref, Variant};
use rbx_dom_weak::{ustr, InstanceBuilder, WeakDom};
use rustudio_core::doc::{self, Document, LIGHTING_MIGRATED_ATTRIBUTE};

fn root_lighting(dom: &WeakDom) -> Ref {
    *dom.root()
        .children()
        .iter()
        .find(|r| dom.get_by_ref(**r).unwrap().class == "Lighting")
        .expect("Lighting")
}

fn stored(dom: &WeakDom, name: &str) -> Option<Variant> {
    dom.get_by_ref(root_lighting(dom))
        .unwrap()
        .properties
        .get(&ustr(name))
        .cloned()
}

fn opaque_attributes() -> BinaryString {
    // One "Mine" attribute whose unsupported value type is 0x7f.
    BinaryString::from(b"\x01\0\0\0\x04\0\0\0Mine\x7f\x01\x02\x03".to_vec())
}

fn fixture(
    attributes: Variant,
    tech: Option<u32>,
    style: Option<u32>,
    quality: Option<bool>,
) -> WeakDom {
    let mut lighting = InstanceBuilder::new("Lighting").with_property("Attributes", attributes);
    if let Some(t) = tech {
        lighting = lighting.with_property("Technology", Enum::from_u32(t));
    }
    if let Some(s) = style {
        lighting = lighting.with_property("LightingStyle", Enum::from_u32(s));
    }
    if let Some(q) = quality {
        lighting = lighting.with_property("PrioritizeLightingQuality", q);
    }
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    dom.insert(dom.root_ref(), lighting);
    dom
}

fn binary(dom: &WeakDom) -> Vec<u8> {
    let mut file = Vec::new();
    doc::binary_to_writer(&mut file, dom, dom.root().children()).unwrap();
    file
}

fn assert_opaque(dom: &WeakDom, bytes: &BinaryString) {
    // The byte representation itself must remain, so no migration marker
    // can replace or be inserted into an unreadable attribute stream.
    assert_eq!(
        stored(dom, "Attributes"),
        Some(Variant::BinaryString(bytes.clone()))
    );
}

#[test]
fn unread_lighting_attributes_survive_open_save_and_reopen() {
    let bytes = opaque_attributes();
    let source = binary(&fixture(bytes.clone().into(), None, None, None));
    let doc = Document::from_place_bytes(&source, "Fixture".into()).unwrap();
    assert_opaque(&doc.dom, &bytes);
    let output = doc.encode_all(false).unwrap();
    let decoded = Document::decode(&output).unwrap();
    assert_opaque(&decoded, &bytes);
    let reopened = Document::from_place_bytes(&output, "Reopen".into()).unwrap();
    assert_opaque(&reopened.dom, &bytes);
}

#[test]
fn unread_attributes_keep_effective_legacy_defaults_without_marker() {
    let bytes = opaque_attributes();
    // ShadowMap -> Soft lighting and prioritised quality when absent.
    let doc = Document::from_template_dom(
        fixture(bytes.clone().into(), Some(3), None, None),
        "Fixture".into(),
    );
    let l = root_lighting(&doc.dom);
    assert_opaque(&doc.dom, &bytes);
    assert_eq!(doc.prop(l, "LightingStyle"), Some(Enum::from_u32(1).into()));
    assert_eq!(
        doc.prop(l, "PrioritizeLightingQuality"),
        Some(Variant::Bool(true))
    );
}

#[test]
fn unread_attributes_do_not_overwrite_explicit_style_or_quality() {
    let bytes = opaque_attributes();
    // With no readable marker we cannot distinguish an old default from an
    // explicit user edit; do not overwrite explicitly stored settings.
    let doc = Document::from_template_dom(
        fixture(bytes.clone().into(), Some(3), Some(0), Some(false)),
        "Fixture".into(),
    );
    let l = root_lighting(&doc.dom);
    assert_opaque(&doc.dom, &bytes);
    assert_eq!(doc.prop(l, "LightingStyle"), Some(Enum::from_u32(0).into()));
    assert_eq!(
        doc.prop(l, "PrioritizeLightingQuality"),
        Some(Variant::Bool(false))
    );
}

fn assert_readable(dom: &WeakDom) {
    let Some(Variant::Attributes(a)) = stored(dom, "Attributes") else {
        panic!("Lighting must keep its readable attributes");
    };
    assert_eq!(a.get("Mine"), Some(&Variant::Bool(true)));
    assert_eq!(a.get("Note"), Some(&Variant::Bool(false)));
    assert_eq!(
        a.get(LIGHTING_MIGRATED_ATTRIBUTE),
        Some(&Variant::Bool(true))
    );
    assert_eq!(a.len(), 3);
}

#[test]
fn readable_attributes_and_migration_marker_survive_repeated_saves() {
    let mut a = Attributes::new();
    a.insert("Mine".into(), Variant::Bool(true));
    a.insert("Note".into(), Variant::Bool(false));
    let doc = Document::from_template_dom(fixture(a.into(), Some(3), None, None), "Fixture".into());
    assert_readable(&doc.dom);
    let first =
        Document::from_place_bytes(&doc.encode_all(false).unwrap(), "First".into()).unwrap();
    assert_readable(&first.dom);
    let second =
        Document::from_place_bytes(&first.encode_all(false).unwrap(), "Second".into()).unwrap();
    assert_readable(&second.dom);
    let l = root_lighting(&second.dom);
    assert_eq!(
        second.prop(l, "LightingStyle"),
        Some(Enum::from_u32(1).into())
    );
    assert_eq!(
        second.prop(l, "PrioritizeLightingQuality"),
        Some(Variant::Bool(true))
    );
}

#[test]
fn empty_binary_attributes_still_allow_normal_migration() {
    let doc = Document::from_template_dom(
        fixture(BinaryString::from(Vec::new()).into(), Some(3), None, None),
        "Fixture".into(),
    );
    let Some(Variant::Attributes(a)) = stored(&doc.dom, "Attributes") else {
        panic!("Empty attributes do not carry unread data");
    };
    assert_eq!(
        a.get(LIGHTING_MIGRATED_ATTRIBUTE),
        Some(&Variant::Bool(true))
    );
    assert_eq!(a.len(), 1);
}
