//! Read a bounded XML representation written by the native RuStudio serializer.
//! Never resolve entities or references to files. Inventory is a multiset;
//! duplicate sibling paths are retained for baseline equivalence checks.
use super::{bad, sha, RR};
use std::collections::BTreeMap;
use xml::reader::{EventReader, XmlEvent};
#[derive(Clone, Debug)]
pub struct Obj {
    pub class: String,
    pub name: String,
    pub parent: Option<usize>,
    pub src: Option<String>,
    pub body: Option<String>,
}
pub struct Scan {
    pub objects: Vec<Obj>,
}
type Key = (Vec<String>, String, Option<String>);
impl Scan {
    pub fn path(&self, mut i: usize) -> Vec<String> {
        let mut r = vec![];
        loop {
            let n = &self.objects[i];
            r.push(n.name.clone());
            if let Some(p) = n.parent {
                i = p
            } else {
                break;
            }
        }
        r.reverse();
        r
    }
    pub fn inventory(&self) -> BTreeMap<Key, usize> {
        let mut ret = BTreeMap::new();
        for (i, n) in self.objects.iter().enumerate() {
            *ret.entry((self.path(i), n.class.clone(), n.src.clone()))
                .or_default() += 1
        }
        ret
    }
    pub fn contributed(&self) -> BTreeMap<Key, usize> {
        self.inventory()
            .into_iter()
            .map(|((mut p, c, h), n)| {
                p.insert(0, "Workspace".into());
                ((p, c, h), n)
            })
            .collect()
    }
}
pub fn parse(b: &[u8], asset: bool) -> RR<Scan> {
    let text = std::str::from_utf8(b)?;
    if text.contains("<!DOCTYPE")
        || text.contains("<!ENTITY")
        || text.contains("XInclude")
        || text.contains('\0')
    {
        return bad("unsupported XML declaration");
    }
    let mut objects: Vec<Obj> = vec![];
    let mut stack: Vec<usize> = vec![];
    let mut tags = Vec::<String>::new();
    let mut prop: Option<(usize, usize, String, String)> = None;
    let mut root = false;
    for event in EventReader::new(b) {
        match event? {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                let tag = name.local_name;
                let attr = |k: &str| {
                    attributes
                        .iter()
                        .find(|a| a.name.local_name == k)
                        .map(|a| a.value.as_str())
                };
                if tags.is_empty() {
                    if root || tag != "roblox" || attr("version") != Some("4") {
                        return bad("expected one Roblox XML v4 document");
                    }
                    root = true
                }
                tags.push(tag.clone());
                if tags.len() > 160 {
                    return bad("XML exceeds depth limit");
                }
                if tag == "Item" {
                    let c = attr("class").ok_or("missing class")?;
                    let limit = if asset { 10000 } else { 160000 };
                    if objects.len() >= limit {
                        return bad("too many instances");
                    }
                    if asset
                        && !matches!(
                            c,
                            "Model"
                                | "Folder"
                                | "Part"
                                | "WedgePart"
                                | "CornerWedgePart"
                                | "TrussPart"
                                | "MeshPart"
                                | "SpecialMesh"
                                | "BlockMesh"
                                | "CylinderMesh"
                                | "Attachment"
                                | "Weld"
                                | "WeldConstraint"
                                | "Decal"
                                | "Texture"
                                | "SurfaceAppearance"
                                | "Color3Value"
                                | "Vector3Value"
                                | "ObjectValue"
                                | "NumberValue"
                                | "IntValue"
                                | "BoolValue"
                                | "StringValue"
                                | "CFrameValue"
                        )
                    {
                        return bad("asset contains an active or unsupported class");
                    }
                    if stack.len() >= 80 {
                        return bad("too many nested instances");
                    }
                    objects.push(Obj {
                        class: c.into(),
                        name: c.into(),
                        parent: stack.last().copied(),
                        src: None,
                        body: None,
                    });
                    stack.push(objects.len() - 1)
                } else if asset && matches!(tag.as_str(), "SharedStrings" | "SharedString") {
                    return bad("shared asset tables are not supported");
                } else if let Some(i) = stack.last().copied() {
                    if let Some(k) = attr("name") {
                        if tags.len() >= 2 && tags[tags.len() - 2] == "Properties" {
                            let kl = k.to_ascii_lowercase();
                            let what = if k == "Name" {
                                "name"
                            } else if k == "Source" {
                                "source"
                            } else if asset
                                && (matches!(tag.as_str(), "Content" | "ContentId")
                                    || matches!(
                                        kl.as_str(),
                                        "meshid"
                                            | "meshcontent"
                                            | "textureid"
                                            | "texturecontent"
                                            | "texture"
                                            | "soundid"
                                            | "soundcontent"
                                            | "image"
                                            | "colormap"
                                            | "metalnessmap"
                                            | "normalmap"
                                            | "roughnessmap"
                                            | "alphamap"
                                            | "emissivemaskcontent"
                                            | "linkedsource"
                                    ))
                            {
                                "content"
                            } else {
                                ""
                            };
                            if !what.is_empty() {
                                prop = Some((i, tags.len(), what.into(), String::new()))
                            }
                        }
                    }
                }
            }
            XmlEvent::Characters(s) | XmlEvent::CData(s) | XmlEvent::Whitespace(s) => {
                if let Some((_, _, _, v)) = &mut prop {
                    if v.len() + s.len() > 2 * 1024 * 1024 {
                        return bad("property limit");
                    }
                    v.push_str(&s)
                }
            }
            XmlEvent::EndElement { name } => {
                if prop.as_ref().is_some_and(|p| p.1 == tags.len()) {
                    let (i, _, p, v) = prop.take().unwrap();
                    match p.as_str() {
                        "name" => {
                            if v.is_empty() || v.len() > 250 {
                                return bad("unsupported name");
                            }
                            objects[i].name = v
                        }
                        "source" => {
                            objects[i].src = Some(sha(v.as_bytes()));
                            objects[i].body = Some(v)
                        }
                        "content" if !v.trim().is_empty() => {
                            return bad("external mesh/texture content is not allowed")
                        }
                        _ => {}
                    }
                }
                if name.local_name == "Item" {
                    stack.pop();
                }
                tags.pop();
            }
            _ => {}
        }
    }
    if !root || objects.is_empty() || !tags.is_empty() {
        return bad("empty or incomplete document");
    }
    if asset && objects.iter().filter(|o| o.parent.is_none()).count() != 1 {
        return bad("one passive model root per import");
    }
    Ok(Scan { objects })
}
