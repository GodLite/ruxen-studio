use rbx_dom_weak::{InstanceBuilder, WeakDom};
use rustudio_core::{agent_local::dispatch, doc};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "-- synthetic fixture only\nlocal n = 1\nreturn n\n";

struct Fixture {
    root: PathBuf,
    bytes: Vec<u8>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl Fixture {
    fn new(big: bool) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ruxen-native-read-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("places")).unwrap();
        let mut d = WeakDom::new(InstanceBuilder::new("DataModel"));
        let ws = d.insert(d.root_ref(), InstanceBuilder::new("Workspace"));
        let folder = d.insert(ws, InstanceBuilder::new("Folder").with_name("Fixture"));
        d.insert(
            folder,
            InstanceBuilder::new("ModuleScript")
                .with_name("Module")
                .with_property("Source", SOURCE),
        );
        d.insert(
            folder,
            InstanceBuilder::new("StringValue")
                .with_name("Value")
                .with_property(
                    "Value",
                    if big {
                        "&".repeat(14 * 1024 * 1024)
                    } else {
                        "fixture".into()
                    },
                ),
        );
        d.insert(ws, InstanceBuilder::new("Folder").with_name("Duplicate"));
        d.insert(ws, InstanceBuilder::new("Folder").with_name("Duplicate"));
        d.insert(
            ws,
            InstanceBuilder::new("Script")
                .with_name("LongLine")
                .with_property("Source", "x".repeat(32769)),
        );
        let many = d.insert(ws, InstanceBuilder::new("Folder").with_name("Many"));
        for n in 0..260 {
            d.insert(
                many,
                InstanceBuilder::new("Folder").with_name(format!("Child{n:03}")),
            );
        }
        let mut bytes = Vec::new();
        doc::binary_to_writer(&mut bytes, &d, d.root().children()).unwrap();
        fs::write(root.join("places/fixture.rbxl"), &bytes).unwrap();
        Self { root, bytes }
    }
    fn call(&self, args: &[&str]) -> Result<Value, String> {
        dispatch(
            &self.root,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            false,
        )
    }
    fn unchanged(&self) {
        assert_eq!(
            fs::read(self.root.join("places/fixture.rbxl")).unwrap(),
            self.bytes
        );
        assert_eq!(fs::read_dir(self.root.join("places")).unwrap().count(), 1);
    }
}

#[test]
fn find_large_binary_uses_exact_path_and_receipt() {
    let f = Fixture::new(true);
    let r = f
        .call(&["find", "fixture.rbxl", "Workspace/Fixture"])
        .unwrap();
    assert_eq!(r["place"], "fixture.rbxl");
    assert_eq!(r["blake3"], blake3::hash(&f.bytes).to_hex().to_string());
    assert_eq!(r["path"], json!(["Workspace", "Fixture"]));
    assert_eq!(r["class"], "Folder");
    assert_eq!(r["child_count"], 2);
    assert_eq!(r["truncated"], false);
    assert!(r["children"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["name"] == "Module" && v["class"] == "ModuleScript"));
    f.unchanged();
}

#[test]
fn get_source_large_binary_has_exact_hash_and_bounded_lines() {
    let f = Fixture::new(true);
    let r = f
        .call(&[
            "get-source",
            "fixture.rbxl",
            "Workspace/Fixture/Module",
            "2",
            "2",
        ])
        .unwrap();
    assert_eq!(r["blake3"], blake3::hash(&f.bytes).to_hex().to_string());
    assert_eq!(
        r["sha256"],
        format!("{:x}", Sha256::digest(SOURCE.as_bytes()))
    );
    assert_eq!(r["bytes"], SOURCE.len());
    assert_eq!(r["start"], 2);
    assert_eq!(r["total_lines"], 3);
    assert_eq!(r["lines"], json!(["local n = 1", "return n"]));
    let after = f
        .call(&[
            "get-source",
            "fixture.rbxl",
            "Workspace/Fixture/Module",
            "4",
            "1",
        ])
        .unwrap();
    assert_eq!(after["lines"], json!([]));
    f.unchanged();
}

#[test]
fn native_read_refuses_ambiguous_path_and_non_script() {
    let f = Fixture::new(false);
    assert!(f
        .call(&["find", "fixture.rbxl", "Workspace/Duplicate"])
        .unwrap_err()
        .contains("ambiguous"));
    assert!(f
        .call(&["find", "fixture.rbxl", "Workspace/../Fixture"])
        .is_err());
    assert!(f
        .call(&[
            "get-source",
            "fixture.rbxl",
            "Workspace/Fixture/Value",
            "1",
            "1"
        ])
        .unwrap_err()
        .contains("script"));
    assert!(f
        .call(&[
            "get-source",
            "fixture.rbxl",
            "Workspace/Fixture/Module",
            "0",
            "1"
        ])
        .is_err());
    assert!(f
        .call(&[
            "get-source",
            "fixture.rbxl",
            "Workspace/Fixture/Module",
            "1",
            "201"
        ])
        .is_err());
    assert!(f
        .call(&["get-source", "fixture.rbxl", "Workspace/LongLine", "1", "1"])
        .unwrap_err()
        .contains("reduce requested"));
    f.unchanged();
}

#[test]
fn native_find_explicitly_truncates_high_child_count() {
    let f = Fixture::new(false);
    let r = f.call(&["find", "fixture.rbxl", "Workspace/Many"]).unwrap();
    assert_eq!(r["child_count"], 260);
    assert_eq!(r["truncated"], true);
    assert_eq!(r["children"].as_array().unwrap().len(), 250);
    f.unchanged();
}
