# Native skinned GLB/glTF: rig-preservation subset

This independent local importer now binds a supported GLB skin to its actual generated Roblox-format v4 mesh, hierarchy of Bone instances and shared MeshPart assembly. It no longer reports success for an unsupported skinned asset by silently encoding unskinned v2 geometry. Static GLB/FBX/PBR paths remain separate. This does not claim complete Roblox Studio import, runtime animation or cloud publishing parity.

## Supported scope

- One shared skinned skeleton per imported scene, with deterministic parent-before-child mapping and distinct Bone names. One Model wrapper per skinned mesh node and a MeshPart per triangle primitive; sibling skinned parts share the skeleton via WeldConstraint. Preserve **all authored joints**, including weightless structural/root/leaf joints, intentionally for local rig retention. That choice differs from the original Studio importer's documented default that removes zero-influence bones.
- Valid finite common bind shape; supported rigid/uniform joint bind frames, one `JOINTS_0`/`WEIGHTS_0` set, <=4 influences, strictly typed/ranged accessors and normalized weights. Largest-remainder quantization yields exactly 255 per vertex. Mesh v4 partitions triangles into <=26-joint palettes, not a 26-bone skeleton limit. Bounded: 1,024 joints, 65,535 scene nodes, 256 ancestry depth, 300,000 corners per supported primitive. Explicit rejection for malformed data, incompatible/multiple skins, sparse skin accessors, additional influence sets, unsupported morph targets, ambiguous joint names, nonrepresentable/unequal bind frames or geometry outside these bounds. Other legitimate glTF layouts may still need support.
- The skinned mesh node transform is ignored per [Khronos glTF 2.0 Skins](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#skins); joint transforms and inverse bind matrices determine the common bind shape. Meter-to-stud conversion is applied once to geometry and bind positions. Keep material primitives, UV and existing PBR path; generated mesh/maps are local content references, not published assets.

## Validation and limitations

The authored, tiny `Rig54.glb` fixture and generator are in `crates/rustudio-core/tests/fixtures/rig54/`. The prior native importer saved two MeshParts and a named clip but zero Bones on this exact fixture. The new focused source tests preserve all 54 joints (including root and one intentionally zero-weight leaf), both material MeshParts, 52 triangles / 156 corners, exact binary save/reopen payloads, and real CPU renderer pose. At a known 0.1 m Joint27 translation, 152 corners remain fixed, one moves approximately 0.05 m (8-bit weight quantization permitted) and three move 0.10 m; both primitives deform. The test uses the real production renderer `posed_triangles` CPU palette/deformation, not the presence of animation metadata or a screenshot. Additional synthetic mutations exercise malformed/unsupported refusals and mesh-node transform handling; PBR maps and existing static/FBX imports are regression tested.

Run the isolated tests in an authorized development checkout:

```sh
cargo test --locked -p rustudio-core --lib gltf_skin_tests
cargo test --locked -p rustudio-render --test rig54_skin_pose
```

Embedded KeyframeSequence extraction remains the existing partial implementation. A saved clip is not evidence that the full clip plays: STEP/CUBICSPLINE evaluation, scale/morph tracks, cross-node animation mappings, editor timeline and GPU visual behavior still need independent validation. No real owner rig, official Studio runtime import, live game, cloud upload or published asset is implied by these synthetic source tests. Use an isolated copy and compare the actual source rig before changing a project.
