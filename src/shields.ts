// Route shields, by OpenMapTiles' `network`. The US shields' shapes are OSM
// Bright's (CC-BY 4.0, by MapTiler and OpenMapTiles contributors), in the
// theme's colors: the Interstate and US highway shields at a fixed size, for
// up to two digits and a wider one for three; state routes on a pill and
// every other road on a box, both of which stretch around the ref.

/** Shield images are drawn this much larger than OSM Bright's. */
export const SCALE = 1.15;

/** A stretchable shield: its image size and corner radius. */
export interface Stretchable {
  width: number;
  height: number;
  radius: number;
}

export const BOX: Stretchable = { width: 20, height: 18, radius: 4 };
export const PILL: Stretchable = { width: 22, height: 16, radius: 8 };

/** OSM Bright's Interstate shield: an outline, and the face inside it. */
export const INTERSTATE = {
  narrow: {
    width: 17,
    outline:
      "m1.5,1 c-5,12 5,15.5 7,16 2,-0.5 12,-4 7,-16 -2,1 -5,1 -7,0 -2,1 -5,1 -7,0 z",
    face: "m1.5,4 c4,-0.5 10,-0.5 14,0 1.5,5.5 -1,10 -7,12 C2.5,14 0,9.5 1.5,4 z",
  },
  wide: {
    width: 21,
    outline:
      "m1,1 c-3.5,12 6.5,15.5 9.5,16 3,-0.5 13,-4 9.5,-16 C18,2 12.5,2 10.5,1 8.5,2 3,2 1,1 z",
    face: "m1.5,4 c4,-0.5 14,-0.5 18,0 1,5.5 -2.5,10 -9,12 C4,14 0.5,9.5 1.5,4 z",
  },
};

/** OSM Bright's US highway shield, outlined. */
export const US_HIGHWAY = {
  narrow: {
    width: 17,
    outline:
      "M3.5 1 L0.5 3.5 C1 4 2.5 5 1.5 7 C0.5 9 0 12 2 14 C4.5 16.5 7.5 14.5 8.5 16.5 C9.5 14.5 12.5 16.5 15 14 C17 12 16.5 9 15.5 7 C14.5 5 16 4 16.5 3.5 L13.5 1 C11.5 2 11 3 8.5 1 C6 3 5.5 2 3.5 1 z",
  },
  wide: {
    width: 21,
    outline:
      "m3.5,1 -3,2.5 c0.5,0.5 2,1.5 1,3.5 -1,2 -1.5,5 0.5,7 2.5,2.5 7.5,0.5 8.5,2.5 1,-2 6,0 8.5,-2.5 2,-2 1.5,-5 0.5,-7 -1,-2 0.5,-3 1,-3.5 L17.5,1 c-2,1 -4.5,2 -7,0 -2.5,2 -5,1 -7,0 z",
  },
};

/** The networks whose shields have a sign's shape. */
export const SHAPED = ["us-interstate", "us-highway"];
