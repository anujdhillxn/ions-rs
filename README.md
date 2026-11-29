# ions-rs

Charged particles that attract, repel, trail and link up: a page background, and a lock screen.
Red and blue particles drift across the screen; alike charges push apart, opposite ones pull
together, and the cursor carries a charge of its own. Everything is drawn on the GPU.

| Crate | What it is |
|---|---|
| `crates/ions` | The simulation, and the shapes each frame draws |
| `crates/ions-gpu` | Draws a frame with wgpu: Vulkan natively, WebGPU or WebGL 2 in a browser |
| `crates/ions-web` | The npm package, `ions-rs` |
| `crates/ions-saver` | The animation for xsecurelock, GNOME's lock screen on X11 |

## On a page

```bash
npm install ions-rs
```

```ts
import { createIonosphere } from 'ions-rs';

const ions = await createIonosphere('canvasId', {
    background: getComputedStyle(document.body).backgroundColor,
    trailLength: 30,
    connectionReach: 200,
    cursorCharge: 1, // -1, 0 or 1
    cursorRadius: 50,
});
ions.start();
ions.updateConfig({ cursorCharge: -1 }); // any of the fields
ions.stop();
ions.destroy(); // stops and lets go of the canvas
```

Every field is optional. The canvas is drawn at the screen's pixel density and sized by its CSS
box, so give it one (e.g. `position: fixed; inset: 0; width: 100%; height: 100%`). With Vite, add
`optimizeDeps: { exclude: ['ions-rs'] }` so the package's `.wasm` stays beside it.

## Building

```bash
cargo test --workspace && cargo clippy --workspace --all-targets
scripts/build-web.sh   # the npm package, into pkg/: needs the wasm32-unknown-unknown target and wasm-bindgen-cli
```

`crates/ions-web/demo.html` shows the package: build it, run `python3 -m http.server` here and open
`/crates/ions-web/demo.html`. `cargo run -p ions-saver` opens the animation in a window.

## License

MIT
