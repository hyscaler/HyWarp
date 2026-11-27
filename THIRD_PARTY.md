# Third-party notices

## shadcn-admin

The frontend (`frontend/`) is derived from [shadcn-admin](https://github.com/satnaing/shadcn-admin) by Sat Naing, under the MIT license. Its notice is kept in `frontend/LICENSE`.

## Rust and npm dependencies

Release binaries link Rust crates under permissive licenses only; `deny.toml` lists the licenses allowed and CI enforces it with `cargo deny check licenses`. The release job publishes a CycloneDX SBOM next to each archive with every crate, its version and license. The frontend bundle's npm dependencies are listed in `frontend/package-lock.json`.
