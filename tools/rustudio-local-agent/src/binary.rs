//! Bounded binary-place inspection preflight and native receipt validation.
//! This checks the RBXL envelope without decompressing property chunks or
//! executing scripts. The existing native decoder validates the actual place
//! in a separately guarded child; this is not a general parser sandbox.
use super::{bad, M, RR};
use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_INSTANCES: u64 = 160_000; // same as the existing XML inventory
pub const MAX_RAW_BYTES: u64 = 64 * M; // existing converted XML budget, now for raw RBXL chunks
pub const MAX_RECEIPT_BYTES: u64 = M;
const MAX_CLASSES: u32 = 8192;
const MAX_CHUNKS: usize = 131_072;

#[derive(Debug)]
pub struct Envelope {
    pub instances: u32,
    pub classes: u32,
    pub raw_bytes: u64,
    pub chunks: usize,
}

fn le(b: &[u8]) -> u32 {
    u32::from_le_bytes(b.try_into().expect("fixed-width field"))
}

pub fn validate(b: &[u8]) -> RR<Envelope> {
    let Some(h) = b.get(..32) else {
        return bad("binary inspection: truncated RBXL header");
    };
    if &h[..16] != b"<roblox!\x89\xff\r\n\x1a\n\0\0" || h[24..] != [0; 8] {
        return bad("binary inspection: unsupported RBXL v0 envelope");
    }
    let classes = le(&h[16..20]);
    let instances = le(&h[20..24]);
    if u64::from(instances) > MAX_INSTANCES {
        return bad(&format!(
            "binary inspection: declared instance count {instances} exceeds {MAX_INSTANCES} limit"
        ));
    }
    if classes == 0 || classes > MAX_CLASSES || classes > instances {
        return bad("binary inspection: invalid declared class/instance count");
    }
    let (mut pos, mut raw_total, mut chunks, mut inst, mut parents) =
        (32usize, 0u64, 0usize, 0u32, 0usize);
    while chunks < MAX_CHUNKS {
        let header_end = pos
            .checked_add(16)
            .ok_or("binary inspection: chunk offset overflow")?;
        let Some(ch) = b.get(pos..header_end) else {
            return bad("binary inspection: truncated or missing RBXL chunk");
        };
        let comp = le(&ch[4..8]);
        let raw = le(&ch[8..12]);
        if ch[12..] != [0; 4] || (comp != 0 && comp < 4) {
            return bad("binary inspection: invalid RBXL chunk header");
        }
        raw_total = raw_total
            .checked_add(u64::from(raw))
            .ok_or("binary inspection: raw size overflow")?;
        if raw_total > MAX_RAW_BYTES {
            return bad(&format!(
                "binary inspection: declared unpacked chunks exceed {MAX_RAW_BYTES}-byte budget"
            ));
        }
        let stored = if comp == 0 { raw } else { comp } as usize;
        let end = header_end
            .checked_add(stored)
            .ok_or("binary inspection: chunk offset overflow")?;
        let Some(payload) = b.get(header_end..end) else {
            return bad("binary inspection: truncated RBXL chunk payload");
        };
        chunks += 1;
        match &ch[..4] {
            b"INST" => {
                if raw < 13 {
                    return bad("binary inspection: invalid INST chunk size");
                }
                inst += 1;
                if inst > classes {
                    return bad("binary inspection: declared class count mismatch");
                }
            }
            b"PRNT" => {
                if raw < 5 || parents != 0 {
                    return bad("binary inspection: invalid PRNT chunk");
                }
                parents += 1;
            }
            b"END\0" => {
                if raw != 9
                    || comp != 0
                    || payload != b"</roblox>"
                    || end != b.len()
                    || inst != classes
                    || parents != 1
                {
                    return bad("binary inspection: invalid RBXL footer or chunk counts");
                }
                return Ok(Envelope {
                    instances,
                    classes,
                    raw_bytes: raw_total,
                    chunks,
                });
            }
            _ => {}
        }
        pos = end;
    }
    bad("binary inspection: RBXL chunk count limit exceeded")
}

pub struct Receipt {
    pub classes: BTreeMap<String, u64>,
    pub counted_instances: u64,
}

pub fn verify_receipt(data: &[u8], input: &[u8]) -> RR<Receipt> {
    if data.is_empty() || data.len() as u64 > MAX_RECEIPT_BYTES {
        return bad("native inspection: empty or oversized receipt");
    }
    let v: Value =
        serde_json::from_slice(data).map_err(|_| "native inspection: invalid JSON receipt")?;
    let o = v
        .as_object()
        .ok_or("native inspection: expected receipt object")?;
    let fingerprint = blake3::hash(input).to_hex();
    if o.len() != 3
        || v["place"] != "input.rbxl"
        || v["blake3"].as_str() != Some(fingerprint.as_str())
    {
        return bad("native inspection: response does not identify the exact temporary input");
    }
    let c = v["classes"]
        .as_object()
        .ok_or("native inspection: missing class inventory")?;
    if c.is_empty() || c.len() > MAX_CLASSES as usize {
        return bad("native inspection: invalid class inventory size");
    }
    let mut counted = 0u64;
    let mut classes = BTreeMap::new();
    for (name, value) in c {
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return bad("native inspection: invalid class name");
        }
        let n = value
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("native inspection: invalid class count")?;
        counted = counted
            .checked_add(n)
            .ok_or("native inspection: count overflow")?;
        if counted > MAX_INSTANCES {
            return bad("native inspection: decoded class inventory exceeds instance limit");
        }
        classes.insert(name.clone(), n);
    }
    Ok(Receipt {
        classes,
        counted_instances: counted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chunk(b: &mut Vec<u8>, name: &[u8; 4], comp: u32, raw: u32, payload: &[u8]) {
        b.extend_from_slice(name);
        b.extend_from_slice(&comp.to_le_bytes());
        b.extend_from_slice(&raw.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(payload);
    }
    // Only the envelope, not a semantically valid DOM. E2E uses the real serializer/decoder.
    fn init(instances: u32) -> Vec<u8> {
        let mut b = b"<roblox!\x89\xff\r\n\x1a\n\0\0".to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&instances.to_le_bytes());
        b.extend_from_slice(&[0; 8]);
        b
    }
    fn envelope() -> Vec<u8> {
        let mut b = init(1);
        chunk(&mut b, b"INST", 0, 13, &[0; 13]);
        chunk(&mut b, b"PRNT", 0, 5, &[0; 5]);
        chunk(&mut b, b"END\0", 0, 9, b"</roblox>");
        b
    }
    #[test]
    fn exact_envelope_and_metadata() {
        let e = validate(&envelope()).unwrap();
        assert_eq!(
            (e.instances, e.classes, e.raw_bytes, e.chunks),
            (1, 1, 27, 3)
        );
    }
    #[test]
    fn rejects_bad_header_truncation_and_trailing_data() {
        let mut b = envelope();
        b[0] = 0;
        assert!(validate(&b).is_err());
        let mut b = envelope();
        b.pop();
        assert!(validate(&b).is_err());
        let mut b = envelope();
        b.push(0);
        assert!(validate(&b).is_err());
    }
    #[test]
    fn rejects_instance_and_unpack_budgets_before_decoding() {
        assert!(validate(&init(160_001))
            .unwrap_err()
            .to_string()
            .contains("instance count"));
        let mut b = init(1);
        chunk(&mut b, b"PROP", 4, (MAX_RAW_BYTES as u32) + 1, &[1; 4]);
        assert!(validate(&b)
            .unwrap_err()
            .to_string()
            .contains("unpacked chunks"));
    }
    #[test]
    fn rejects_reserved_short_compressed_and_duplicate_parents() {
        let mut b = init(1);
        chunk(&mut b, b"INST", 3, 13, &[1; 3]);
        assert!(validate(&b).is_err());
        let mut b = envelope();
        b[44] = 1;
        assert!(validate(&b).is_err());
        let mut b = init(1);
        chunk(&mut b, b"INST", 0, 13, &[0; 13]);
        chunk(&mut b, b"PRNT", 0, 5, &[0; 5]);
        chunk(&mut b, b"PRNT", 0, 5, &[0; 5]);
        chunk(&mut b, b"END\0", 0, 9, b"</roblox>");
        assert!(validate(&b).is_err());
    }
    fn receipt(input: &[u8], classes: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"place":"input.rbxl","blake3":blake3::hash(input).to_hex().to_string(),"classes":classes})).unwrap()
    }
    #[test]
    fn verifies_same_bytes_and_bounded_inventory() {
        let b = b"fixture";
        let r = verify_receipt(&receipt(b, json!({"Workspace":1,"Part":2})), b).unwrap();
        assert_eq!(r.counted_instances, 3);
        assert_eq!(r.classes["Part"], 2);
        assert!(verify_receipt(&receipt(b, json!({"Part":1})), b"other").is_err());
        assert!(verify_receipt(&receipt(b, json!({"Part":160001})), b).is_err());
    }
    #[test]
    fn refuses_malformed_extra_and_oversized_receipts() {
        let b = b"fixture";
        assert!(verify_receipt(b"not-json", b).is_err());
        assert!(verify_receipt(&receipt(b, json!({"Part":0})), b).is_err());
        assert!(verify_receipt(&receipt(b, json!({"Part\n":1})), b).is_err());
        let mut r: Value = serde_json::from_slice(&receipt(b, json!({"Part":1}))).unwrap();
        r["unexpected"] = json!(true);
        assert!(verify_receipt(&serde_json::to_vec(&r).unwrap(), b).is_err());
        assert!(verify_receipt(&vec![0; (MAX_RECEIPT_BYTES + 1) as usize], b).is_err());
    }
}
