# Distribution notices

`Goz-MIT.txt` covered the Settings window and its word search, adapted from Goz.
NetMap no longer has that window.

`windows-rs-MIT.txt` carries the MIT notice for Microsoft's `windows` crate and
its Windows binding support crates. Keep this directory in packaged builds.
Add each dependency/asset's applicable notice when it becomes part of the
distributed application. Build-only tools are not runtime frameworks.

`TinyTorrent2-MPL-2.0.txt` covers the translated geography, viewport and renderer sources.
The rest of NetMap is under the same licence. Its source is at
[SynoSoftware/NetMap](https://github.com/SynoSoftware/NetMap).
The bundled map geography has its provenance in `assets/Attribution.md`;
`DB-IP.txt` covers the bundled country data and the city data that NetMap downloads.
NetMap draws its text and icons with fonts that are part of Windows and ships no
font of its own.

The versioned text files retain notices for MMDB/mapping/gzip dependencies and
their runtime support crates. Their exact versions come from Cargo.lock. MIT
is selected for dual MIT/Apache crates and 0BSD for adler2; maxminddb uses ISC.
