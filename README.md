# amrender-rs

A clean-room Rust CLI that renders Alight Motion presets to MP4, with your own photos in the preset's media slots.

## Why this exists

Alight Motion presets usually need the mobile app, or a web player that renders in your browser. amrender-rs renders them from a terminal or an AI agent instead: inspect a preset, see its media slots, replace them with your photos, and render the video. It is built for machines without a GPU, where browser-based rendering falls back to slow software graphics. Frames are drawn in parallel on CPU threads and piped straight into FFmpeg, with no JavaScript, no headless browser, and no WebCodecs queue in between.

## Benchmarks

Measured on 24 December 2026 on a shared cloud VM with no GPU. The web route is the amrender skill driving the am web engine in a headless browser, where WebGL falls back to llvmpipe software rendering. On a phone or laptop with a real GPU the web route would be faster than these numbers; the comparison here is specifically about GPU-less machines.

| Preset | Output | Frames | amrender-rs | Web route | Speedup |
|---|---|---:|---:|---:|---:|
| Pak Ko Di (15.05 s) | 720x1280, 60 FPS | 903 | 256.1 s (4 min 16 s) | 1,327.7 s (22 min 8 s) | about 5.2x |
| Pak Ko Di (15.05 s) | 406x720, 30 FPS | 452 | about 35 s | 196 s | about 5.6x |
| Lugu v3 (20.6 s) | 1080x1920, 60 FPS | 1,236 | 494.7 s (8 min 15 s) | about 80 min | about 9.7x |

Notes on the measurements, stated plainly:

- The full-size Pak Ko Di render used the same three replacement photos on both routes, but the web skill could only replace 2 of the 3 media slots; it treats the first slot as a watermark layer. amrender-rs replaced all three. The preset, resolution, frame rate, and frame count were identical.
- The 406x720 web render came out at 406x722; the Rust render is exactly 406x720. Both are 452 frames at 30 FPS.
- The Lugu v3 web figure is approximate: it is the roughly 80 minutes an earlier render of the same preset took through the old route, with different slot photos. Treat that row as an order-of-magnitude comparison, not a controlled benchmark.
- Visual fidelity against the web reference was measured frame by frame on Pak Ko Di. After the fixes described in [docs/format-notes.md](docs/format-notes.md), the mean absolute error per channel at key seconds sits between about 2 and 9 on a 0 to 255 scale, with the outro at 0.19. It is close, not pixel-identical.

## Features

- **Inspect** a preset before rendering: title, resolution, duration, FPS, scenes, media slots with stable IDs (`slot-1`, `slot-2`, ...), layer inventory, effect inventory, and blending inventory.
- **Prepare** a working directory: downloads the preset package assets, writes `project.xml` and a manifest, and replaces media slots with your photos.
- **Replace** slots later, one at a time, with image validation.
- **Frame** export: a single PNG still from the prepared preset at a chosen timestamp (`--time-ms`), through the same scene path as video.
- **One-step render**: `render <input> --media photo1.jpg,photo2.png --res 720 --fps 30 --out result.mp4` prepares a temporary workdir, maps media in slot order, renders, and cleans up. Media slots accept video files as well as photos; video frames are decoded with FFmpeg and looped.
- **QR inspection**: `qr <image>` decodes a QR image and reports its payload classification.
- **Agent skill**: [SKILL.md](SKILL.md) packages the CLI workflow for AI agents.
- **Render** to MP4: H.264 video with the preset audio track muxed as AAC, at full preset size or a reduced height and FPS for quick drafts.
- **Cache** management for share-link resolution and package assets, with statistics and safe pruning.
- **Doctor**: checks your local environment before you render, including FFmpeg, the exact `libx264` and AAC encoders, FFprobe, cache writability, substitute font, and CPU threads. No network by default.

Inputs:

- Alight Motion share links (`alight.link` and the older `alightcreative.com/am/share/...` form), including choosing a project inside a multi-project package with `--project`.
- Preset XML files, local or from a public HTTPS URL.
- Preset ZIP packages, local or from a public HTTPS URL.
- QR code images (PNG, JPG, WebP) whose payload is a URL, preset XML, or a base64 package.

Rendering model:

- Real layer timing and stacking order, parent null-object transforms, and nested embed scenes with local time mapping.
- Keyframed location, scale, rotation, and opacity, interpolated with the original Alight Motion easing formulas: linear, cubicBezier, elastic, elasticStep, bounce, cyclic, step, random, and reversed, including older XML name variants. Easing attaches to the keyframe at the end of a segment, matching the app.
- Color shapes, gradients, and text with border and shadow, including text clip masks.
- All 29 official blending modes parsed, with the app's pass order: backing layer for non-normal blending, clipping masks, and effected low-opacity elements; effects run inside the backing layer; element opacity applies after effects; the result blends against the composition below.
- 70 effect types interpreted, including tile, oscillate (versions 1 to 3), exposure, motion blur (versions 1 to 4), gaussianblur, boxblur family, circularripple2, wavewarp and wavewarp2, pixelate2, transform, wipe and wipe2, lumakey (versions 1 to 3), swing, fourcolorgradient, flip3, shake and shake2, spin, swirl (versions 1 to 4), warpblur, turbulentdisplace (versions 1 to 3), fade, blink, flicker, lift, randomdisplace, hueshift, satvib, coloradj, brightcont, invert, posterize, solidcolor, zoomblur (versions 1 to 3), chromaticzoomblur, vortexblur, chromaticvortexblur, lensblur and lensblur2, glow, inner-glow, darkglow, rgbsep, vignette, sharpen, mirror, and dblur. Negative layer start times are supported. Hidden effects are skipped, as in the app. Effects that are not yet interpreted are reported in the render output, never silently ignored.
- Parallel frame rendering: thread count follows machine parallelism, capped at 8, adjustable with `AMRENDER_THREADS` (1 to 16).

## Quick start

Prerequisites: a Rust toolchain (via [rustup](https://rustup.rs)) and FFmpeg with `libx264` and AAC encoders on your PATH. Run `doctor` first to verify your setup.

```bash
git clone https://github.com/CL4Y0101/amrender-rs
cd amrender-rs
cargo build --release
cargo run --release -- doctor
```

Inspect a preset from a share link:

```bash
cargo run --release -- inspect https://alight.link/your-preset-code
```

Prepare a working directory and replace the first media slot with your photo:

```bash
cargo run --release -- prepare https://alight.link/your-preset-code --workdir work --replace 1=photo.jpg
```

Replace another slot, export a still frame, then render:

```bash
cargo run --release -- replace --workdir work --slot 2 --file photo2.jpg
cargo run --release -- frame --workdir work --out frame.png --height 720 --time-ms 1500
cargo run --release -- render --workdir work --out result.mp4
```

For a fast draft, lower the output size and frame rate:

```bash
cargo run --release -- render --workdir work --out draft.mp4 --height 720 --fps 30
```

Local files work the same way:

```bash
cargo run --release -- inspect fixtures/synthetic-preset.xml
cargo run --release -- inspect preset-package.zip
cargo run --release -- inspect preset-qr.png
```

## Command reference

```text
amrender-rs inspect <project.xml|package.zip|QR image|share link|package URL>
amrender-rs inspect <share link> [--project <name|name without .xml|index>]
amrender-rs prepare <input> --workdir <folder> [--replace 1=photo.jpg] [--project <selector>]
amrender-rs replace --workdir <folder> --slot 1 --file photo.jpg
amrender-rs qr <qr.png|jpg|webp>
amrender-rs render <input> --media photo1.jpg,photo2.png --res 720 --fps 30 --out result.mp4
amrender-rs frame --workdir <folder> --out frame.png --height 720 [--time-ms 1500]
amrender-rs render --workdir <folder> --out result.mp4 [--height 720] [--fps 30]
amrender-rs cache stats [--cache-dir <folder>]
amrender-rs cache prune [--older-than-days <days>] [--max-size-mb <mb>] [--all] [--dry-run]
amrender-rs doctor [--online] [--json] [--cache-dir <folder>]
```

Share-link options for `inspect` and `prepare`: `--cache-dir <folder>` chooses the cache location, `--no-cache` disables reading and writing the cache, and `--refresh` forces a fresh fetch. Resolutions are cached for 24 hours, and a stale cache entry is used as a fallback with a warning if refetching fails due to network problems, rate limiting, or service errors. `cache prune` removes entries older than 7 days by default, deliberately longer than the freshness window, because stale entries are the fallback. It only deletes files matching its own cache naming pattern and refuses dangerous folders such as the filesystem root or your home directory.

Environment variables: `AMRENDER_THREADS` (1 to 16) sets render threads, `AMRENDER_CACHE_DIR` sets the cache folder, `AMRENDER_FONT` points to a substitute font file for text, and `AMRENDER_PROFILE=1` adds per-category timing to the render report. Proxy environment variables such as `HTTPS_PROXY` are honored when fetching URLs.

## Limitations, stated honestly

- Share-link packages are fetched through the public am web service (https://am.zervida.my.id/), the same service the am-render package uses. Alight Motion's own package download requires app authentication, and this project does not bypass it. If that service is unavailable and no usable cache entry exists, share-link inspection stops with a clear error. The XML, ZIP, and QR paths do not depend on it. The cache reduces calls to the service; it does not remove the dependency.
- The QR path is verified with a synthetic fixture only. A real Alight Motion 5 MB QR payload has not been tested yet, because no real sample was available. Unrecognized payloads stop with an error that includes a payload excerpt for mapping.
- Assets inside a local or remote ZIP package are listed but not yet extracted into the working directory. The tested asset download path is the share-link package.
- Preset fonts are not included in preset packages, so text renders with a substitute system font, chosen per platform and reported in the render output. Windows and macOS font lookup is implemented and unit-tested as candidate lists, but not yet verified on real Windows or macOS machines.
- Alight Motion defines 315 effects. This renderer interprets 70 types so far; the rest are reported as uninterpreted in the render output. Some interpreted effects and blend formulas remain documented approximations, including subtract, divide, and soft-overlay blending, the exclude blend mode (drawn as normal and reported), gradient stop handling, and general masks beyond text clip masks and layer clipping masks.
- Video media slots decode one FFmpeg process per slot per frame in the current implementation: correct timing, not yet fast. A persistent decoder per slot is the planned upgrade.
- Results are close to the reference render, not identical to Alight Motion. The measured differences and every remaining approximation are tracked in [docs/format-notes.md](docs/format-notes.md).

## Clean-room approach

This is an original implementation written from scratch in Rust. No code or assets were copied from Alight Motion, am web, or the am-render package. Behavior was established by observing preset XML, measuring reference renders, and analyzing the Alight Motion APK's format definitions and interpolation behavior, documented as behavioral descriptions in [docs/rea-alight-motion-apk.md](docs/rea-alight-motion-apk.md). That analysis did not extract credentials, bypass authentication or licensing, or run the app. Format findings and verification status live in [docs/format-notes.md](docs/format-notes.md), and the public API surface that was mapped is in [docs/public-api-map.md](docs/public-api-map.md).

## Contributing

Try it, fork it, open an issue, send a contribution. The most useful contributions right now:

- Real preset links or QR images that render incorrectly, with the second where it diverges.
- A real Alight Motion 5 MB QR sample to verify the QR payload format.
- New effect interpretations, measured against a reference render.
- Reports from real Windows and macOS machines, especially font substitution.

Development:

```bash
cargo test
cargo build --release
```

The test suite currently has 135 tests passing, including a deterministic visual regression fixture. Frame comparison and benchmarking helpers live in `examples/compare_frames.rs` and `examples/benchmark_frame.rs`. The synthetic QR fixture can be regenerated with `cargo run --example make_qr_fixture`.

## Project structure

```text
src/main.rs      CLI entry point
src/model.rs     preset, layer, keyframe, easing, and effect types
src/parser.rs    tree XML preset parser, no external XML dependency
src/effects.rs   interpreted effects from real preset inventories
src/blend.rs     29 blending modes and per-pixel blend formulas
src/render.rs    MP4 rendering, parallel frames piped to FFmpeg
src/workspace.rs working directory, asset download, manifest, slot replacement, still frame
src/fetch.rs     preset fetching from public URLs and ZIP packages
src/cache.rs     share-link resolution cache, asset cache, statistics, pruning
src/doctor.rs    local environment diagnosis
src/qr.rs        QR image decoding and payload classification
examples/        QR fixture generator, frame MAE comparison, frame benchmark
fixtures/        synthetic preset and visual regression fixtures
tests/           parser integration and visual regression tests
SKILL.md         agent skill packaging for the CLI workflow
docs/            format notes, APK analysis report, public API map
```

## License

MIT. See [LICENSE](LICENSE).
