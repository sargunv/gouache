import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

import { iconId, POIS } from "./pois.ts";
import {
  BOX,
  INTERSTATE,
  PILL,
  SCALE,
  type Stretchable,
  US_HIGHWAY,
} from "./shields.ts";
import type { Theme } from "./theme.ts";

// The sprite: POI icons (a white glyph on a circle of the category's color),
// the route shields (shields.ts), and small marks. Built from Maki and Temaki (CC0) with
// spreet, at 1x and 2x.

const require = createRequire(import.meta.url);

function glyphSvg(glyph: string): string {
  const [set, name] = glyph.split(":");
  const root =
    set === "maki"
      ? join(dirname(require.resolve("@mapbox/maki/package.json")), "icons")
      : join(
          dirname(require.resolve("@rapideditor/temaki/package.json")),
          "icons",
        );
  return readFileSync(join(root, `${name}.svg`), "utf8");
}

/** The inside of an SVG, and its viewBox size. */
function inner(svg: string): { body: string; size: number } {
  const viewBox = /viewBox="([\d.\s-]+)"/
    .exec(svg)?.[1]
    ?.split(/\s+/)
    .map(Number);
  const size = viewBox?.[2] ?? 15;
  const body = svg
    .replace(/^[\s\S]*?<svg[^>]*>/, "")
    .replace(/<\/svg>\s*$/, "");
  return { body, size };
}

function poiIcon(glyph: string, color: string): string {
  const { body, size } = inner(glyphSvg(glyph));
  const d = 21;
  const g = 12.5;
  const scale = g / size;
  const offset = (d - g) / 2;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${d}" height="${d}" viewBox="0 0 ${d} ${d}">
<circle cx="${d / 2}" cy="${d / 2}" r="${d / 2 - 0.5}" fill="${color}" stroke="#ffffff" stroke-width="1"/>
<g transform="translate(${offset} ${offset}) scale(${scale})" fill="#ffffff">${body}</g>
</svg>`;
}

function dot(color: string): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9" viewBox="0 0 9 9">
<circle cx="4.5" cy="4.5" r="3.6" fill="${color}" stroke="#ffffff" stroke-width="1.2"/>
</svg>`;
}

function peak(color: string): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="10" height="9" viewBox="0 0 10 9">
<path d="M5 1 L9 8 L1 8 Z" fill="${color}" stroke="#ffffff" stroke-width="1" stroke-linejoin="round"/>
</svg>`;
}

/** A stretchable shield: a rounded box or a pill, outlined. */
function stretchable(
  { width, height, radius }: Stretchable,
  fill: string,
  stroke: string,
): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
<rect x="0.75" y="0.75" width="${width - 1.5}" height="${height - 1.5}" rx="${radius - 0.75}" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>
</svg>`;
}

/** A 17-pixel-high shield of OSM Bright's, `width` wide, drawn at SCALE. */
function shaped(width: number, body: string): string {
  const w = width * SCALE;
  const h = 17 * SCALE;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${width} 17">
${body}
</svg>`;
}

function interstate(
  { width, outline, face }: { width: number; outline: string; face: string },
  mark: string,
  fill: string,
): string {
  return shaped(
    width,
    `<path d="${outline}" fill="${mark}"/><path d="${face}" fill="${fill}"/>`,
  );
}

function usHighway(
  { width, outline }: { width: number; outline: string },
  mark: string,
  fill: string,
): string {
  return shaped(
    width,
    `<path d="${outline}" fill="${fill}" stroke="${mark}" stroke-width="1" stroke-linejoin="round"/>`,
  );
}

export function buildSprite(
  theme: Theme,
  outDir: string,
  work: string,
): string {
  rmSync(work, { recursive: true, force: true });
  const svgs = join(work, "svg");
  const stage = join(work, "out");
  mkdirSync(svgs, { recursive: true });
  mkdirSync(stage, { recursive: true });
  const write = (id: string, svg: string) =>
    writeFileSync(join(svgs, `${id}.svg`), svg);

  for (const kind of Object.values(POIS)) {
    write(iconId(kind), poiIcon(kind.glyph, theme.poi[kind.category]));
  }
  write("poi-maki-airport-transit", poiIcon("maki:airport", theme.poi.transit));
  write("poi-dot", dot(theme.poi.default));
  write("peak", peak(theme.color.labelPeak));
  const c = theme.color;
  write("shield", stretchable(BOX, c.shield, c.shieldOutline));
  write("shield-us-state", stretchable(PILL, c.shield, c.shieldOutline));
  write(
    "shield-us-interstate",
    interstate(INTERSTATE.narrow, c.shieldMark, c.shield),
  );
  write(
    "shield-us-interstate-wide",
    interstate(INTERSTATE.wide, c.shieldMark, c.shield),
  );
  write(
    "shield-us-highway",
    usHighway(US_HIGHWAY.narrow, c.shieldMark, c.shield),
  );
  write(
    "shield-us-highway-wide",
    usHighway(US_HIGHWAY.wide, c.shieldMark, c.shield),
  );

  const hash = createHash("sha256");
  const suffixes = ["", "@2x"] as const;
  for (const [ratio, suffix] of [
    [1, ""],
    [2, "@2x"],
  ] as const) {
    const target = join(stage, `gouache${suffix}`);
    execFileSync(
      "spreet",
      ["--ratio", String(ratio), "--unique", svgs, target],
      {
        stdio: "inherit",
      },
    );
    // spreet has no way to mark a stretchable image, so the stretchable
    // shields' stretch zones and content boxes go into the index here.
    const index = JSON.parse(readFileSync(`${target}.json`, "utf8"));
    for (const [id, { width, height, radius }] of [
      ["shield", BOX],
      ["shield-us-state", PILL],
    ] as const) {
      const entry = index[id];
      if (!entry) continue;
      const r = radius * ratio;
      const w = width * ratio;
      const h = height * ratio;
      entry.stretchX = [[r, w - r]];
      entry.stretchY = [[Math.min(r, h / 2 - 1), Math.max(h - r, h / 2 + 1)]];
      entry.content = [r, ratio * 2, w - r, h - ratio * 2];
    }
    const json = JSON.stringify(index);
    writeFileSync(`${target}.json`, json);
    hash.update(json);
    hash.update(readFileSync(`${target}.png`));
  }

  // Content-hash the sprite files so a browser or CDN never pairs a new
  // style.json with a cached sprite from an earlier build.
  const name = `gouache.${hash.digest("hex").slice(0, 12)}`;
  rmSync(outDir, { recursive: true, force: true });
  mkdirSync(outDir, { recursive: true });
  for (const suffix of suffixes) {
    for (const ext of [".json", ".png"]) {
      renameSync(
        join(stage, `gouache${suffix}${ext}`),
        join(outDir, `${name}${suffix}${ext}`),
      );
    }
  }
  return `sprites/${name}`;
}
