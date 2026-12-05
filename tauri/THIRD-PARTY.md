# Third-party notices

The source code added under `tauri/` is distributed under the MIT license found at the repository root. This file summarizes the principal third-party components; it is not a substitute for the license texts distributed with the Rust crates or system packages.

## Direct Rust dependencies

| Component | Version / requirement | License |
| --- | --- | --- |
| Tauri | 2.8.5 | Apache-2.0 OR MIT |
| tauri-build | 2.5.2 | Apache-2.0 OR MIT |
| tauri-runtime / tauri-runtime-wry / tauri-utils | pinned 2.8 compatibility line | Apache-2.0 OR MIT |
| tauri-plugin-single-instance | 2.x | Apache-2.0 OR MIT |
| serde / serde_json | 1.x | MIT OR Apache-2.0 |
| chrono | 0.4 | MIT OR Apache-2.0 |
| reqwest | 0.12 | MIT OR Apache-2.0 |
| sha2 | 0.10 | Apache-2.0 OR MIT |
| atomic-write-file | 0.3.1 | BSD-3-Clause |
| uuid | 1.x | Apache-2.0 OR MIT |
| open | 5.x | MIT |
| libc | 0.2 | MIT OR Apache-2.0 |
| interprocess | 2.x (Windows source compatibility only) | MIT OR Apache-2.0 |
| Tokio / tokio-rustls / Rustls | workspace service and media runtimes | MIT OR Apache-2.0 |
| zbus | 4.x (Linux MPRIS) | MIT OR Apache-2.0 |
| regex / mailparse / tempfile / dirs / url | portable service helpers | see each crate's distributed license text |

The complete transitive dependency set and exact versions are recorded in `Cargo.lock`. Notable transitive components include Wry/WebKitGTK bindings, GTK/GIO/Pango bindings, Tokio, Hyper, Rustls, ring, url, and image/icon codecs. Their crates contain their own license and notice files.

## System components

- **WebKitGTK** is dynamically linked on Linux and is licensed under LGPL-2.1-or-later / BSD-style component licenses depending on the subsystem.
- **GTK, GLib, GIO, Pango, Cairo, librsvg and libayatana-appindicator** retain their respective LGPL / system package licenses.
- macOS builds use Apple WebKit and system frameworks under the applicable Apple licenses.

Packaged installers must preserve any notices required by the applicable distribution and bundled tools. No Windows N.E.K.O DLL, C# application, or proprietary media/notification component is redistributed by this workspace.
