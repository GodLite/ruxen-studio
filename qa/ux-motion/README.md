# Editor motion R01 (source QA)

Base: official rustudio v0.11.4, commit
db1f50fe04122b291e009fc3f898bcf535b52cac. This is a separate editor-chrome
change: no account, cloud, networking, scripting, engine, place, project-file,
or installation changes and no changes to vendored crates.

- Ribbon: selected tab fill, text, controls and hitbox resolve before paint.
  A two-pixel accent slides in 160 ms, retargets from the actual painted value
  on rapid switching, and snaps on resizing. Imported and clipped overflow
  tabs use the same path.
- Tools/menu commands: theme-blended hover in 100 ms; immediate press
  acknowledgment, 120 ms release. Custom chrome brush remains authoritative.
- Dock panel tab: an arrival cue is painted in the existing tab rectangle;
  no movement of the dock tree or content, no change to close/pop-out/drag.
- File > Studio Settings > rustudio > Interface > Editor interface motion
  defaults on. Off makes button/tab feedback instantaneous and disables dock
  cue. Environment override: RUSTUDIO_EDITOR_UI_MOTION=off.
- No new global animation setting, timer, thread, per-frame polling, or
  continuous repaint. Only an unfinished transition schedules a positive-delay
  repaint, using the current viewport's predicted display interval. No
  additional repaint requests at rest. Existing app repaint causes unchanged.

Run the standalone tests with the repository's Rust toolchain:

    cargo test --manifest-path qa/ux-motion/Cargo.toml --offline --locked -- --nocapture

The QA crate compiles the **production** motion source and extracts the exact
production ribbon-strip methods at build time. It uses the official vendored
egui/epaint 0.36.2; only the settings value, theme tokens, and minimal Editor
state are mocked. Geometry-only tests explicitly clear simulated renderer
texture deltas. The actual UI context and native egui input processing drive
the clicks and repaint receipts.

Optional fixture export (not a screenshot of the full native editor):

    UX_MOTION_QA_OUT=/tmp/ux-motion-proof cargo test --manifest-path qa/ux-motion/Cargo.toml --offline --locked render_motion_fixture -- --ignored --nocapture
    python3 qa/ux-motion/render_fixture.py /tmp/ux-motion-proof

The optional export uses the actual egui tessellation and font-atlas meshes,
then a CPU raster compositor for a compact visual strip. It compares stock
control visuals with rest/0/80/180 ms painted results, not full-app GPU timing.
It requires Python NumPy and Pillow only for the proof-sheet compositor, not
the application or motion code.

Full native application build and HOME desktop visuals must still be verified
after integrating this isolated patch into the desired Ruxen/Rustudio version.
