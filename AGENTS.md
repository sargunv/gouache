# Gouache

A MapLibre style for OpenFreeMap's OpenMapTiles vector tiles, with its own
fonts, sprite, terrain shading and bathymetry, and a demo page that runs it on
mln-rs in the browser.

## Project map

- `src/`: the style generator (TypeScript, run by Node directly).
  - `theme.ts`: the design tokens. `layers/`: the layers, by subject.
  - `expr.ts`: expression helpers. `lint.ts`: the no-pop check.
  - `sprite.ts`, `pois.ts`: the sprite, from Maki and Temaki icons.
- `fonts/fonts.json`, `scripts/fonts.py`: the fonts and their glyph build.
- `scripts/landcover.sh`: the low-zoom land cover, `dist/landcover.pmtiles`,
  extracted from a Protomaps planet build.
- `demo/`: the demo page (demo/README.md).
- `dist/`: the built style, sprite, glyphs and land cover. `site/`: the built
  demo.

## Commands

- `mise run build`: build `dist/` (glyphs only when the fonts change, land cover
  only when it's missing; `mise run landcover -- --refresh` updates it).
  `GOUACHE_BASE_URL` sets where the sprite, glyphs and land cover are served
  from.
- `demo/build.sh [--release]`, then `pnpm -C demo dev`: the demo, with the style
  beside it. `?engine=gljs` or `?engine=orbis` draws it with GL JS or Orbis.
  `demo/orbis.sh` (which `build.sh` runs) builds the pinned Orbis commit in
  `.cache/orbis`, on Orbis's own Rust toolchain.
- `mise run check`, `mise run fix`: formatters and linters.

## Invariants

- Nothing pops in or out: a layer is invisible at its minzoom and maxzoom, and a
  feature class fades or grows in from the zoom where OpenMapTiles first has it.
  `lint.ts` checks the layer half.
- Land cover is multiplied over the hillshade with `fill-layer-blend`, in two
  layers that cross-fade from zoom 7 to 9: biomes, then OpenMapTiles' land
  cover. mln-rs renders layer blends; GL JS and MapLibre Native draw them
  normally. Each blended layer draws offscreen, so keep them few.
