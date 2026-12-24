---
name: amrender-rs
description: Inspect and render Alight Motion presets with the clean-room Rust CLI.
---

# amrender-rs

Use the locally built Rust CLI. Do not claim output is pixel-identical to Alight Motion.

```bash
cargo run --release -- doctor
cargo run --release -- inspect <preset.xml|preset.zip|share-link|qr.png>
cargo run --release -- qr <qr.png>
cargo run --release -- render <input> --media photo1.jpg,photo2.png --res 720 --fps 30 --out output.mp4
```

Before rendering, run `inspect` and show required `slot-N` media count. `--media` maps in slot order. Use local XML/ZIP/QR when share-link resolution is unavailable. Output must report any unsupported effects or blending modes.

For visual regressions:

```bash
cargo run --example compare_frames -- actual.png reference.png --max-mae 8
cargo run --release --example benchmark_frame -- <workdir> 1000 720 20
```
