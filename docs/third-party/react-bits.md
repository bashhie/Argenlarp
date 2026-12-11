# React Bits native adaptations

Source reviewed: [DavidHDev/react-bits](https://github.com/DavidHDev/react-bits/tree/c58b18c20c0ef0e22a22b01fec3ae2ff59f5d5e3), commit `c58b18c20c0ef0e22a22b01fec3ae2ff59f5d5e3`.

The F10 interface uses its existing GDI bitmap and D3D12 compositor. Its native
adaptations are application code, not a redistributed component library.
No React, GSAP, icon package, WebView or WebGL dependency is added.

| Reviewed TypeScript/plain CSS source under `src/ts-default/` | Integrated behavior |
| --- | --- |
| `Animations/AnimatedContent` (GSAP; distance, scale, opacity, reduced motion) | 200 ms menu transform and 180 ms section reveal in `overlay/motion.rs` and the existing overlay shader |
| `Animations/FadeContent` (GSAP; fade, exit, cleanup) | Interruptible 160 ms close; retained bitmap removed on completion; painter stops immediately |
| `Components/AnimatedList` (React, Hugeicons; arrow navigation, scrolling, selection ring) | Shared scroll/focus geometry; 160 ms moving focus rail, no delayed input |
| `Animations/GlareHover` (React/plain CSS; bounded diagonal sweep, focus, reduced motion) | Short focus-triggered sheen; stops at 160 ms; no perpetual loop |
| `Components/SpotlightCard` (React/plain CSS; radial falloff, focus, border) | Subtle radial focus light and restrained rounded card borders |
| `TextAnimations/GradientText` (React/plain CSS; palette, reduced motion) | Static native gradient brand lettering; avoids a continuous animation |

The Rust implementations live in `crates/larp-gpu/src/overlay/motion.rs`,
`crates/larp-gpu/src/overlay.rs`, and `crates/larp-hle/src/settings/look.rs`.
Telemetry numbers are always sampled measurements, without interpolated numbers.
The animation policy is stored as `motion = system | reduced | off` in the
existing `menu_style.ini`; omitted means `system`.

Upstream notice from `LICENSE.md` at the reviewed commit follows.

---

MIT + Commons Clause License Condition v1.0

Copyright (c) 2026 David Haz

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, and distribute the Software **as part of an application, website, or product**, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

## Commons Clause Restriction

You may use this Software, including for any commercial purpose, **so long as you do not sell, sublicense, or redistribute the components themselves-whether alone, in a bundle, or as a ported version.**

The same restriction covers the React Bits tools (Background Studio, Texture Lab, Shape Magic, Center Stage, Sound Lab and any tools added later) and the sounds in the sound library. **You may not sell, sublicense, or redistribute the tools or the sounds themselves, or offer the tools or a substantially similar copy of them as a hosted service-whether alone, in a bundle, or as a ported version.**

What you make with the tools is yours to use. You can use exported code, images, videos, and audio files in any personal or commercial application, website, or product, including paid ones. **You may not sell or redistribute the exports on their own, either individually or as the product itself, such as a sound, texture, background, or template pack.**

## No Warranty

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
