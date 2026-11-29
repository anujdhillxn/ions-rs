# ions-rs

Charged particles that attract, repel, trail and link up behind a page, simulated in Rust and drawn
with WebGPU (or WebGL 2 where there's no WebGPU).

```ts
import { createIonosphere } from 'ions-rs';

const ions = await createIonosphere('canvasId', {
    background: getComputedStyle(document.body).backgroundColor,
    trailLength: 30,        // past positions drawn behind each particle
    connectionReach: 200,   // how far lines between particles reach, in CSS pixels
    cursorCharge: 1,        // -1, 0 or 1: the cursor pushes its charge away and pulls the other in
    cursorRadius: 50,       // the circle around the cursor no particle enters
});
ions.start();
ions.updateConfig({ cursorCharge: -1 });
ions.stop();
ions.destroy();
```

Every field is optional. Give the canvas a CSS size: it's drawn at the screen's pixel density. With
Vite, add `optimizeDeps: { exclude: ['ions-rs'] }` so the `.wasm` stays beside the module.

Source: https://github.com/anujdhillxn/ions-rs
