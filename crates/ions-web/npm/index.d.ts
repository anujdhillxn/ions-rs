import type { Ionosphere, IonsConfig } from './ions_web.js';

export type { Ionosphere, IonsConfig };

/** Draws an ionosphere on the canvas with the id `canvasId`: call `start()` on it to set it going. */
export function createIonosphere(canvasId: string, config?: IonsConfig): Promise<Ionosphere>;
