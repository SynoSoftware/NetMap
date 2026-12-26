# Runtime assets

These files are tracked, and packaging without `-Scaffold` requires them:

- `world.bin`: copied unchanged from the documented TinyTorrent2 source; its
  recorded hash is retained in the porting guide.
- `country.mmdb`: DB-IP Country Lite of October 2026, unpacked and otherwise
  unchanged. It serves until NetMap has city data, so its age matters little.
- `Attribution.md`: actual source revisions, applicable notices and attribution
  links.

City data is not an asset. NetMap downloads it to the person's profile. Follow
[Porting](../docs/agents/porting.md#reference-inspected) and the
[distribution contract](../docs/plans/rust-map.md#distribution-and-saved-data).
