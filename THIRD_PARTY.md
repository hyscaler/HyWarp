# Third-party notices

## shadcn-admin

The frontend (`frontend/`) is derived from [shadcn-admin](https://github.com/satnaing/shadcn-admin) by Sat Naing, under the MIT license. Its notice is kept in `frontend/LICENSE`.

## DB-IP IP to City Lite

With detailed analytics on and no `GEOIP_DATABASE` of the administrator's, the server downloads the [IP to City Lite](https://db-ip.com/db/download/ip-to-city-lite) database by [DB-IP](https://db-ip.com) at run time; it is not shipped in the release archives. It is licensed under the [Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/). The analytics page credits it with "IP Geolocation by DB-IP", linking to https://db-ip.com, wherever it shows places from it.

## MaxMind GeoLite2 City

With `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY` set, the server downloads [GeoLite2 City](https://dev.maxmind.com/geoip/geolite2-free-geolocation-data) by [MaxMind](https://www.maxmind.com) at run time instead of DB-IP's database; it is not shipped in the release archives. It is used under the [GeoLite End User License Agreement](https://www.maxmind.com/en/geolite2/eula), which each operator accepts when creating their MaxMind account. The analytics page credits it with "This product includes GeoLite Data created by MaxMind, available from https://www.maxmind.com" wherever it shows places from it, and the server deletes a GeoLite2 file 30 days after it was built (docs/DEPLOYMENT.md).

## Rust and npm dependencies

Release binaries link Rust crates under permissive licenses only; `deny.toml` lists the licenses allowed and CI enforces it with `cargo deny check licenses`. The release job publishes a CycloneDX SBOM next to each archive with every crate, its version and license. The frontend bundle's npm dependencies are listed in `frontend/package-lock.json`.

## Natural Earth and world-atlas

The world map's shapes (`frontend/src/assets/world/countries-110m.json`) are [Natural Earth](https://www.naturalearthdata.com/)'s Admin 0 countries at 1:110m, which are in the public domain, as packaged in TopoJSON by [world-atlas](https://github.com/topojson/world-atlas), copyright 2013-2019 Michael Bostock, under the ISC license. The file is keyed by ISO 3166-1 alpha-2 code and leaves out Antarctica.
