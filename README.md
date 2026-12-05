# Vectoryzer

[![License: MIT](https://img.shields.io/badge/License-MIT-38bdf8.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Engine-Rust%202024-orange.svg)](Cargo.toml)
[![Frontend](https://img.shields.io/badge/Studio-React%2019%20%2B%20TypeScript-61dafb.svg)](web/package.json)
[![Formats](https://img.shields.io/badge/Export-SVG%20%7C%20PDF%20%7C%20EPS%20%7C%20DXF%20%7C%20PNG-34d399.svg)](#export-formats)

**Vectoryzer** is a free, local, high-accuracy raster-to-vector converter powered by a planar **Vector Graph** engine in Rust and an interactive Split-Screen Web Studio.

Unlike naive bitmap tracers that produce overlapping "node soup" or hairline seams between adjacent shapes, Vectoryzer builds a true **Planar Vector Graph** where neighboring regions share identical fitted boundary chains edge-to-edge, yielding clean cut-out or stacked vector artwork with sub-pixel anti-aliasing recovery, geometric primitive recognition, and real-time PSNR / SSIM fidelity scoring.

---

## Showcase

### Split Curtain Comparison (Raster vs. Planar Vector Graph)
*500×280 photographic WebP traced locally in **38 ms** (**31.02 dB PSNR**, **91.97% SSIM**)*

![Split Curtain Demo](docs/screenshots/demo-split-curtain.png)

### 400% Pixel-to-Vector Detail Inspection
*Pixel-locked zoom comparing raw raster pixels (left) against smooth fitted Bézier regions (right)*

![400% Zoom Detail](docs/screenshots/demo-zoom-detail.png)

### Planar Vector Graph Wireframe
*Visualizing shared `EdgeChain` boundaries (cyan), outer boundaries (pink), and pinned degree ≠ 2 `Junction` nodes (gold)*

![Vector Graph Wireframe](docs/screenshots/demo-vector-graph.png)

### Multi-Format Export Modal & Studio Landing
| Export Modal (`SVG`, `PDF`, `EPS`, `DXF`, `PNG`) | Studio Landing & Built-in Samples |
| :---: | :---: |
| ![Export Modal](docs/screenshots/demo-export-modal.png) | ![Studio Landing](docs/screenshots/studio-landing.png) |

---

## Key Features

### Vectorization Engine (`vectoryzer-core`)
- **Perceptual Oklab Color Pipeline**:
  - sRGB ↔ Linear RGB ↔ Björn Ottosson **Oklab** color math (`ΔE_ok`)
  - Edge-preserving Oklab bilateral denoising & alpha de-haloing
  - Border-connected automatic background removal
  - Flat-interior palette discovery so anti-aliased transition fringes never steal palette slots
  - Deterministic Oklab K-means++ & Auto-K agglomerative palette clustering
  - Anti-aliasing transition-pixel de-blending along multi-color edges
  - Interactive per-color overrides (recolor, toggle transparent, merge colors)
- **True Planar Vector Graph**:
  - 4-connected region labeling with area-weighted speckle absorption
  - Crack-graph decomposition into maximal shared `EdgeChain`s and pinned `Junction` vertices
  - Non-self-intersecting loop stitching (region-on-right orientation, handling degree-4 diagonal checkerboard saddles and nested holes)
  - Built-in topological invariant validator (`validate_topology`) verifying exact area conservation and loop closure
- **Sub-pixel Refinement, Curves & Geometric Primitives**:
  - Sub-pixel anti-aliased boundary positioning
  - Bounded Taubin $\lambda|\mu$ shrink-free fairing with pinned structural 90° corners and image borders
  - Multi-scale discrete corner detection
  - Circular arc fitting (algebraic fit + perpendicular-bisector endpoint snapping so shared vertices never drift)
  - Philip Schneider least-squares **Cubic Bézier** fitter with Newton-Raphson reparameterization and $G^1$ central-tangent splits (plus Quadratic Bézier & Douglas-Peucker line fallbacks)
  - Automatic **Geometric Primitive** fitting (`Circle`, `Ellipse`, `RoundedRect`) emitted as native `<circle>`, `<ellipse>`, and `<rect>` SVG tags when appropriate
- **Automatic Quality Metrics**:
  - Rasterizes generated SVG via `resvg` + `tiny-skia` and computes **PSNR (dB)**, **windowed SSIM**, **RMSE**, and **Pixel Match (%)**

### Export Formats
| Format | Highlights |
| :--- | :--- |
| **SVG 1.1** | Cut-out (`fill-rule="evenodd"`) or Stacked layering, internal-only Gap Filler (eliminates renderer seams without silhouette bloat), grouping by color/layer/none, native primitives, configurable precision |
| **PDF 1.4** | Pure Rust Flate-compressed vector streams, Y-up coordinates, exact even-odd hole cutouts (`f*`), valid xref table |
| **EPS** | Level 3 `%!PS-Adobe-3.0 EPSF-3.0` with `%%HiResBoundingBox` and `eofill` |
| **DXF (R2000 / `AC1015`)** | TrueColor (`420`) + ACI color layers, native `CIRCLE`, `ARC`, `LINE`, and degree-3 `SPLINE` (or optional flattened `LWPOLYLINE`), plus shared-edge deduplication for laser/CNC cutting |
| **PNG** | High-DPI clean rasterization (`1x`–`8x` or custom scale) via `resvg` & `tiny-skia` |

### Interactive Studio UI (`web/`)
- Drag & drop, file upload, clipboard paste (`Ctrl/Cmd+V`), and 4 built-in benchmark samples
- Synchronized pan & zoom (`15%`–`3200%`) with **Split Curtain**, **Side-by-Side**, **Vector Only**, and **Vector Graph** modes + canvas backdrop switcher
- Preset selector (`Logo / Icon`, `Illustration`, `Photo`, `Black & White`, `CAD / Laser`)
- Live debounced re-rendering with an immediate non-blocking busy indicator and elapsed timer
- Interactive color palette editor, geometry/curve/stacking controls, live metrics bar, and export modal

---

## Architecture

```text
vectoryzer/
├── Cargo.toml                  # Rust 2024 workspace
├── LICENSE                     # MIT License
├── crates/
│   ├── vectoryzer-core/        # Pure Rust vectorization engine & exporters
│   │   └── src/
│   │       ├── color.rs        # sRGB ↔ Linear RGB ↔ Oklab + Vec2
│   │       ├── config.rs       # Presets & VectorizeConfig
│   │       ├── preprocess.rs   # De-haloing, background removal, Oklab bilateral filter
│   │       ├── quantize.rs     # Interior palette discovery, K-means++/Auto-K, AA de-blending
│   │       ├── segment.rs      # 4-connected labeling & speckle absorption
│   │       ├── graph.rs        # Planar Vector Graph, EdgeChains, Junctions & loop stitching
│   │       ├── subpixel.rs     # Sub-pixel AA shift & bounded Taubin fairing
│   │       ├── corners.rs      # Multi-scale corner detection
│   │       ├── fit.rs          # Lines, Circular Arcs, Quadratic & Cubic Bézier fitting
│   │       ├── primitives.rs   # Circle, Ellipse & RoundedRect recognition
│   │       ├── document.rs     # VectorDocument & VectorMetrics
│   │       ├── quality.rs      # resvg-based PSNR, SSIM, RMSE & pixel match evaluation
│   │       └── export/         # svg.rs, pdf.rs, eps.rs, dxf.rs, png.rs
│   └── vectoryzer-cli/         # CLI binary & Hyper 1.x HTTP Studio server
│       └── src/
│           ├── main.rs         # convert, serve, benchmark subcommands
│           ├── samples.rs      # 4 programmatic anti-aliased benchmark rasters
│           └── server.rs       # REST API + multipart upload + static SPA server
├── web/                        # Vite + React 19 + TypeScript Studio UI
└── docs/screenshots/           # Studio & demo screenshots
```

---

## Benchmarks

Measured with `./target/release/vectoryzer benchmark` on built-in anti-aliased test rasters:

| Sample | Size | Time (ms) | Colors | Regions | Segments | Primitives | PSNR (dB) | SSIM | Pixel Acc |
| :--- | :---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `geometric-logo` | 360×360 | 22.2 | 4 | 5 | 50 | 3 | 33.62 | 0.9890 | 98.47% |
| `botanical-badge` | 400×360 | 24.9 | 7 | 10 | 63 | 1 | 29.57 | 0.9833 | 98.04% |
| `typography-icon` | 360×360 | 10.3 | 4 | 5 | 81 | 0 | 33.48 | 0.9909 | 98.51% |
| `sunset-landscape` | 480×320 | 21.9 | 7 | 14 | 71 | 3 | 39.23 | 0.9872 | 99.27% |

---

## Quick Start

### Prerequisites
- **Rust** (1.85+ / Edition 2024) & Cargo
- **Node.js** (20+) & npm (for building the Web Studio frontend)

### 1. Build the Rust Engine & CLI

```bash
git clone https://github.com/Serpo-Technology/vectoryzer.git
cd vectoryzer
cargo build --release
```

Run the test suite and built-in benchmark:

```bash
cargo test --workspace
./target/release/vectoryzer benchmark
```

### 2. Build the Web Studio UI

```bash
cd web
npm install
npm run build
cd ..
```

### 3. Launch the Studio Web App

```bash
./target/release/vectoryzer serve --host 127.0.0.1 --port 3000 --web-dir web/dist
```

Open [http://127.0.0.1:3000](http://127.0.0.1:3000) in your browser.

For frontend hot-reload during development, run the backend on port `3000` and start Vite dev server (`npm run dev` inside `web/`), which proxies `/api` to `127.0.0.1:3000`.

---

## CLI Reference

```text
vectoryzer <COMMAND>
  convert     Convert a raster image to SVG, PDF, EPS, DXF, or PNG
  serve       Start the Vectoryzer Studio HTTP server & Web UI
  benchmark   Run accuracy & speed benchmark across all built-in sample images
```

### `vectoryzer convert` Options

| Flag | Description | Default |
| :--- | :--- | :--- |
| `<INPUT>` | Input raster image (`PNG`, `JPEG`, `WebP`, `GIF`, `BMP`, `TIFF`, `ICO`) | required |
| `-o, --output <PATH>` | Output file path | required |
| `-f, --format <FMT>` | `svg`, `pdf`, `eps`, `dxf`, or `png` | inferred from extension |
| `-p, --preset <NAME>` | `logo`, `illustration`, `photo`, `bw`, or `cad` | `logo` |
| `--colors <N\|auto>` | Max palette colors or `auto` | preset default |
| `--speckle <N>` | Minimum speckle pixel area to retain | preset default |
| `--tolerance <PX>` | Curve fitting tolerance in pixels | preset default |
| `--corner <DEG>` | Corner detection angle threshold in degrees | preset default |
| `--gap-filler` / `--no-gap-filler` | Enable or disable internal shared-edge gap filler | preset default |
| `--stacked` | Use back-to-front stacked layering instead of cut-outs | off |
| `--remove-bg` | Auto-remove border-connected uniform background | off |
| `--scale <FLOAT>` | Scale multiplier when exporting `png` | `2.0` |

### Examples

```bash
# High-precision SVG logo trace
./target/release/vectoryzer convert logo.png -o logo.svg --preset logo

# Illustration with transparent border background removal
./target/release/vectoryzer convert artwork.webp -o artwork.svg --preset illustration --remove-bg

# CAD / laser-cutter DXF with single shared cut lines
./target/release/vectoryzer convert blueprint.png -o cut.dxf --preset cad

# Print-ready PDF & 4x scaled clean PNG
./target/release/vectoryzer convert emblem.png -o emblem.pdf --preset logo
./target/release/vectoryzer convert emblem.png -o emblem_4x.png --scale 4
```

---

## HTTP API Reference

| Method & Path | Description |
| :--- | :--- |
| `GET /api/health` | Health check (`{"status":"ok","version":"0.1.0"}`) |
| `GET /api/samples` | List built-in benchmark samples and recommended presets |
| `GET /api/samples/:id/image` | Fetch PNG bytes for a sample |
| `POST /api/sessions` | Create a tracing session from `multipart/form-data` (`file`), raw image body, or `?sample=<id>` |
| `GET /api/sessions/:id/original` | Fetch the normalized original PNG for a session |
| `POST /api/sessions/:id/vectorize` | Trace session image with JSON `VectorizeConfig`; returns SVG, wireframe SVG, palette, and metrics |
| `POST /api/sessions/:id/export` | Export `svg`, `pdf`, `eps`, `dxf`, or `png` from the cached `VectorDocument` |

---

## License

Licensed under the [MIT License](LICENSE). Copyright (c) 2026 Serpo Technology.
