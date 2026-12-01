# Third-party notices

## shadcn-admin

The frontend (`frontend/`) is derived from [shadcn-admin](https://github.com/satnaing/shadcn-admin) by Sat Naing, under the MIT license. Its notice is kept in `frontend/LICENSE`.

## Rust and npm dependencies

Release binaries link Rust crates under permissive licenses only; `deny.toml` lists the licenses allowed and CI enforces it with `cargo deny check licenses`. The release job publishes a CycloneDX SBOM next to each archive with every crate, its version and license. The frontend bundle's npm dependencies are listed in `frontend/package-lock.json`.

## Natural Earth and world-atlas

The world map's shapes (`frontend/src/assets/world/countries-110m.json`) are [Natural Earth](https://www.naturalearthdata.com/)'s Admin 0 countries at 1:110m, which are in the public domain, as packaged in TopoJSON by [world-atlas](https://github.com/topojson/world-atlas), copyright 2013-2019 Michael Bostock, under the ISC license. The file is keyed by ISO 3166-1 alpha-2 code and leaves out Antarctica.
