# Native local agent

The local CLI requires an owner-selected workspace and a separate, trusted Ruxen test executable. The Windows executable must have the verified all-profile outbound firewall block and isolated-profile marker; on Linux x86_64 the child is gated by seccomp. This is not a general sandbox for untrusted places.

## Binary read-only inspection

Run "rustudio-local-agent inspect place.rbxl" against a copy in the workspace places directory. A matching Ruxen editor with the native "agent-local inspect" command is required. The helper validates the RBXL v0 envelope and header/chunk bounds without unpacking it, copies the bounded binary to a new isolated temporary workspace, and invokes the native read-only inventory through the existing child gate. It never writes the original place, evaluates scripts, opens the GUI or requests account/network access. Its bounded JSON receipt is verified against the exact copied bytes.

Limits: 32 MiB input, 64 MiB total declared unpacked chunks, 160,000 declared and counted instances, 8,192 declared classes, 131,072 chunks, 1 MiB receipt, existing child deadline. Format screening is not a complete semantic/parser safety audit. The returned SHA-256 identifies the original input; the native receipt also has its BLAKE3 verified.

The "native_binary_dom" inspection mode counts the loaded editor DOM, which may contain standard services synthesized by the editor. Header counts and decoded inventory counts are returned separately. This route avoids creating a potentially much larger XML document. An XML input still uses the existing bounded XML reader.

A matching updated native editor also supports read-only "find place.rbxl Workspace/Exact/Path" and "get-source place.rbxl ServerScriptService/ExactScript 1 40" using the same guarded binary path. Resolve every name exactly; missing or duplicate names fail closed. Find returns up to 250 immediate children plus the full child count and an explicit truncation flag. Get-source is limited to Script/LocalScript/ModuleScript, 1–200 requested lines and at most 32 KiB of selected source, reports the exact full-source SHA-256 and the original place SHA-256, and never executes it. These commands require no account or edit permission. They do not retrieve missing/linked assets or modify a file. The helper keeps child stderr private and reports a generic read-only operation failure if the native child rejects an exact lookup.

XML lookup and the existing set-source, qualify and Play paths are unchanged and may still require a bounded XML intermediate. An intermediate exceeding its 64 MiB budget is explicitly reported; do not treat successful read-only lookup as permission to edit or execute a large place.

## Tests

    cargo test --locked --manifest-path tools/rustudio-local-agent/Cargo.toml

Focused tests cover malformed/truncated headers, positive envelope metadata, instance and raw size limits, the native receipt hash/shape/count bounds and rejection of an oversized receipt, exact native path/range, child truncation, source fingerprint and selected byte bounds. The native core integration tests (cargo test --locked -p rustudio-core --test agent_native_read) use only generated fixtures. The existing verify_cli.py synthetic native two-client test remains a separate integration test.
