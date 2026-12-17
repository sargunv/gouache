import type { Json } from "./expr.ts";
import { BIOMES, DEM, type Layer, OMT, SEA } from "./layer.ts";
import { boundaries } from "./layers/boundaries.ts";
import { buildings } from "./layers/buildings.ts";
import { labels } from "./layers/labels.ts";
import { land } from "./layers/land.ts";
import { roads } from "./layers/roads.ts";
import { water } from "./layers/water.ts";
import type { Theme } from "./theme.ts";

/** The whole style for `theme`, with its sprite and glyphs under `base`. */
export function style(
  theme: Theme,
  base: string,
  spritePath = "sprites/gouache",
): Record<string, Json> {
  const roadLayers = roads(theme);
  const layers: Layer[] = [
    ...land(theme),
    // Tunnels below the water, so one under a river doesn't read as a bridge.
    ...roadLayers.filter((layer) => layer.id === "road-tunnel"),
    ...water(theme),
    ...roadLayers.filter((layer) => layer.id !== "road-tunnel"),
    ...buildings(theme),
    ...boundaries(theme),
    ...labels(theme),
  ];
  return {
    version: 8,
    name: theme.name,
    center: [0, 30],
    zoom: 2,
    sources: {
      [OMT]: {
        type: "vector",
        url: "https://tiles.openfreemap.org/planet",
        attribution:
          '<a href="https://openfreemap.org" target="_blank">OpenFreeMap</a> <a href="https://www.openmaptiles.org/" target="_blank">&copy; OpenMapTiles</a> Data from <a href="https://www.openstreetmap.org/copyright" target="_blank">OpenStreetMap</a>',
      },
      [DEM]: {
        type: "raster-dem",
        tiles: ["https://tiles.mapterhorn.com/{z}/{x}/{y}.webp"],
        tileSize: 512,
        maxzoom: 12,
        encoding: "terrarium",
        attribution:
          '<a href="https://mapterhorn.com/attribution" target="_blank">&copy; Mapterhorn</a>',
      },
      // OpenMapTiles has land cover only from zoom 7; below that, biomes
      // classified from ESA WorldCover, which scripts/landcover.sh extracts
      // from a Protomaps planet build.
      [BIOMES]: {
        type: "vector",
        url: `pmtiles://${base}landcover.pmtiles`,
        attribution:
          '<a href="https://protomaps.com" target="_blank">Protomaps</a> <a href="https://esa-worldcover.org" target="_blank">&copy; ESA WorldCover</a>',
      },
      // Mapterhorn is land only; Mapzen's terrain tiles have the sea floor.
      // Depth reads at ocean scale only, so a coarse zoom is enough.
      [SEA]: {
        type: "raster-dem",
        tiles: [
          "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png",
        ],
        tileSize: 256,
        maxzoom: 7,
        encoding: "terrarium",
        attribution:
          '<a href="https://github.com/tilezen/joerd/blob/master/docs/attribution.md" target="_blank">Mapzen terrain tiles</a>',
      },
    },
    sprite: `${base}${spritePath}`,
    glyphs: `${base}fonts/{fontstack}/{range}.pbf`,
    projection: { type: "globe" },
    terrain: {
      source: DEM,
      exaggeration: 1.1,
    },
    light: {
      anchor: "map",
      position: [1.15, 210, 50],
      color: theme.color.light,
      intensity: theme.lightIntensity,
      // Buildings cast shadows on the street and on each other.
      "shadow-intensity": theme.shadowIntensity,
    },
    sky: {
      "sky-color": theme.color.sky,
      "horizon-color": theme.color.horizon,
      "fog-color": theme.color.land,
      "sky-horizon-blend": 0.7,
      "horizon-fog-blend": 0.8,
      "fog-ground-blend": 0.95,
      "atmosphere-blend": 0,
    },
    layers: layers.map((layer) => toJson(layer)),
  };
}

function toJson(layer: Layer): Json {
  const out: Record<string, Json> = {};
  for (const [key, value] of Object.entries(layer)) {
    if (value !== undefined) out[key] = value;
  }
  return out;
}
