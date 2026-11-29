import init, { createIonosphere as create } from './ions_web.js';

let loaded;

/** Draws an ionosphere on the canvas with the id `canvasId`: call `start()` on it to set it going. */
export async function createIonosphere(canvasId, config) {
    loaded ??= init();
    await loaded;
    return create(canvasId, config);
}
