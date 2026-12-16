# Design editing guide

To add or change what appears on the canvas, edit `design/page.json`. The running editor picks up each save automatically.

Each top-level `frame` is one page of the site, except main components and overlays. The first visible page is the home page.

This guide is long. Through MCP, `get_guide({ section: "list" })` lists its headings (and those of the project's guidelines), and `get_guide({ section: "Review notes" })` returns one section with its sub-sections.

## Format

```json
{ "version": 2, "nodes": [] }
```

Besides `nodes`, a document may have `pages` (Canvas pages), `tokens`, `theme`, `tokenCollections`, `modes`, and `extended` (Design values and themes), `notes` (Review notes), `reviews` (Versions and review), and `textLint` (Text lint).

Each node:

| Field | Type | Notes |
| --- | --- | --- |
| `id` | string | Required and unique across the whole document |
| `type` | `frame`, `rectangle`, `ellipse`, `text`, `image`, `video`, `lottie`, `rive`, `instance` | Required. `instance` is described under Components; media layers under Video, Lottie, and Rive |
| `name` | string | Label shown in the layers panel |
| `x`, `y`, `width`, `height` | number | Required, in pixels. Top-level nodes use canvas coordinates; others are relative to the parent |
| `style` | object | React inline style values, such as `background`, `color`, `fontSize`, `fontWeight`, `borderRadius`, `boxShadow`, `border` |
| `text` | string | Content of a `text` node |
| `src` | string | `https:` or `data:image/` URL of an `image` node (animated APNG, GIF, and WebP play as is), or the file of a media layer |
| `media` | object | Playback of a `video`, `lottie`, or `rive` layer; see Video, Lottie, and Rive |
| `children` | node array | `frame` nodes, and `instance` nodes for slot content (see Slots) |
| `layout` | object | Makes a `frame` an auto layout stack: `{ "direction": "row", "column", or "grid", "gap": 16, "padding": 16, "align": "start", "justify": "start" }`. `align` is `start`, `center`, or `end`; `justify` also allows `between`. See Extended layout for `columns`, `wrap`, `rowGap`, and per-side padding |
| `widthMode`, `heightMode` | `fixed`, `hug`, `fill` | `fill` works inside a stack. `hug` works on stacks and text |
| `hidden`, `locked` | boolean | Same as the layers panel toggles |
| `link` | object | Opens a page, a section, a website, or an overlay. See Interactions and motion |
| `hover`, `press` | object | While the pointer is over / pressing the layer: `{ "scale": 1.05, "y": -2, "opacity": 0.9, "background": "#222222" }` |
| `appear` | object | `{ "trigger": "load", "preset": "slideUp" }`; the values are the starting state. See Interactions and motion |
| `position`, `pin` | string, object | `sticky`, `fixed`, `absolute`, or `relative` instead of the automatic position; see Interactions and motion |
| `alt` | string | Text alternative of an `image` for screen readers; `""` marks a decorative image. Without it the export reads the layer name. See Checks |
| `ariaLabel` | string | What a screen reader says for a link or button that shows only an icon; exported as `aria-label`. See Checks |
| `lint` | object | Rule settings for this layer and everything inside it, such as `{ "token-color": "off" }`. See Checks and Text lint |
| `pattern` | string | Screen pattern of a frame, such as `step` or `list`, for the pattern rules in `design/check-rules.json`. See Checks |
| `generated` | string | Set by the editor and the MCP tools on a frame they made from the design system (`token-palette`, `component-spec`); not a site page. See Generated frames |
| `generatedFrom`, `generatedHash` | string | On a spec sheet: the main component it shows and a hash of the sheet as it was made. See Generated frames |

## Video, Lottie, and Rive

Like Framer's Video, Lottie, and Rive components, these layers play on the canvas, in the preview, and in the exported site.

```json
{ "id": "hero-video", "type": "video", "x": 0, "y": 0, "width": 640, "height": 360, "src": "https://example.com/hero.mp4", "media": { "poster": "https://example.com/hero.jpg" } }
{ "id": "hero-lottie", "type": "lottie", "x": 0, "y": 0, "width": 200, "height": 200, "src": "https://example.com/spinner.json", "media": { "speed": 1.5 } }
{ "id": "hero-rive", "type": "rive", "x": 0, "y": 0, "width": 400, "height": 300, "src": "https://example.com/car.riv", "media": { "stateMachine": "State Machine 1" } }
```

| Type | `src` | `media` fields |
| --- | --- | --- |
| `video` | `https:` or `data:video/` (MP4, WebM) | `autoplay`, `loop`, `muted`, `controls`, `fit`, `speed`, `poster` |
| `lottie` | `https:` or `data:application/json` (Lottie JSON; convert `.lottie` files to JSON) | `autoplay`, `loop`, `fit`, `speed` |
| `rive` | `https:` or `data:application/octet-stream` (`.riv`) | `autoplay`, `fit`, `artboard`, `stateMachine`, `animation` |

- Everything in `media` is optional: media plays on its own, loops, and video is muted (browsers autoplay only muted video). `controls` defaults to `false`, `speed` to `1`.
- `fit` is `cover`, `contain`, or `fill`; it defaults to `cover` for video and `contain` for Lottie and Rive.
- Rive plays the file's default artboard and animation unless `artboard`, `stateMachine`, or `animation` names one. A state machine reacts to the pointer as in the Rive editor.
- `media` is the same in every breakpoint and variant; change it on the main component, not an instance.
- The exported site loads the Lottie and Rive players from jsDelivr only on pages that use them. Lottie uses the light player, which ignores expressions.
- Embedded `data:` files make `page.json` and the site heavy; prefer `https:` URLs for anything over a few MB.
- Reduced motion pauses autoplay, as with other motion.

## Canvas pages

Like Figma's pages list, a document can split the canvas into pages. The editor shows one page at a time; components and instances work across pages.

```json
{ "version": 2, "pages": [{ "id": "page-characters", "name": "캐릭터" }, { "id": "page-scenario", "name": "시나리오" }], "nodes": [
  { "id": "char-board", "type": "frame", "page": "page-characters", "x": 0, "y": 0, "width": 1280, "height": 900 }
] }
```

- `pages` lists the pages in order, each with a unique `id` and a `name`. Without `pages` there is one page.
- A top-level node names its page with `page`; one without `page` is on the first page. Only top-level nodes take `page`.
- Each page has its own canvas, so top-level coordinates on different pages may overlap. Site pages (top-level frames) from every canvas page are in the exported site.
- When adding a top-level layer for a page the user is working on, set its `page`.

## Components

- A `frame` with `"component": true` is a main component. It stays on the canvas but is not a site page.
- An instance is `{ "type": "instance", "componentId": "<main id>", "x", "y", "width", "height" }` plus optional `widthMode`, `heightMode`, `style` (changes to the instance's root), and `overrides`.
- `overrides` changes layers inside one instance, keyed by the main component's layer id: `{ "card-title": { "text": "Pricing" }, "card-icon": { "hidden": true } }`.
- An override may set `x`, `y`, `width`, `height`, `widthMode`, `heightMode`, `hidden`, `text`, `src`, `style`, and `layout`. A `style` value of `null` removes that property. On a nested instance layer it may also set `componentId` (instance swap) and `values` (that nested instance's variant).
- Edit the main component to change every instance. An instance's `children` are only for slot content.
- A main may have a `description` string, shown in the assets panel and the swap picker.

### Variants (component sets)

- Variants are described by **variant properties**, like Figma's: entries of `props` with `"type": "variant"` and an ordered `values` list, such as `{ "id": "button-prop-size", "name": "Size", "type": "variant", "values": ["Small", "Large"] }`. A main with at least one is a component set.
- The main itself is one variant; its combination is `"values": { "Size": "Small", "State": "Default" }`. A property it leaves out takes that property's first value.
- `variants` lists the other combinations: `{ "id": "button-large", "values": { "Size": "Large", "State": "Default" }, "overrides": {} }`. A property a variant leaves out takes the main's value. No two variants (the main included) may share a combination, and every value must be in its property's `values`.
- Variant `overrides` use the instance override shape, keyed by the main's layer ids; key the main's own id to change its root. Layers are shared by all variants: add or remove layers in the main, and use `"hidden": true`/`false` to show a layer in only some variants.
- An instance picks a variant with `"values": { "Size": "Large" }` (properties left out take the main's value). If no variant has that combination, the closest one is shown and the editor warns. `"variant": "<variant id>"` also works; do not use both.
- `"hoverVariant"` on the main (or on one instance) switches the instance while the pointer is over it, in the preview and export. Give either property values to change, `{ "State": "Hover" }` (keeps the instance's other values, so a Large button hovers to Large + Hover), or a fixed variant id.
- Variant ids must be unique across all variants and breakpoints.
- Older files whose variants have only a `name` still load: they become values of a "State" property (the main is "Default"). A variant written as `{ "id": "x", "name": "Size=Large, State=Hover", "overrides": {} }` gets those values.
- Renaming a variant property or value means changing it everywhere: the property, the main's and variants' `values`, instances' `values`, `hoverVariant` objects, and `interactions` `from`/`to` objects.

### Properties

`props` lists the controls instances show. Each has a unique `id` and `name`. There are five types, as in Figma:

| `type` | Fields | Instance stores |
| --- | --- | --- |
| `variant` | `values` | `values` on the instance |
| `text` | `layer`: a `text` layer | `overrides.<layer>.text` |
| `boolean` | `layer`: any layer | `overrides.<layer>.hidden` |
| `swap` | `layer`: an `instance` layer inside the main; optional `preferred` component ids | `overrides.<layer>.componentId` |
| `slot` | `layer`: a `frame` inside the main; optional `preferred` component ids | the instance's `children` |

```json
{
  "id": "button", "type": "frame", "name": "Pill", "component": true, "x": 0, "y": 2400, "width": 140, "height": 44,
  "widthMode": "hug", "heightMode": "hug", "style": { "background": "#ffffff", "borderRadius": 999 },
  "layout": { "direction": "row", "gap": 8, "padding": 12, "align": "center", "justify": "center" },
  "description": "Pill button in two sizes; the icon can be swapped",
  "values": { "Size": "Small", "State": "Default" },
  "hoverVariant": { "State": "Hover" },
  "props": [
    { "id": "button-prop-size", "name": "Size", "type": "variant", "values": ["Small", "Large"] },
    { "id": "button-prop-state", "name": "State", "type": "variant", "values": ["Default", "Hover"] },
    { "id": "button-prop-label", "name": "Label", "type": "text", "layer": "button-label" },
    { "id": "button-prop-icon", "name": "Icon", "type": "swap", "layer": "button-icon", "preferred": ["icon-arrow", "icon-star"] },
    { "id": "button-prop-show-icon", "name": "Show icon", "type": "boolean", "layer": "button-icon" }
  ],
  "variants": [
    { "id": "button-large", "values": { "Size": "Large", "State": "Default" }, "overrides": { "button-label": { "style": { "fontSize": 18 } } } },
    { "id": "button-small-hover", "values": { "Size": "Small", "State": "Hover" }, "overrides": { "button": { "style": { "background": "#c7d2fe" } } } },
    { "id": "button-large-hover", "values": { "Size": "Large", "State": "Hover" }, "overrides": { "button": { "style": { "background": "#c7d2fe" } }, "button-label": { "style": { "fontSize": 18 } } } }
  ],
  "children": [
    { "id": "button-label", "type": "text", "name": "Label", "x": 0, "y": 0, "width": 80, "height": 20, "widthMode": "hug", "heightMode": "hug", "text": "Get started" },
    { "id": "button-icon", "type": "instance", "componentId": "icon-arrow", "name": "Icon", "x": 0, "y": 0, "width": 20, "height": 20 }
  ]
}
```

A Large instance with its own label, the star icon swapped in:

```json
{ "id": "signup-button", "type": "instance", "componentId": "button", "values": { "Size": "Large" }, "x": 0, "y": 0, "width": 140, "height": 44, "widthMode": "hug", "heightMode": "hug", "overrides": { "button-label": { "text": "Sign up" }, "button-icon": { "componentId": "icon-star" } } }
```

### Nested instances

- A main may contain instances of other components. Inside an instance their layers are keyed `<nested layer>::<its layer>`: `"overrides": { "cta-button::button-label": { "text": "Contact" } }`.
- `"expose": true` on a nested instance layer in the main shows that nested instance's properties in the outer instance's panel. Its choices are stored on the outer instance: variant values as `overrides.<nested>.values`, a swap of its swap property as `overrides["<nested>::<layer>"].componentId`, text and booleans as usual.

### Slots

- A `slot` property marks a frame of the main where each instance can put its own layers. Without content the instance shows the frame's own children from the main.
- Slot content is the instance's `children`. Each child names its slot with `"slot": "<slot frame id>"` (it may be left out when the main has one slot). These are ordinary layers with their own unique ids, usually instances; they are edited like any other layer.

```json
{
  "id": "about-cta", "type": "instance", "componentId": "cta", "x": 0, "y": 0, "width": 440, "height": 160, "heightMode": "hug",
  "overrides": { "cta-button": { "values": { "Size": "Small" } }, "cta-button::button-icon": { "componentId": "icon-star" } },
  "children": [
    { "id": "about-cta-docs", "type": "instance", "componentId": "button", "slot": "cta-extra", "x": 0, "y": 0, "width": 120, "height": 40, "widthMode": "hug", "heightMode": "hug", "overrides": { "button-label": { "text": "Read docs" } } }
  ]
}
```

- An outer instance cannot fill the slots of an instance nested in its main; fill those slots in the main itself.

## Breakpoints

- A page frame's `breakpoints` lists smaller layouts of the same page: `[{ "id": "home-phone", "name": "Phone", "width": 390, "overrides": {} }]`.
- Breakpoint `overrides` use the same shape as instance overrides, keyed by layer id. Text and images are shared by every breakpoint; change layout, size, visibility, and style there.
- A breakpoint applies from its own width up to just below the next larger layout. The page frame's own `width` is the largest layout.
- To restyle a layer inside an instance at one breakpoint, key the override with `<instance id>::<layer id>`.

## Interactions and motion

Effects play in the preview and in the exported site, not on the canvas. Every field below is plain JSON on a node; durations and delays are in milliseconds, offsets in pixels, and rotations in degrees.

### Transitions

Hover, press, appear, loop, page transitions, text effects, and variant changes all take the same `transition`:

| Shape | Notes |
| --- | --- |
| `{ "type": "spring", "stiffness": 400, "damping": 30, "mass": 1, "delay": 0 }` | Physical spring. This is the default when a transition is left out of a variant change |
| `{ "type": "spring", "duration": 400, "bounce": 0.2 }` | Time-based spring: settles in `duration`; `bounce` 0 to 1 |
| `{ "type": "ease", "ease": "easeOut", "duration": 300, "delay": 0 }` | `ease` is `easeOut`, `easeIn`, `easeInOut`, `linear`, or cubic-bezier points `[0.2, 0.8, 0.2, 1]` |
| `{ "type": "instant" }` | No animation |

### Motion values

Appear, loop, scroll transform, and text effects describe a look with `{ "opacity": 0, "x": 0, "y": 24, "scale": 0.9, "rotate": 0, "rotateX": 0, "rotateY": 0, "skew": 0 }`. Each value is relative to the layer's design; left out means unchanged.

### Hover and press

```json
{ "hover": { "scale": 1.05, "y": -2, "x": 0, "rotate": 0, "opacity": 0.9, "background": "#222222", "boxShadow": "0px 8px 24px #00000040", "transition": { "type": "ease", "duration": 150 } },
  "press": { "scale": 0.95 } }
```

Without `transition`, hover and press take 0.2 s.

### Appear

```json
{ "appear": { "trigger": "inView", "preset": "slideUp", "threshold": 0.3, "offset": 0, "replay": true, "exit": { "opacity": 0 }, "transition": { "type": "spring", "duration": 600, "bounce": 0 } } }
```

- `trigger`: `load` plays when the page (or overlay) opens; `inView` when the layer scrolls into view (`scroll` is the older name). `threshold` is the share of the layer that must show (0 to 1), and `offset` how far inside the bottom of the window it must be.
- `replay: true` plays again on every entry and goes to `exit` (or the starting state) when the layer leaves.
- `preset` fills in the starting state: `fade`, `slideUp`, `slideDown`, `slideLeft`, `slideRight`, `scale`, `flip`. Values on the effect win over the preset.
- `scrollDown` and `scrollUp` work the other way: the layer keeps its design and moves to the values while the page scrolls in that direction, for example a nav that hides on scroll down: `{ "trigger": "scrollDown", "y": -80 }`.
- Older files with `duration` and `delay` and no `transition` keep their original curve.

### Loop, scroll transform, scroll speed

```json
{ "loop": { "type": "mirror", "to": { "y": -10, "rotate": 5 }, "transition": { "type": "ease", "ease": "easeInOut", "duration": 1200 } } }
{ "scrollTransform": { "trigger": "layer", "start": 0, "end": 1, "from": { "opacity": 0, "scale": 0.8 }, "to": { "opacity": 1, "scale": 1 } } }
{ "scrollTransform": { "trigger": "page", "start": 0, "end": 800, "from": { "x": 0 }, "to": { "x": 300 } } }
{ "scrollSpeed": 0.5 }
```

- `loop.type` is `loop` (restart) or `mirror` (back and forth).
- `scrollTransform` follows the scroll: with `layer`, progress runs from 0 when the layer enters at the bottom of the window to 1 when it leaves at the top (`start`/`end` pick part of that range); with `page`, `start` and `end` are scroll positions in px.
- `scrollSpeed` is parallax: `1` scrolls with the page, `0.5` at half speed, `1.5` faster.

### Ticker and text effects

```json
{ "id": "logos", "type": "frame", "layout": { "direction": "row", "gap": 40, "padding": 0, "align": "center", "justify": "start" }, "ticker": { "speed": 60, "direction": "left", "hoverSpeed": 0 } }
{ "id": "headline", "type": "text", "text": "Ship faster", "textEffect": { "split": "word", "stagger": 40, "trigger": "inView", "initial": { "opacity": 0, "y": 12 }, "transition": { "type": "spring", "duration": 500, "bounce": 0.1 } } }
```

- `ticker` works on stacks only. Its children scroll endlessly; `speed` is px per second, `direction` is `left`, `right`, `up`, or `down`, `gap` defaults to the stack's gap, and `hoverSpeed` is the speed under the pointer (`0` pauses).
- `textEffect` works on text only: `split` is `char`, `word`, or `line`; `stagger` is the ms between pieces; `trigger` is `load` or `inView`, with `replay` as for appear.

### Links, sections, and position

```json
{ "link": { "frame": "about" } }
{ "link": { "frame": "home", "section": "pricing", "smooth": true, "offset": 64 } }
{ "link": { "section": "pricing" } }
{ "link": { "url": "https://example.com", "newTab": false } }
{ "link": { "url": "tel:+82212345678" } }
{ "link": { "overlay": "signup-modal" } }
{ "link": { "close": true } }
```

- `section` is the id of a layer in that page (or this page when `frame` is left out). The page scrolls to it, smoothly unless `"smooth": false`, leaving `offset` px above it for a sticky nav.
- `"scrollSection": "pricing"` on a frame names it for the URL: `site.html#pricing` opens the page at that section. Names have no spaces or `#`.
- Web links open in a new tab unless `"newTab": false`. `mailto:` and `tel:` links work too.
- `position` stops the automatic placement: `"sticky"` keeps a layer in its stack and sticks it to `pin.top` (default 0) while the page scrolls, as for a nav at the top of a page stack; `"fixed"` pins it to the window; `"absolute"` takes it out of its stack. `pin` is `{ "top", "right", "bottom", "left" }` in px; without `pin`, `x` and `y` are used. Sticky and fixed layers get `zIndex: 10` unless `style.zIndex` is set. On the canvas a fixed layer is shown at its pins inside its parent.

```json
{ "id": "nav", "type": "frame", "position": "sticky", "pin": { "top": 0 }, "widthMode": "fill", "x": 0, "y": 0, "width": 1280, "height": 64 }
```

### Overlays

A top-level frame with `"overlay": true` is a modal: it is not a page, and `link: { "overlay": "<id>" }` (or a tap interaction) opens it over the current page. Give options as an object:

```json
{ "id": "signup-modal", "type": "frame", "x": 3000, "y": 0, "width": 420, "height": 300,
  "overlay": { "placement": "center", "backdrop": "rgba(0,0,0,0.6)", "closeOnBackdrop": true, "closeOnEsc": true },
  "appear": { "trigger": "load", "preset": "scale", "transition": { "type": "spring", "duration": 300, "bounce": 0.2 } },
  "children": [{ "id": "signup-close", "type": "text", "text": "Close", "link": { "close": true }, "x": 0, "y": 0, "width": 60, "height": 20 }] }
```

`placement` is `center`, `top`, `bottom`, `left`, or `right`. Clicking the backdrop and pressing Esc close it unless set to `false`. Appear effects inside play each time it opens.

### Page transitions and reduced motion

```json
{ "version": 2, "reducedMotion": "user", "pageTransition": { "type": "fade", "transition": { "type": "ease", "duration": 300 } }, "nodes": [] }
```

- `pageTransition` on a page frame sets how that page comes in; on the document it is the default for every page. `type` is `none`, `fade`, `slideLeft`, `slideRight`, `slideUp`, `push`, or `scale`. Browsers with the View Transitions API animate the old and new page together.
- `reducedMotion`: `user` (default) follows the visitor's reduced-motion setting, `ignore` always animates, `always` always reduces. When reduced, as in Framer, only opacity animates: movement is skipped, loops and tickers stop, and page transitions other than `fade` are instant.

### Variant interactions

A main component (for all its instances) or one instance can change variant on its own. Like `hoverVariant`, `to` and `from` are a variant id or the property values to change, kept relative to the variant shown:

```json
{ "id": "accordion", "component": true, "...": "...",
  "transition": { "type": "spring", "stiffness": 400, "damping": 30 },
  "interactions": [
    { "on": "tap", "to": { "State": "Open" } },
    { "on": "press", "to": { "State": "Pressed" }, "transition": { "type": "instant" } },
    { "on": "mouseEnter", "from": { "State": "Closed" }, "to": { "State": "Peek" } },
    { "on": "mouseLeave", "from": { "State": "Peek" }, "to": { "State": "Closed" } },
    { "on": "delay", "from": { "Slide": "1" }, "to": { "Slide": "2" }, "delay": 3000 },
    { "on": "inView", "to": { "State": "Shown" }, "replay": true },
    { "on": "scroll", "offset": 300, "to": { "Style": "Compact" } },
    { "on": "tap", "overlay": "signup-modal" }
  ] }
```

| `on` | What happens |
| --- | --- |
| `tap` | Goes to `to`. A second tap goes back unless `"toggle": false` (an interaction that leaves `to` wins over going back). With `overlay`, opens that overlay instead |
| `press` | Shows `to` while the pointer is down |
| `mouseEnter`, `mouseLeave` | One-way changes when the pointer enters or leaves; pair them to come back |
| `delay` | After `delay` ms in `from`, goes to `to`; chain several for an auto-advancing carousel |
| `inView` | When the instance scrolls into view; `replay: true` goes back when it leaves |
| `scroll` | When the page is scrolled past `offset` px; goes back above it |

- `from` limits an interaction to one variant; without it the interaction applies in any variant where `to` is a change.
- Each interaction may have its own `transition`; otherwise the instance's or main's `transition`, otherwise the default spring. Position, size, color, and opacity of matching layers animate between variants; layers that only show in the new variant and changed text fade in.
- An instance with `interactions` uses its own list instead of the main's. A tap is handled by the innermost instance that reacts to it.
- Interactions are part of the main and its instances, not of variants or breakpoints. Opening a page again starts its instances over from their own variant.
- Variant state CSS is computed against the page's largest layout, as for `hoverVariant`.

## Text lint (문구 점검)

The 문구 tab of the editor's 점검 panel checks that copy fits, like ESLint for text. It renders the design at larger font sizes and with longer copy, then measures every text layer on every page, breakpoint, and variant. Rules are set for the whole document with a top-level `textLint`, and per layer with `lint`:

```json
{
  "version": 2,
  "textLint": {
    "rules": { "max-lines": ["error", 2], "no-clip": "error", "no-overflow": "error", "no-escape": "warn", "min-font-size": ["warn", 12], "max-length": "off" },
    "fontScales": [1, 1.5, 2],
    "lengthScales": [1, 1.5]
  },
  "nodes": []
}
```

- A rule is `"off"`, `"warn"`, `"error"`, or `[severity, number]` for rules that take a number. Omitted rules keep their defaults (shown above).
- `max-lines` (lines), `no-clip` (a parent frame hides part of the copy), `no-overflow` (copy is bigger than its text box), `no-escape` (copy runs outside its parent frame), `min-font-size` (px), `max-length` (characters).
- `fontScales` and `lengthScales` are the multiples of font size and copy length to check at, between 1 and 4. `min-font-size` and `max-length` are checked on the real design only.
- On a text layer, `"lint": { "max-lines": 1 }` sets that rule's number for this layer (turning it on as an error if the document has it off); `"lint": { "no-escape": "off" }` or `["warn", 3]` sets it fully.
- The check never changes the saved copy or fonts. When writing copy, keep it within the layer's `max-lines` and `max-length`.

## Checks (점검)

Three checks read the design and say what to change, like a linter. The MCP tools `check_design`, `check_accessibility`, and `check_writing` return JSON; the editor's 점검 panel shows the same results in its 디자인, 접근성, and 문체 tabs and moves to the layer of each finding.

```json
{ "key": "token-color@/nodes/0/children/1/style/color", "rule": "token-color", "severity": "warn", "nodeId": "signup-body", "page": "page-app",
  "path": "nodes[0].children[1].style.color", "message": "…", "current": "#98A2B3", "suggestion": "var(--token-muted)", "token": "muted",
  "fixable": true, "fix": { "pointer": "/nodes/0/children/1/style/color", "set": "var(--token-muted)" } }
```

- `nodeId` is the layer as the canvas names it (`<instance id>::<layer id>` inside an instance); `context` names the breakpoint or variant whose override holds the value. `path` and `fix.pointer` say where the value is written in the file.
- `fixable: true` means the fix keeps the look (a token with the same value) or follows a rule the project wrote, so `fix_issues` applies it without keys. Other findings may still carry a `fix` (a close token, a darker text color, the layer name as `alt`); apply those by giving their `key` to `fix_issues`. `dryRun: true` lists the changes without saving. Keys change when the file changes, so check again before fixing.
- Both tools take `page` (a canvas page id) and `limit` (default 50 findings; the summary counts all).
- A layer can turn a rule off for itself and everything inside it with `"lint": { "token-color": "off" }` (or set another severity, `"warn"`). It works for every rule of the three checks, like an inline ESLint comment. A setting on a layer inside a main component holds for every instance; one on an instance holds for that instance only; the innermost setting wins. The report counts the findings turned off this way as `ignoredByLayer`. In the editor, 끄기 next to a finding sets it (on the instance, for a layer inside one), and the layer's 접근성·점검 section turns it back on. Turn a rule off only for a deliberate exception, and say why in a note.

**Design (`check_design`).** Hand-written colors (also inside `border`, `boxShadow`, and gradients), corner radii, spacing (`style` padding, margin, and gap, and `layout` gap and padding), and font sizes are compared with the document's tokens. The same value suggests the token (fixable); a close one (a color difference people barely see, or a number within 10%) is listed as `info`. A `layout` number is bound by a binding of the same name in `style`, as described under Design values and themes. The report also has `coverage`, the share of these values bound to tokens for the document and each canvas page, and `candidates`, values used often without a token.

It also finds **layers copied from a component** (`component-detached`): a plain frame with the same layer structure as a main component (layer types and nesting; a nested instance must use the same component) that also has the component's name (ignoring trailing numbers and "copy") or mostly the same styles (at least 80% of at least three compared values) and size. Such a copy no longer follows the component. Its `fix` replaces the frame with an instance of that component, in the same place and size, showing the variant it looks most like, with its own copy and different styles as `overrides` (and root styles as the instance's `style`). The fix changes the file's structure, so apply it with its `key` after looking.

A `number` token may say what it is for with `"use": "radius"`, `"spacing"`, or `"fontSize"` (or a list). Without `use`, words in its id or name decide (`radius`, `space`, `gap`, `font`, `text`, …); a token with none of them is compared with all three.

**Accessibility (`check_accessibility`).** Text contrast follows WCAG 2.x: 4.5:1, or 3:1 for text of 24px and up or bold text of 18.66px and up. It is computed for the light theme and, when tokens have `dark` values, the dark theme (with `tokenCollections`, every combination of the modes of collections that hold color tokens, such as `dark · b`), against the backgrounds of the layer's frames and of shapes drawn under it. Text on an image or gradient, outlined text, and text with a shadow are counted as `unknown` for a person to look at. Layers that can be pressed (`link`, `press`, `cursor: pointer`, or tap/press interactions) must be at least 24px on their shorter side and should be 44px. Images need `alt`. A pressable layer with no visible copy, no image with `alt`, and no `ariaLabel` inside it (an icon-only link or button) has no name a screen reader can read (`pressable-name`, an error); its fix suggests the layer name as `ariaLabel`. Button components (named button, btn, cta, 버튼, or pressable) should have a pressed variant (or `press`) and a disabled variant. Whether copy breaks at larger font sizes is measured on the rendered canvas by the 문구 tab, not by this tool; with a 글자 배율 collection this tool also reports `text-scale-fixed` and `large-text-clip` (see Extended collections, viewport width, and text size), and contrast is computed for every extension.

**Exported site (`check_site`).** `check_site` runs axe-core (the open-source accessibility engine, used unchanged) with the WCAG 2.0–2.2 A and AA rules on the exported HTML, page by page, and maps each problem back to its layer through the export's `data-id`: `violations` (`rule`, `impact`, `help`, `helpUrl`, and `nodes` with `nodeId`, `page`, `html`, `summary`), `incomplete` (what axe-core could not decide, such as contrast over an image), and counts per page. Motion is stopped first, so layers are checked at rest. axe-core needs a browser that lays the page out, so the Michelangelo app runs it in its own window: the app must be open on the same project folder. Without it the tool fails after a few seconds and checks nothing; use `check_accessibility`, which needs no app. A large site takes a while (about 90 seconds for 450 pages); `page` checks one page, and `timeoutSeconds` (default 600) is how long to wait. The 접근성 tab of the editor's 점검 panel runs the same check with 사이트 점검.

**Writing (`check_writing`).** Text layers and `text` in overrides are checked against the rules file: the `dictionary`, sentence `ending` (`haeyo` for 해요체, `hamnida` for 합니다체, with automatic rewrites for common endings), no period at the end of a title or button label (`no-title-period`), and no double spaces between words (`no-double-space`). A text counts as a title when its layer is named title, heading, or 제목, or its font is at least `titleMinFontSize`; as a label when named button, label, tab, chip, or 버튼; copy of several sentences or over 40 characters is body text.

### Rules file

Rules live in `design/check-rules.json` next to the design. Every part is optional; a rule is `"off"`, `"info"`, `"warn"`, `"error"`, or `[severity, value]`:

```json
{
  "rules": { "ending": ["warn", "haeyo"], "touch-target": ["warn", 44], "touch-target-min": ["error", 24], "contrast": "error" },
  "writing": {
    "titleMinFontSize": 20,
    "dictionary": [
      { "find": ["클릭하세요", "클릭해 주세요"], "replace": "눌러 주세요", "note": "Tap, not click, on touch screens." },
      { "find": "불가능합니다", "replace": "할 수 없어요", "auto": false, "where": "body" }
    ]
  },
  "patterns": { "step": { "primaryAction": "bottom" } },
  "primaryActionNames": ["primary", "cta", "주요"],
  "skipPages": ["Story"]
}
```

- Rules and defaults: `token-color`, `token-radius`, `token-spacing`, `token-font-size`, `pattern-primary-action`, and `component-detached` (`warn`); `contrast` and `pressable-name` (`error`); `touch-target-min` (`["error", 24]`); `touch-target` (`["warn", 44]`); `image-alt` and `button-states` (`warn`); `dictionary`, `no-title-period`, and `no-double-space` (`warn`); `ending` (`off` until the project picks a style).
- A dictionary entry's `auto: false` makes its fix a suggestion that is not applied on its own; `where` limits it to `title`, `label`, or `body` copy.
- `patterns` gives each screen pattern its rule: a frame with `"pattern": "step"` must have its primary action (a layer or instance whose name, id, component, or variant value contains a word from `primaryActionNames`) at the `bottom` (or `top`): last in a column stack, pinned to that side, or in the lowest (highest) quarter of the frame.
- `skipPages` lists canvas pages (ids or names) the checks leave out, such as story or reference pages.
- When the file is missing the defaults apply. Mistakes in it are listed as `configErrors`, and the defaults are used for those parts.

### Guidelines file

`design/guidelines.md` holds the project's own design guidelines in plain Markdown: brand, voice and tone, spacing principles, and screen patterns with the reasons behind them. `get_guide` returns it after this guide, and `get_guide({ section })` finds its headings too. Write the rules that a machine can judge into `design/check-rules.json` too, so the checks hold the design to them.

## Review notes (메모)

People leave review notes on layers, and agents read and close them. Notes are the document's top-level `notes` list, so a note stays when its layer is deleted:

```json
"notes": [
  { "id": "note-1", "layer": "signup-cta", "author": "민지", "text": "버튼 문구를 '가입하기'로 바꿔 주세요", "date": "2026-12-13T01:00:00Z", "resolved": false },
  { "id": "note-2", "layer": "", "page": "page-app", "x": 40, "y": 900, "author": "AI", "text": "여기에 그림이 필요할까요?", "date": "2026-12-13T01:02:00Z", "resolved": true,
    "resolvedAt": "2026-12-13T01:10:00Z", "resolvedBy": "민지", "replies": [{ "author": "민지", "text": "필요 없어요", "date": "2026-12-13T01:10:00Z" }] }
]
```

- `id`, `layer`, `author`, `text`, and `date` (ISO 8601) are strings and `resolved` is a boolean; ids are unique. `layer` is a layer id (`<instance id>::<layer id>` inside an instance), or `""` for a spot on the canvas given by `page`, `x`, and `y` (canvas coordinates). `replies` holds `{ author, text, date }`. `resolvedAt` and `resolvedBy` say when and by whom a note was closed. This is the shape the 11-22 build wrote, with those fields added.
- A note may have `context`, the id of a breakpoint or variant: the note is about the layer in that state (at that width, or in that variant). `get_notes` adds `contextKind` (`breakpoint` or `variant`) and `contextName` ("Phone 390", "Button · Size=Large"); the editor opens the layer in that state and puts the pin on that view. `add_note` takes `context`; a note left in the editor while a breakpoint or variant is being edited gets it.
- `get_notes` lists the open notes (`status: "all"` or `"resolved"` for others, `page` for one canvas page) with the layer's name and page. Handle each open note, then call `resolve_note` with `reply`, one line saying what you changed. `add_note` leaves a note, for example a question for the person. `reply_note({ id, text })` answers without closing the note, for a question or "I will do it this way?"; the person sees it as a reply.
- The editor shows notes as numbered pins on the canvas and in the 메모 panel, where people add, answer, close, and reopen them. A note or reply written from outside the editor (through MCP, or another copy of the file) while it is open shows in the top bar, as a 새 count on the 메모 button until the panel opens, and on the app's Dock icon.

## Design system tools

- `find_usages` answers "where is this used, and what changes if I change it?" for a token (`token`), a main component (`component`), or one variant (`component` with `variant` or `values`). Each use has `nodeId`, `name`, `page`, the JSON `path`, `via` (the style property, or `instance` / `swap`), `context` for a breakpoint or variant override, and `inComponent` when it is inside a main. `affected` lists the components that contain it and their instance counts. Call it before changing or deleting a token or a main component.
- With `values`, `find_usages` fills the properties you leave out with the main's own values; add `partial: true` to match every variant that has the values you give, whatever its other properties.
- `find_unused` lists tokens nothing uses, main components without instances, and variants no instance shows, hovers to, or reaches through its interactions.
- `rename_token` changes a token's id (and `name`) and every `var(--token-<id>)` in the document; `dryRun: true` lists the changes first. Do not rename tokens by editing their id alone.
- `get_component_spec` returns a main component's spec as JSON (or `format: "markdown"` or `"yaml"`): `variantAxes`, `variants` with what each changes, `properties` with defaults, `slots`, `parts`, `tokens` with the parts and properties bound to them, `handWritten` values, `size`, `layout`, `states` (pressed, disabled, hover, focus, selected, loading, from variant values and the main's `press` and `hoverVariant`), `checklist`, `behavior`, and `usage`. Use it when turning a component into code.
- The `checklist` holds four items, each `{ id, label, status, detail }` with `status` `ok`, `warn`, `fail`, `unknown` (a person must look), or `n/a`: `contrast` (text contrast in the main and every variant but disabled ones, WCAG AA), `touch-target` (the shorter side of a pressable component against 24px and 44px), `states` (pressed and disabled states of a pressable component), and `tokens` (how many of its colors, radii, spacing, and font sizes use tokens). It uses the default thresholds, not `design/check-rules.json`, so it reads the same everywhere.
- `report_design_system` sums up the design system in one answer: tokens (total, by kind, used, unused), main components (used, unused, unused variants, and layers copied from a component), token coverage of the whole design, the error, warning, and info counts of the three checks, and open notes. `format: "text"` gives a few lines. It runs every check, so call it when you need the whole picture, not after each edit.
- `find_external_usages({ folder, token | component })` looks for this design's token (by id) or main component (by id, else by name) in other design projects on the same computer: the `design/page.json` files inside `folder` (an absolute path the person gave), a few levels deep. It reads nothing outside that folder and does not follow symbolic links. Each file says whether it defines the token or component, whether the value (or the component's layer structure) is the same, and where it is used.

### Generated frames

`make_token_palette` puts a frame showing every token on the canvas (id `token-palette`), and `make_spec_sheet` a spec sheet for one main component (id `spec-<component id>`) with each variant as an instance. Running them again replaces the frame in place, keeping its position. Such a top-level frame has `"generated": "token-palette"` or `"generated": "component-spec"`: it is drawn on the canvas but is not a site page, and the checks and `find_usages` leave it out. Do not edit a generated frame by hand; make it again instead.

A spec sheet also has `generatedFrom` (its main component) and `generatedHash` (a hash of the sheet as made, without its canvas position). When the main component, the components it uses, or the design values change, the sheet is made again on its own: by the MCP edit tool that made the change (its answer says so) and by the editor after an edit. A sheet a person changed since it was made (its content no longer matches `generatedHash`) is never overwritten; the answer or the editor's top bar names it instead, and `make_spec_sheet` makes it again on request. Sheets made before this had no hash and are left alone until they are made again.

## Versions and review (기록·검토)

Versions of the design live in `design/.history/` next to page.json, not in it. The app keeps one every 5 minutes while it saves (the newest 8 automatic ones, and not more than 512 MB of them) and every named version until someone deletes it; this MCP server keeps one ("AI 편집 전") before its first edit in 5 minutes. Before going back to a version, the current design is kept as a version first.

- `list_versions` lists them, newest first (`id`, `label`, `date` in ms, `automatic`, `size`). `save_version` keeps the design as a named version, for example before a large change.
- `compare_versions({ from, to? })` compares two versions (`"current"` is the design now, the default `to`) by layer id: layers `added`, `removed`, `moved` (another parent, or another place among its siblings), and `changed` with each field's value before and after (`style.color: "#000" → "#fff"`), the top-level `frames` that changed, and token, mode, page, and note changes in `document`. `nodeId` limits it to one layer and what is inside it; `format: "text"` gives short lines.
- `restore_version({ id })` puts a version back, byte for byte.
- `diff_image({ frame, from, to? })` returns a PNG of one top-level frame in two versions side by side with the changed pixels in red (before | after | difference), and how many pixels changed and where. The open app draws the pictures, so the app must be open on this project.
- Branches (`design/.branches/`): `create_branch({ name })` makes a branch from main and opens it; design/page.json then holds the branch, so every tool edits the branch until `switch_branch({ id: "main" })`. `merge_branch({ id })` merges it into main against the design it started from, unit by unit (a top-level layer with everything in it, a token, a collection, a page, a note, a review, a top-level field). Units both sides changed are conflicts: `dryRun: true` lists them with what each side changed, and `resolve: { "<key>": "main" | "branch" }` picks. Main is kept as a version first, and the branch is then marked merged. `update_branch` brings main's changes into the branch the same way. `list_branches` shows what is open.
- Review requests live in `reviews`: `request_review({ frames | branch, reviewers, message, by })`, `decide_review({ id, decision: "approve" | "changes" | "closed", by, comment })`, `get_reviews`. Each decision stays in `history` with `by` and `at`; the status is `changes` when anyone asked for changes, `approved` when every named reviewer approved. An approved frame review marks its frames ready with `readyBy`. Record only a person's own decision.
- A top-level frame a person approved has `"status": "ready"`, `"readyHash"` (a hash of the frame and the components it uses, without its canvas position), and `"readyAt"`. `mark_ready({ id })` sets them (`ready: false` takes them off). When the frame or a component it uses changes, the editor shows 변경됨 on the frame, `get_outline` tags it `검토 완료 후 변경됨`, and every edit tool that changes it says so in the first line of its answer. Tell the person; only a person's approval should mark a frame ready again.

## Code connection

A main component can name the code component it stands for, so `get_code` turns a layer or frame into code that uses it:

```json
"code": {
  "package": "@acme/ui", "import": "Button", "component": "Button", "source": "src/components/Button.tsx",
  "props": {
    "Size": { "prop": "size", "map": { "Small": "sm", "Large": "lg" } },
    "Label": { "prop": "children" },
    "Show icon": { "prop": "withIcon" }
  },
  "fixed": { "type": "button" }
}
```

- `props` is keyed by the main's property names. A variant value goes through `map` (values without an entry stay as they are; a map value may be `true`/`false` for a boolean prop), text becomes a string prop, a boolean a boolean prop, a swap the JSX of the swapped component, and a slot its content; `"prop": "children"` puts it between the tags. `fixed` props are always written. `import` is the named export (`"default": true` imports the default export), and `component` the JSX tag (`Dialog.Root`), which defaults to `import`. `source` is the code component's file (relative to the project), read by `check_code_props` and the editor's 코드와 맞춰 보기.
- Only main components have `code`; `validate` reports other places as errors and warns about property names or values the component does not have, and design properties without a code prop.

### Getting code

- `get_code({ nodeId })` writes React (TSX) with inline styles: connected instances as their code components with imports, everything else as the exported site draws it (a `div` with the same inline style). An instance of a component without `code`, a media layer, and an embedded image get `TODO` comments. Design values stay `var(--token-*)`.
- `target: "vue" | "svelte" | "html"`, or `styles: "css"` for React, writes files with CSS classes instead: a class per layer (named after the layer, `screen__title`), `tokens.css` with the design values and their mode rules, a page's breakpoints as media queries, `hover`/`press` effects and hover variants as `:hover`/`:active` rules with their transitions, links as `<a>` (overlay links as buttons with a TODO), and variant interactions of instances (`tap`, `press`, `mouseEnter`, `mouseLeave`) as a state variable with event handlers; something you tap becomes a `<button>`. Vue writes a single-file component (`<script setup lang="ts">`, named slots `<template #icon>`), Svelte 5 uses `$props()`, `$state`, and snippets, and HTML writes a page with its CSS file (connected components are drawn, with a comment).
- `component: true` on a main component writes the component itself: properties become typed props (variant values as a string union with the main's values as defaults, text as strings, booleans as conditions, swaps and slots as content with the design's content as fallback), each variant becomes a rule under data attributes (`.button[data-size="Large"][data-state="Default"]`), and a variant property with Hover, Pressed, Focused values also follows `:hover`, `:active`, `:focus-visible` from its first value. `hoverVariant` becomes `:hover` rules, a main's own `interactions` (tap, press, mouse enter/leave with `to` values) a state variable that starts at the prop, and a pressable component a `<button>` (with `disabled` from a Disabled state). For `html` it is a custom element (shadow DOM, variant and boolean props as attributes, text and content props as named slots) with a demo page of every variant.
- `dir` writes the files into that folder of the project instead of only returning them.

### Code to design

- `check_code_props({ nodeId?, source?, dir? })` reads the code component's props from its source (a React function component's props type, `forwardRef`/`FC` generics, Vue `defineProps<…>()` with `withDefaults`, Svelte `$props()` or `export let`; local `interface`/`type`, `extends`, `&`, `Omit`, `Pick`, `Partial`) and lists problems (a mapped prop the code lacks, a variant value not in the code's union, a mismatched kind, a required prop the design never sets) and notes (code props and values the design does not cover). Types from other files (such as `ButtonHTMLAttributes`) are not read; props that may come from them are reported as unknown, not missing.
- `import_code_component({ source, component?, package?, nodeId?, page? })` makes a main component from those props: string unions become variant properties (one variant per value, styled by you afterwards), booleans boolean properties on a placeholder layer (state-like names such as `disabled` become a `false`/`true` variant property mapped to booleans), string props and text `children` text layers with text properties, and content props (`ReactNode`, `Snippet`) slot frames; events and numbers are left out. It fills `code` with the mapping and `source`. For a main already connected to that import (or `nodeId`) it adds only new props and values and lists props the code no longer has, without removing anything.

## Rules

- Keep the existing nodes unless the request says to replace them.
- Prefer stacks (`layout`) over hand-computed coordinates. Children of a stack ignore `x` and `y`, but those fields are still required; use 0.
- For a page that adapts to the window, give the top-level frame a `layout` and its sections `"widthMode": "fill"`.
- Later items in an array are drawn on top of earlier ones.
- Make each `id` descriptive, for example `pricing-card-1-title`.
- Prefer token bindings over hand-written colors, radii, spacing, and font sizes, and run the checks after larger edits.
- Keep the file valid JSON. An invalid file shows an error in the editor, which keeps its last valid state.

## Extended layout

`layout.direction` also accepts `grid`; `columns` is an integer from 1 to 100. Stacks accept `wrap: true`. `rowGap`, `paddingTop`, `paddingRight`, `paddingBottom`, and `paddingLeft` override the shared gap/padding. All spacing values are nonnegative numbers. Use `widthMode: "fill"` on grid children to fill a column.

```json
"layout": { "direction": "grid", "columns": 3, "gap": 16, "rowGap": 24, "padding": 24, "paddingTop": 40, "align": "start", "justify": "start" }
```

- A grid has `columns` equal columns (3 when left out) and places children in reading order. `gap` is the space between columns, and `rowGap` the space between rows.
- `wrap` is for `row` and `column` stacks: children move to a new line when they run out of room. `rowGap` is the space between those lines. Without `wrap`, an older `style.flexWrap` still applies.
- A per-side padding replaces `padding` only on that side; the other sides keep `padding`.
- These values are numbers in px. To bind one to a design value, write the binding in `style` with the same name (`"style": { "rowGap": "var(--token-space)" }`) and keep a number in `layout`.
- `validate` reports a wrong value with its JSON path and the fix, such as `nodes[0].layout.columns: 1–100 사이 정수여야 합니다`.

## Design values and themes

The document may contain `tokens: [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#6366f1", "dark": "#a5b4fc" }]` and `theme: "light" | "dark"`. Token kind is `color`, `number` (px), or `string`. Bind a style property with `"var(--token-brand)"`. Gap/padding token bindings in `style` (also `rowGap` and the per-side paddings) override the numeric layout value; changing that numeric control detaches the binding.

- IDs must be unique and contain only letters, digits, underscores, or hyphens.
- A `number` token's `value` and `dark` are JSON numbers without a unit: `{ "id": "space-small", "name": "Space S", "kind": "number", "value": 8 }` becomes `8px`. A number written as a string (`"8"`) still works, but `validate` warns; write `8`. `color` and `string` values are strings.
- `dark` is optional; with `theme: "dark"` a token with `dark` uses it, others keep `value`.
- Each token becomes the CSS variable `--token-<id>` in the editor, the preview, and the exported HTML (`:root`).
- `validate` reports token errors with their JSON path (such as `tokens[3].value`) and lists warnings, such as a style that names a token the document does not have.

### Collections and modes

Light and dark are the two modes of one collection, `color`, which every token is in unless it says otherwise. For other sets of values that change together, add collections with their own modes, as in DTCG 2025.10 and Figma variables:

```json
"tokenCollections": [
  { "id": "text-scale", "name": "글자 배율", "modes": ["default", "large"] },
  { "id": "motion", "name": "모션", "modes": ["default", "reduced"], "media": { "reduced": "(prefers-reduced-motion: reduce)" } },
  { "id": "brand", "name": "브랜드", "modes": ["a", "b"] }
],
"modes": { "text-scale": "large", "brand": "a" },
"tokens": [
  { "id": "body", "name": "Body", "kind": "number", "collection": "text-scale", "value": 16, "values": { "large": 20 } },
  { "id": "accent", "name": "Accent", "kind": "color", "collection": "brand", "value": "#1d4ed8", "values": { "b": "#b45309" } }
]
```

- A token's `value` is its first mode's value; `values` holds other modes by name, and a mode without one shows `value`. In the `color` collection the mode named `dark` stays in `dark`, so a design that uses only light and dark keeps the format above. A collection may also list `color` to give it more modes; keep `light` first.
- `theme` picks the shown mode of `color`; `modes` picks it for the others (the first mode when left out). The canvas, the preview, and the checks show the picked modes. Collection and mode ids use letters, digits, `_`, and `-`.
- In the exported site the picked modes are the `:root` variables. When the document has `tokenCollections`, every mode is also available as `data-mode-<collection>="<mode>"` on the page root, and a mode with a `media` query turns on by itself when the query matches (the dark mode of `color` follows `prefers-color-scheme: dark`). A document without `tokenCollections` exports as before.
- MCP: `get_tokens` lists collections and every token's value in each mode; `set_token` adds or changes a token and its mode values (`values`, `null` removes one); `set_collection` adds or changes a collection and its modes (removing a mode removes its values); `select_modes` picks the shown modes.

### Extended collections, viewport width, and text size

```json
"tokenCollections": [
  { "id": "brand-b", "name": "브랜드 B", "extends": "color", "overrides": { "accent": { "light": "#0a7", "dark": "#3c9" } } },
  { "id": "screen", "name": "화면 너비", "modes": ["base", "md", "lg"], "viewport": { "base": 0, "md": 768, "lg": 1280 } },
  { "id": "text-scale", "name": "글자 배율", "modes": ["default", "large"], "fontScale": { "default": 1, "large": 1.3 } }
],
"extended": { "color": "brand-b" }
```

- An extended collection (`extends`, as in Figma) has the modes and tokens of the collection it extends and only overrides values: `overrides` is token id → mode → value. It has no `modes`, `media`, `viewport`, or `fontScale` of its own and no tokens of its own (a token's `collection` cannot name it). Values it does not override follow the parent. An extension may extend another extension; the nearest override wins. `extended` picks the extension shown for a collection (by the root collection's id). In the exported site the shown extension's values are on `:root`, and `data-extend-<collection>="<extension>"` (the collection's own id for none) picks another, together with `data-mode-<collection>`. The accessibility check computes contrast for every extension too. MCP: `set_collection({ id, extends })`, `set_token({ id, extension, values })` (`null` goes back to the parent's value), `select_modes({ modes: { "<extension>": "" } })`, and `null` for a collection id takes its extension off.
- A viewport-width collection has `viewport`: mode → the smallest width in px it applies from (like SEED Design's `viewport-width`). The exported site starts from the narrowest mode and turns on wider ones with `@media (min-width: …)`, whatever mode is picked; the canvas draws each top-level frame and each breakpoint frame with the mode of its own width. `set_collection({ id, viewport: "breakpoints" })` fills the widths from the document's breakpoints: the first mode from 0, each next mode from the next larger layout width.
- A 글자 배율 collection has `fontScale`: mode → how much larger text is. Bind font sizes to its tokens (`"fontSize": "var(--token-body)"`) so they grow in the larger mode. The text checks render each of its modes (tokens in that mode, px font sizes times the scale); `check_accessibility` adds `text-scale-fixed` (info: a font size not bound to the collection does not grow in the exported site) and `large-text-clip` (warning: text in a fixed-height box that will likely not fit in a larger mode; an estimate, since the file does not store line breaks).
- A `number` token with `"unit": ""` is unitless (a line height or weight): its CSS value has no `px`.

### Design tokens files (DTCG)

`export_tokens({ path? })` writes the tokens as a W3C DTCG 2025.10 file (`design/tokens.tokens.json` is a good place): a group per collection, `$type` and `$value` in the standard shapes (color `{ "colorSpace": "srgb", "components": [...], "hex": "#..." }`, a px number as dimension `{ "value": 16, "unit": "px" }`, a unitless number as `number`, strings as `string`, a token binding as the alias `"{collection.id}"`), extensions as groups with `$extends`, and everything else (other modes' values, names, the exact CSS text, collections and picks) under `$extensions["app.michelangelo"]`. `import_tokens({ path | json, replace?, dryRun? })` reads such a file back exactly, or a file from another tool group by group (inherited `$type`, aliases, rem as 16px, `fontFamily` lists, `duration`, `cubicBezier`); composite types such as `shadow` and `typography` are skipped with a reason. A token's `description` and other tools' `extensions` are kept and written out again.
