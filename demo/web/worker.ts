// A tile workers' Web Worker (tile-worker.ts) on the module that draws with
// WebGPU.

import * as wasm from "./pkg/gouache_demo.js";
import { serve } from "./tile-worker.ts";

serve(wasm);
