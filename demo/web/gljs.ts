// The map on MapLibre GL JS, which the page imports only for `engine=gljs`.
// Its own controls are off: the page has its own.

import "maplibre-gl/dist/maplibre-gl.css";
import {
  addProtocol,
  Map as GlMap,
  setWorkerUrl,
  type StyleSpecification,
} from "maplibre-gl";
// GL JS finds its worker beside its own module, which a bundle moves.
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url";
import { Protocol } from "pmtiles";

import {
  cameraOptions,
  type MapEngine,
  type StartOptions,
  styleInfo,
} from "./engine.ts";

setWorkerUrl(workerUrl);
// The low-zoom land cover is a PMTiles archive, which mln-rs reads itself.
addProtocol("pmtiles", new Protocol().tile);

// Style spec 27.4 properties that maplibre-gl 6.22 doesn't implement yet and
// rejects during style load / layer construction. Strip them for GL JS so the
// engine toggle renders everything GL JS supports.
const UNSUPPORTED_LIGHT = new Set(["shadow-intensity"]);
const UNSUPPORTED_EXTRUSION_PAINT = new Set([
  "fill-extrusion-roof-color",
  "fill-extrusion-ambient-occlusion-wall-intensity",
  "fill-extrusion-ambient-occlusion-wall-radius",
  "fill-extrusion-ambient-occlusion-ground-intensity",
  "fill-extrusion-ambient-occlusion-ground-radius",
]);

function stripUnsupported(next: StyleSpecification): StyleSpecification {
  const copy = structuredClone(next);
  if (copy.light) {
    for (const key of UNSUPPORTED_LIGHT) {
      Reflect.deleteProperty(copy.light, key);
    }
  }
  for (const layer of copy.layers) {
    if (layer.type !== "fill-extrusion" || !layer.paint) continue;
    for (const key of UNSUPPORTED_EXTRUSION_PAINT) {
      Reflect.deleteProperty(layer.paint, key);
    }
  }
  return copy;
}

export function startGlJs({
  container,
  style,
  camera,
  on,
}: StartOptions): MapEngine {
  const map = new GlMap({
    container,
    style,
    ...cameraOptions(camera),
    maxPitch: 85,
    transformStyle: (_prev, next) => stripUnsupported(next),
    attributionControl: false,
    hash: false,
  });

  let started = performance.now();
  let loading = true;
  const showStyle = (url: string) => {
    started = performance.now();
    loading = true;
    on.status("WebGL2");
    styleInfo(url).then(
      ({ name, attribution }) => {
        on.styleName(name);
        on.attribution(attribution);
      },
      (error: unknown) => console.error(error),
    );
  };
  showStyle(style);
  map.on("idle", () => {
    if (!loading) return;
    loading = false;
    on.status(
      `WebGL2, loaded in ${Math.round(performance.now() - started)} ms`,
    );
    on.loaded();
  });
  map.on("move", () => {
    const { lng, lat } = map.getCenter();
    on.camera([lat, lng, map.getZoom(), map.getBearing(), map.getPitch()]);
  });
  // A tile or an image that failed: the map goes on.
  map.on("error", ({ error }) => console.error(error));

  return {
    setStyle: (url) => {
      map.setStyle(url, {
        transformStyle: (_prev, next) => stripUnsupported(next),
      });
      showStyle(url);
    },
    zoomIn: () => map.zoomIn(),
    zoomOut: () => map.zoomOut(),
    resetNorth: () => map.resetNorthPitch(),
    jumpTo: (camera) => map.jumpTo(cameraOptions(camera)),
  };
}
