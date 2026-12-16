# Gouache

A map style for [OpenFreeMap](https://openfreemap.org)'s vector tiles: saturated
land and water with terrain shading and ocean depth at low zoom, and a calm,
near-white city with sunlit 3D buildings up close.

Demo: https://code.sargunv.dev/gouache/

Style: `https://code.sargunv.dev/gouache/style.json`

Gouache is made for [mln-rs](https://github.com/louwers/mln-rs) and the newest
style spec features it renders: land cover multiplied over the shaded relief
with `fill-layer-blend`, and buildings with roof colors, ambient occlusion and
the sun's shadows. MapLibre GL JS and MapLibre Native draw what they support and
skip the rest; without the blend, the land cover hides the terrain shading under
it.

## Building

```sh
mise install             # and tippecanoe, for the land cover
mise run build           # the style, sprite, glyphs and land cover, into dist/
demo/build.sh --release  # the demo page, into site/
pnpm -C demo dev         # or serve the demo from its sources
```

## Data and assets

- Map data: [OpenMapTiles](https://openmaptiles.org) by OpenFreeMap, from
  [OpenStreetMap](https://www.openstreetmap.org/copyright).
- Biomes at low zoom: [ESA WorldCover](https://esa-worldcover.org), as
  classified in [Protomaps](https://protomaps.com)' planet builds.
- Terrain: [Mapterhorn](https://mapterhorn.com/attribution). Ocean depth:
  [Mapzen terrain tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md).
- Fonts: Mona Sans and Noto Sans (SIL Open Font License).
- Icons: [Maki](https://github.com/mapbox/maki) and
  [Temaki](https://github.com/rapideditor/temaki) (CC0).
- US route shield shapes:
  [OSM Bright](https://github.com/openmaptiles/osm-bright-gl-style) by MapTiler
  and OpenMapTiles contributors (CC-BY 4.0).

## License

BSD 3-Clause (LICENSE). The data, fonts and icons above keep their own licenses.
