#!/usr/bin/env bash
# Writes dist/landcover.pmtiles: the land cover of Protomaps' newest daily
# planet build at zooms 0 to 7, about 12 MB. OpenMapTiles has land cover only
# from zoom 7; this one, classified from ESA WorldCover, colors the land by
# biome below that.
#
# Land cover changes slowly, so an existing file is kept unless --refresh.
# Needs pmtiles (mise) and tippecanoe's tile-join.
set -euo pipefail

if [[ -f dist/landcover.pmtiles && "${1:-}" != --refresh ]]; then
  exit 0
fi

builds=https://build-metadata.protomaps.dev/builds.json
build=$(curl -fsS "$builds" | node -e '
  let s = "";
  process.stdin.on("data", (d) => (s += d));
  process.stdin.on("end", () => console.log(JSON.parse(s).at(-1).key));
')

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
pmtiles extract "https://build.protomaps.com/$build" "$tmp/planet.pmtiles" \
  --maxzoom=7 > /dev/null
mkdir -p dist
tile-join -q -f -l landcover -o dist/landcover.pmtiles "$tmp/planet.pmtiles"
echo "dist/landcover.pmtiles: from $build"
