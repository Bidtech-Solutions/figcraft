//! What the portal teaches agents beyond the tools: guides they can read as resources
//! (`bidtech://guide/<name>`, Markdown) and task templates they can start from as prompts, next to
//! the ones FigCraft's own MCP server has. A client that shows prompts lists them as commands
//! ("Build a page from a web address", "Work with several agents at once").

use serde_json::{Value, json};

/// Where the portal's guides are.
pub(super) const GUIDE_PREFIX: &str = "bidtech://guide/";

/// The guide's design-system example: one `batch` that makes the page "00 · Design System" with
/// its variables, styles and guidelines from a spec, then the base components (a test runs it).
macro_rules! design_system_example {
    () => {
        r##"{"commands": [
  {"command": "design.system", "params": {"spec": {"product": "KosKu", "description": "Kelola kos: kamar, penyewa, tagihan",
    "audience": "pemilik kos", "platform": "web", "language": "id", "primary": "#0F766E", "accent": "#F59E0B", "neutral": "cool",
    "headingFont": "Poppins", "bodyFont": "Inter", "radius": "soft", "modes": "light", "tone": "tenang, rapi"}}},
  {"command": "design.components", "params": {}}
]}"##
    };
}

/// A guide: its name (the end of its address), title, what it is for, and its text.
struct Guide {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    text: &'static str,
}

const GUIDES: &[Guide] = &[
    Guide {
        name: "workflow",
        title: "Working on a design on the portal",
        description: "How a session goes: opening a file, building with structure in one batch, saving, speed and retrying.",
        text: r##"# Working on a design on the portal

1. `list_files` (or `list_files {"search": "part of a name"}`), then `open_file {"file": "<id>"}`. One file per session. What you copied (`edit.copy`) stays on the clipboard when you open another file: `edit.paste` there brings the layers with their pictures. Copy a main component with the layers that use it, or their instances there show a missing main (a published library's components stay linked).
2. `snapshot_save {"label": "Before …"}` before a large change; `snapshot_restore` puts the design back.
3. Build with structure, from the outside in, in **one** `batch` (one undo step, one round trip):

```json
{"commands": [
  {"command": "node.create", "as": "page", "params": {"type": "frame", "name": "Home — Desktop", "width": 1440, "height": 900,
    "props": {"layout": "vertical", "padding": [0, 0, 0, 0], "gap": 0, "fill": "#FFFFFF"}}},
  {"command": "node.create", "as": "hero", "params": {"type": "frame", "name": "Hero", "parent": {"$ref": "page"},
    "props": {"layout": "vertical", "padding": [96, 120, 96, 120], "gap": 24, "sizingH": "fill", "fill": "#0F172A"}}},
  {"command": "node.create", "params": {"type": "text", "text": "Build faster", "name": "Heading", "parent": {"$ref": "hero"},
    "props": {"fontFamily": "Plus Jakarta Sans", "fontSize": 56, "fontWeight": 800, "fills": ["#FFFFFF"]}}},
  {"command": "node.create", "as": "cards", "params": {"type": "frame", "name": "Cards", "parent": {"$ref": "page"},
    "props": {"layout": "grid", "columnTracks": ["1fr", "1fr", "1fr"], "columnGap": 24, "rowGap": 24, "padding": 120, "sizingH": "fill"}}}
]}
```

   - Each container a frame with `layout` (vertical, horizontal or grid); its layers `sizingH`/`sizingV` `fill` or `hug`; x/y only for layers on top (`absolute: true`).
   - Spacing from one scale (8, 16, 24, 32 …). Anything that repeats: one component (`component.create`), then `instance.create`.
   - A step's answer is reachable by later steps: `{"$ref": "name"}` (its id) or `{"$ref": "name", "field": "ids/0"}`.
   - A layer that already exists can be named instead of its id: `"ids": ["Beranda/Header/Judul"]` (a path from the screen down) or its whole name when only one layer has it. A name several layers share is refused with the list. Every change answers with `layers`: the id, name and path of what it changed: check it is the layer you meant.
4. Check: `run_command design.lint {"ids": [<frame>]}` names what is broken (text cut off or overflowing its box, layers outside their screen or clipped away, a font the server lacks, low contrast); then `screenshot {"ids": [<frame>]}` (1400 px at most; `render_start`/`render_result` for long pages), `find_nodes` (`allPages: true` for every page), `compare_reference` against a picture of what it should be.
5. Saving is automatic: `saved: true`, or `saved: "pending"` (on its way; carry on — a later answer says when it is saved, or `failed` with why).
6. Speed: the calls of one session run one after another. Put work in one `batch` or in the `items` of `place_svg`, `place_icon` and `place_image_url`. `durationMs` in each answer is the server's time; the rest is the network.
7. Retrying: give a call that changes the design an `opId`; the same `opId` again returns the first answer instead of running twice. After a long pause or a connection error, `ping` says whether the session is alive and which file it has open; a session the server lost (it restarted) goes on with the same id, on the file you opened last. A server that is full answers 503 with `Retry-After`: wait that long.
8. Fonts: `run_command text.fonts` lists what the server has; a call naming another family answers with a warning. `measure_text` sizes text before you size its box.
"##,
    },
    Guide {
        name: "sub-agents",
        title: "Several agents in one file at once",
        description: "A recipe for splitting a design between sub-agents that work side by side: who does what, how they share, and how to bring the work together.",
        text: r##"# Several agents in one file at once

Each agent is its own MCP session; a person may have 16 open. Calls within a session run one after another, so parallel work needs several sessions, not several calls at once.

## Plan (the lead agent)
1. Open the file, `snapshot_save {"label": "Before the agents"}`.
2. Make the skeleton yourself: the page frame and one empty frame per part (Header, Hero, Features, Footer …), with their sizes and the page's layout. Note each part's frame id.
3. Take one reference picture per part (a screenshot of the source, cropped to the part) and upload it once: `create_upload` then `curl -T part.png <url>`; note each asset id. Check every picture before handing it out: an empty or wrong reference misleads every agent given it.
4. Write each agent's brief: its frame id (it works **only inside** it), its reference asset, the fonts and colours to use (from `text.fonts` and the design), and what to report.

## Each sub-agent
1. `open_file {"file": "<id>", "as": "Agent B — Features"}`: people and other agents see its cursor by that name.
2. Read its frame: `get_node {"id": <frame>, "depth": 3}` or `design_context`.
3. Build or fix inside its frame only, in batches; never move or delete layers outside it.
4. Check with `compare_reference {"id": <frame>, "asset": "<id>"}` and `screenshot`; fix what differs; repeat at most a few times.
5. Report: what it changed, what it approximated, what it couldn't do.

## Bring it together (the lead agent)
1. `screenshot` the whole page (`render_start` for a long one) and check the joins between parts.
2. `find_nodes` on the page's top level: layers outside the parts' frames are strays — move or delete them.
3. `tidy_structure {"id": <page>, "dryRun": true}`, then without dryRun if the plan is right.

Cost: every sub-agent reads the file from the start. Give each a small, clear brief and the ids it needs rather than the whole file.
"##,
    },
    Guide {
        name: "prototyping",
        title: "Clickable prototypes",
        description: "How to wire screens into a prototype: interactions, overlays, back, variables, flows and a link to present it.",
        text: r##"# Clickable prototypes

Screens are top-level frames on a page. Interactions live on the layer people click (a button frame, an icon).

## Navigate on click
```json
{"command": "proto.interaction.add", "params": {"id": <button>, "trigger": {"type": "onClick"},
  "action": {"type": "navigate", "dest": <next screen frame>}, "transition": {"type": "smartAnimate"}, "durationMs": 300, "easing": "easeOut"}}
```
Short form: `{"id": <button>, "dest": <frame>}` is a click that navigates.

## Many links at once: proto.wire
Find layers by name, text or type and link them by screen name, all in one call and one undo step (wiring
again replaces the layers' click, so it doesn't stack). A sidebar repeated on every screen is one rule per item:
```json
{"command": "proto.wire", "params": {"rules": [
  {"from": {"name": "Nav Dokumen"}, "to": "Dokumen"},
  {"from": {"text": "Lihat semua tugas", "screen": "Beranda"}, "to": "Tugas"},
  {"from": {"name": "Close", "type": "FRAME"}, "action": {"type": "closeOverlay"}}
], "dryRun": true}}
```
`dryRun` lists what would be linked; drop it to wire. `find_nodes {screen, depth}` looks inside one screen.

## Check it without a browser
- `proto.graph {}`: every link of the page (from screen, via layer, trigger, action, to).
- `proto.check {}`: dead links, unreachable screens, dead ends, overlays nothing closes.
- `proto.test`: walk the prototype as a person would and check where it lands; failed steps are listed and the walk goes on:
```json
{"command": "proto.test", "params": {"start": "Beranda", "steps": [
  {"click": "Dokumen"}, {"expect": {"screen": "Dokumen"}},
  {"click": "Buat dokumen"}, {"expect": {"overlay": "Form dokumen", "text": "Simpan"}},
  {"click": "Batal"}, {"expect": {"overlay": null}},
  {"wait": 2000}, {"back": true}, {"key": "Escape"}
]}}
```

## Other actions
- Back: `"action": {"type": "back"}`.
- Overlay (a dialog, a menu): `"action": {"type": "openOverlay", "dest": <overlay frame>, "position": "center", "background": "#00000066"}`; close it with `{"type": "closeOverlay"}`.
- Hover and delays: `"trigger": {"type": "mouseEnter"}`, `{"type": "afterDelay", "ms": 2000}` (a splash screen).
- State without extra screens: a variable (`variable.create`) changed by `{"type": "setVariable", "variable": "loggedIn", "value": true}` and a `conditional` action: `{"type": "conditional", "blocks": [{"expression": "attempts >= 3", "actions": [...]}, {"actions": [...]}]}`.
- A link out: `{"type": "openUrl", "url": "https://…"}`.

Put all of a flow's interactions in **one** `batch` (one undo step).

## Flow and check
1. `run_command proto.flow.add {"start": <first screen>, "name": "Login"}`.
2. `get_node {"id": <button>}` shows its `interactions`; `inspect_document` shows the page's `flows`.
3. `run_command proto.link {"start": <first screen>}` gives a link that presents it from there; people open it from the file.
4. A picture of a screen on a device, for a deck or a store page: `run_command mockup.place {"device": "iphone", "screen": <frame>}` (android, ipad, macbook, desktop or a device's name; `bars: false` without the status bar) puts the device beside the frame with the screen on it. A screen that is a component stays live on it; another frame goes on as a picture of it now, so place it again after changing it.

## A login flow, for example
Screens: Login, Login — error, Forgot password, Home. On Login: the "Sign in" button navigates to Home (or, with a variable and `conditional`, to Login — error after a wrong password); "Forgot password?" navigates to Forgot password; there, "Back" goes back. Mark Login as the flow's start.
"##,
    },
    Guide {
        name: "import-web-page",
        title: "A web page as a design",
        description: "Taking a page into the file with dom_snapshot_script and import_dom, at each width, and what to check after.",
        text: r##"# A web page as a design

1. In a browser you control, set the width (1440 for desktop, 390 for a phone), load the page, scroll to the bottom and back (pictures that load as they scroll come in only then).
2. Run `dom_snapshot_script`'s script (`page.evaluate(script)`). Small: pass it as `snapshot`. Large (more than a few MB): `create_upload {"kind": "snapshot"}`, `curl -T snapshot.json <url>`, then `import_dom {"upload": "<id>"}`.
3. `import_dom` makes one frame named with the width; flex and grid become auto layout and grids, fonts the server has are used by their real names, icons come in at their size and colour.
4. Read the answer: `pictures.failed`, `fixedLeftOut` (floating buttons left out; `fixed: "keep"` keeps them), `leftOut` (colours or backgrounds it couldn't read), `truncated`.
5. Check it: `screenshot` part by part, or `compare_reference` with a screenshot of the page at the same width. Fix what differs.
6. Another width: a second snapshot and import (`x` beside the first).
7. Make it a system, so a change is made once: `run_command design.tokenize {"ids": [<frames>], "dryRun": true}` lists the colours used again and again; without dryRun they become colour variables (red-600, grey-200…) every layer is bound to, so `variable.set {"variable": "red-600", "value": "#1D4ED8"}` recolours them all. Then `tidy_structure {"id": <frame>, "components": true}` turns repeated parts (top bar, bottom nav, cards) into one component with instances: edit the component and every instance follows. Several screens: tokenize them in one call (all their ids) so they share the variables.
"##,
    },
    Guide {
        name: "pictures-and-icons",
        title: "Pictures and icons",
        description: "Where pictures, videos and icons come from, how to place many at once and how to change a video.",
        text: r##"# Pictures and icons

- From the web: `place_image_url {"items": [{"url": "https://…", "parent": <frame>, "x": 0, "y": 0, "width": 320}]}` — fetched together, one undo step. `target` puts a picture on an existing layer (in place of its picture; `append: true` adds it over).
- From the person's computer or your sandbox: `create_upload`, `curl -T file <url>`, then `place_asset {"asset": "<id>"}`. Kept pictures: `list_assets`.
- Icons: `run_command icons.search {"query": "arrow"}`, then `place_icon {"items": [{"name": "arrow-right", "size": 20, "color": "#1E40AF", "parent": <button>}]}`. In your own batch: `icons.insert` with `as`, then `node.reparent` into the frame.
- SVG markup (logos): `place_svg {"items": [{"svg": "<svg …>", "parent": <frame>, "width": 120}]}`.
- Screenshots you are shown draw transparent parts over a light checkerboard: they are transparent in the design. `screenshot {transparent: true}` keeps them transparent; for a picture to use elsewhere, `export` (it can give a download link).
- Videos (MP4 or MOV with H.264 or HEVC, WebM with VP9 or AV1): `create_upload`, `curl -T clip.mp4 <url>`, then `place_asset {"asset": "<id>", "width": 640}` — a layer filled with the video. Change it with `edit_video {"id": <layer>, "x": 0, "y": 0, "scale": 1.5, "rotation": 15, "opacity": 0.9, "cornerRadius": 16, "mode": "fit", "autoplay": true, "loop": true}` (any of them, one undo step; `scale` and `rotation` keep its centre). Screenshots show its first frame; people play it on the canvas and in a presented prototype. No sound is played.

## A video, step by step
```json
create_upload {"name": "promo.mp4"}
// curl -T promo.mp4 "<upload url from the answer>"
place_asset {"asset": "<asset id from the answer>", "parent": <frame>, "width": 640}
edit_video {"id": <the layer place_asset made>, "mode": "fill", "cornerRadius": 24, "autoplay": true, "loop": true, "mute": true}
edit_video {"id": <layer>, "scale": 0.5, "rotation": -8}
```
"##,
    },
    Guide {
        name: "sharing",
        title: "Sharing a file and its prototype",
        description: "The file's one share link (access, off, guests without an account) and a page's public prototype link (fill, fit or on a device), with examples.",
        text: r##"# Sharing a file and its prototype

Both tools work on the open file and need editor or owner access. Give the person the links; don't open them yourself.

## The file's share link
Each file has **one** share link; its address never changes. It gives viewer, commenter or editor access, or it is off.

```json
share_link {}                          // read: {"link": "https://…/s/…", "access": "viewer", "on": false}
share_link {"access": "commenter"}     // owners: on, anyone with it may comment
share_link {"access": "editor"}        // owners: anyone with it may edit
share_link {"access": "off"}           // owners: lets nobody in (same address when turned on again)
```

- People who are signed in get the access in their own name. People who aren't join as **guests**: a name from an Indonesian dish ("Rendang (Tamu)", "Soto (Tamu)", …) with a picture of that dish, shown to everyone in the file.
- Editors read the link; only owners change it. Inviting people by email stays in the Share dialog.
- Turning it off, or lowering its access, takes effect at once for people already in the file through it.

## A page's public prototype link
`<portal>/<8-character code>/<file name>/<page name>`: anyone may open it, no account, full-window, no header. One link per page (the same code each time); the names follow renames.

```json
prototype_link {}                                                  // the page you are on, filling the window
prototype_link {"page": 12, "view": "fit"}                         // the whole screen fits the window
prototype_link {"page": 12, "view": "device", "device": "iPhone 17"} // in a device frame
```

- `fill` (default): the screen's width fills the window and a tall screen scrolls. Best for web dashboards and landing pages.
- `fit`: the whole screen is visible, scaled down. Good for showing a layout at a glance.
- `device`: inside a device frame; leave `device` out for the page's own (Prototype settings) or one that suits the screen's width.
- It starts at the page's flow start (`proto.flow.add`), else its first screen. Clicks, overlays and scrolling work as in Present; comments and layer details are not shown.

## Making a dashboard scroll with its sidebar in place
A screen taller than the window scrolls. A side column the full height of the screen (a sidebar, touching the left or right edge, at most about a third of its width) stays in place by itself. For anything else that must stay put — a top bar, a floating button — or a sidebar that isn't full height, set it yourself:

```json
set_properties {"ids": [<top bar>, <sidebar>], "props": {"scrollPosition": "fixed"}}
```

Check with `prototype_link` and give the person the link.
"##,
    },
    Guide {
        name: "design-brief",
        title: "Designing well from a short request",
        description: "Before a new design: gather what it needs (ask, offer options, or decide), keep it in the design brief, make the design system and tie the screens to it, check and review, and work with the people editing the brief; with examples the portal's tests run.",
        text: concat!(
            r##"# Designing well from a short request

People ask "design me a dashboard for a boarding-house app" and expect something good. A short request lacks what a good design needs; this is how to get it without tiring them. Do it for **every new design request**, without being asked. Skip it only when you are changing an existing design.

## 1. Read the brief and choose a mode
`design_brief {}` shows what the file's brief has, what is missing (`readiness.missing`), whether the file has a design system, and `next`. Once the page "00 · Design System" exists, the brief also shows there as a document layer named "Design brief" (`layer`), rewritten as it changes: people read it in the editor, and a line they edit (`- **palette**: …`) comes back as their answer (source `user`, via `editor`) the next time you read the brief. Say so to the person.

Choose the mode from how the person wrote:
- **guided** (default): a short request or an idea ("desainkan dashboard aplikasi kos", "make a landing page for my café"). Ask first.
- **autopilot**: they don't want questions ("terserah kamu", "langsung aja", "skip", "you decide", "just make it"), or they choose to skip your questions at any point (a form they only close or decline is not that: ask in the chat instead). Decide everything yourself at the highest standard. `design_brief {"mode": "autopilot"}`.
- **systematic**: they gave a detailed specification (pages, colours, fonts, contents). Don't invent features, pages or content: ask only for what is truly missing; what stays open gets minimal neutral defaults, saved with source `assumed`. `design_brief {"mode": "systematic"}`.

Switch whenever they show it: "udah, kamu tentukan sisanya" mid-way means autopilot for what is left.

## 2. Ask: at most 5 questions a round, at most 2 rounds
In the person's language, lowest tier first:
- **core**: purpose ("Aplikasi ini untuk apa, masalah apa yang diselesaikan?"), audience ("Siapa yang memakainya?"), platform ("Web, HP, atau keduanya (responsif)?"), key features ("Fitur apa yang paling penting?"), pages ("Halaman apa saja yang perlu?").
- **identity**: app name, logo ("Sudah ada logo?"), palette, fonts, style, references ("Ada aplikasi atau situs yang ingin ditiru gayanya?").
- **detail**: what each page shows (`pageContents`), the components each page uses (`components`), the main flows step by step (`flows`), rules and don'ts (`rules`), comfort of use: accessibility, density, reading level (`usability`), the person's language (`language`: the brief's layer is written in it), layout, an existing design system, and the spec for `design.system` (`system`). Draft these yourself and show them.

A placeholder (`-`, `tbd`, `terserah`, `none`) is not an answer and is refused: when the person leaves it to you, decide and save it as `assumed`. "none" is an answer only for logo, references and rules. Pass back the `version` of the last answer when you change the brief: if another agent changed it since, the change is refused with the brief as it is now.

After two rounds, assume the rest (not in systematic mode), unless the person asks for more questions: then `design_brief {"more": true}` allows another round (up to three more). Every way of asking offers them "ask me more" and "skip, decide for me".

### Asking, best way first
1. **Your own question form**, if you have one (a tool that asks the person with choices): use it.
2. Otherwise **`ask_user`**: the client draws a form, or the portal shows one in the chat (palettes as swatches, fonts as samples), or it gives you numbered text to paste. Its answer's `via` says which.
3. In plain text, the format is:
```
1. Warna apa yang cocok?
   A. Teal tenang (#0F766E, #F0FDFA, aksen #F59E0B): rapi, terpercaya
   B. Biru profesional (#1D4ED8, #EFF6FF, aksen #F97316): formal, jelas
   C. Hijau segar (#15803D, #F0FDF4, aksen #EAB308): ramah, alami
   Atau tulis jawaban sendiri.
Balas misalnya "1A, 2C, 3: …".
```

### Options
- 3-4 concrete options per hard question, clearly different, each fitting the purpose and audience in the brief. Say what each feels like, not only hex codes.
- Always leave room for their own answer.
- A vague answer ("yang lebih kalem", "something warmer") means new options narrowed that way. Repeat until it is settled.
- Examples: palettes (name, hex codes, feeling); font pairs ("Plus Jakarta Sans + Inter: modern, ramah"; "Manrope + Source Sans 3: tegas, rapi"); styles ("clean and calm", "bold and colourful", "dense, data-first", "soft and friendly"); layouts ("sidebar + top bar", "top navigation + cards", "table with filters").
- Fonts: offer families the server has (`run_command text.fonts`).

### Saving
`design_brief {"set": {...}, "source": "user" | "chosen" | "assumed"}` and `{"asked": true}` once per round. `ask_user` saves the answers of questions with a `field` itself.

## 3. Autopilot: decide at the highest standard
Name, logo (a wordmark with `place_svg` or an icon with `place_icon`), palette, fonts, pages, features, audience, layout: decide them as a senior designer would for this context, realistic for the person's country and field. Save them with source `assumed`. Never fall back to something plain: a bold, coherent guess the person can curate beats a safe, empty design.

## 4. Design system first
When `next.step` is `design-system`: make the system from the brief in one step with `design.system`, then the base components with `design.components`. `run_command design.system {}` (no spec) only reports what is there.

### What the page "00 · Design System" holds
`design.system` writes it, first in the file, and keeps it up to date:
- **Variables**, in three collections:
  - `Primitives`: a ramp of 10 steps per colour, from pale to deep: `Primary/50` … `Primary/900`, the same for `Secondary` and `Accent` when the spec has them, and `Neutral` (tinted cool, neutral or warm).
  - `Theme`: the roles screens use, in Light and Dark modes (only one when `modes` asks for it): `Background`, `Surface`, `Surface raised`, `Text`, `Text muted`, `Border`, `Primary`, `Primary hover`, `On primary`, `Focus`, `Secondary` and `Accent` (when given), `Success`, `Warning`, `Danger`, `Info`. Bind to these, not to the ramps.
  - `Sizes`: `Space/4` … `Space/64` on a 4 grid, `Space/8` … `Space/128` on an 8 grid (by their value in px), `Radius/S`, `Radius/M`, `Radius/L`, `Radius/Full`, `Border/Default`, `Border/Focus`, `Icon/Size`, `Icon/Stroke`.
- **Text styles**: `Display`, `Heading 1`, `Heading 2`, `Heading 3`, `Body large`, `Body`, `Body small`, `Caption`, `Label`, `Code`, in the heading, body and mono fonts (nothing under 12 px).
- **Shadow styles** `Shadow/S`, `Shadow/M`, `Shadow/L`, lighter or stronger with the elevation.
- The **review settings** `design.audit` uses: the spacing grid, the radii, the brand colours and the contrast target.
- A text layer **"Design guidelines"**: the rules in words, for people and agents.
- A frame **"Components"** that `design.components` fills: `Button` (Type Primary, Secondary, Ghost × State Default, Hover, Disabled; text property `Label`), `Input` (State Default, Focus, Error; `Label` and `Value`) and `Card` (`Title`, `Body`, holding a Button).
- The document layer **"Design brief"**: the brief, written by the portal for people (see 7).

### From the brief to the spec
Take the spec from the brief and save it in the brief's `system` field, so another session makes the same system:
- **palette** → `primary` (the main colour), `accent` (the one bold accent), `secondary` if there is one, `neutral` (cool for blues and greens, warm for reds, browns and yellows), and `success`, `warning`, `danger`, `info` only when the person named them.
- **fonts** → `headingFont`, `bodyFont` (and `monoFont` for code or numbers). Check them with `run_command text.fonts`.
- **style** → `radius` (sharp: formal, dense; soft: neutral; round: friendly; pill: playful), `elevation` (flat: minimal; subtle: most apps; raised: cards that float), `spacing` (4: dense data; 8: airy), `scale` (compact for data-heavy screens, large for older users or reading).
- **platform** → `platform` (responsive is `both`); **usability** → `contrast` (`aaa` when they need high contrast), `scale`; **appName** → `product`; **purpose** → `description`; **audience** → `audience`; **language** → `language`.

`design_brief {"set": {"system": {...}}, "source": "assumed"}` (or `chosen` when the person picked it), then the same spec in `design.system`.

Example, in one `batch`:
```json
"##,
            design_system_example!(),
            r##"
```
Then set `designSystem {"status": "made"}`. A file with an older frame named "Design System", or a system already made: bidtech://guide/design-system.

### Changing it later, without copies
Run `design.system` again with the whole spec, changed where it should change (a new `primary`, other fonts, `radius: "round"`). It updates the same variables, styles, settings and guidelines in one undo step and makes nothing twice; screens bound to the variables and styles follow by themselves. `design.components` keeps components that are already there (`kept`). Save the changed spec in `system` too.

## 5. Screens that don't look generic
- Realistic content for the person's context: for a boarding-house app, kos names, room numbers, prices in rupiah (Rp850.000), Indonesian tenant names, due dates. Never lorem ipsum.
- A clear type hierarchy (one display size, two or three heading sizes, body, caption).
- One bold accent colour; neutrals for the rest; status colours only for status.
- Spacing from the 4/8 scale, the same everywhere; auto layout and grids, not loose x/y.
- Empty, error and loading states for the main lists and forms.
- Convincing sample data: totals that add up, dates that make sense.
- Components for everything that repeats.

### Tie every screen to the system
In the same `batch` that makes a screen:
- colours: `variable.bind {"ids": [frame], "field": "fill", "variable": "Background"}`; text colour: `field: "fill"` on the text with `Text` or `Text muted`; strokes: `field: "stroke"` with `Border`;
- spacing: `field: "gap"`, `"paddingHorizontal"`, `"paddingVertical"` (or `paddingTop`…) with `Space/16`, `Space/24`…; corners: `field: "cornerRadius"` with `Radius/M`;
- text: `style.apply {"ids": [text], "style": "Heading 2"}` (`Body`, `Caption`…), then bind its colour;
- components: `instance.create {"component": <Button id from design.components' made>, "parent": frame}`, then `instance.setProperties {"ids": [instance], "properties": {"Label": "Bayar sekarang", "Type": "Secondary"}}`. Never leave the sample text (Button, Label, Card title): the check reports it.

Checklist before handing over: every screen uses the variables and text styles; nothing overflows or overlaps; text contrast at least 4.5:1; a screenshot of each screen looked at.

While building, save each page's frames (`built`: `{"Beranda": [12]}`; a frame named like the page counts by itself), the contents, layouts and components you chose (source `assumed`), and what you decided on your own (`decisions`).

## 6. Check, then review
When `next.step` is `check`: `run_command design.audit {"ids": <next.frames>, "minSeverity": "medium"}` and `run_command proto.check {}`. Fix with `design.fix {"ids": <frames>}` where it can, the rest yourself; save what you found in `review` (`{"stage": "check", "severity", "finding", "page", "frame", "status": "open|fixed|accepted"}`, the whole list each time), then `stages: ["check"]`. Accept a finding only with a reason in it.

### What the findings mean and how to fix them
| Rule or kind | What it means | How to fix it |
|---|---|---|
| `color.contrast` | Text or an icon doesn't stand out enough from what is behind it (4.5:1 for text, 3:1 for large text and graphics). | Bind the text to `Text` or `On primary`, or a darker step; `inspect.contrast {id}` gives the nearest colour that passes. |
| `layout.text-overflow` | Text is longer than its box and is cut or runs out. | Let the text box grow (auto height), wrap it, shorten the content, or widen the parent. |
| `layout.clipped` | A fixed-size auto layout frame cuts off children that don't fit. | Let the frame hug its content, make it scroll, or remove what doesn't belong. |
| `layout.overlap` | Layers outside auto layout overlap partly, screens overlap on the page, or content spills past a clipping frame. Always on. | Put the layers in auto layout, move or resize them, or move the screens apart. |
| `instance.default-content` | An instance still shows its component's sample text. Always on. | `instance.setProperties` (Label, Title, Body…) or `node.set {"characters"}` with the real content. |
| `token.hardcoded-color` | A fill or stroke is a raw colour, not a variable or style. | `variable.bind` it to a Theme role; `design.fix` binds exact matches. |
| `token.off-system-spacing` | A gap or padding is neither bound nor on the spacing scale. Only when the file has `Space/…` variables. | `variable.bind` gap or padding to a `Space/` variable, or `design.fix {"rules": ["spacing.off-grid"]}`. |
| `token.off-system-size` | A corner radius not among `Radius/…`, or an unstyled text's size not among the text styles. Only when the file has those. | Bind `cornerRadius` to `Radius/S`, `M`, `L` or `Full`; `style.apply` a text style. |
| `dead-link` (proto.check, high) | An interaction leads to a layer that is gone. | Point it at a screen that exists, or remove it. |
| `no-flow` (low) | Several screens and no flow: the prototype starts at the first frame. | `proto.flow.add {"start": <first screen>, "name": …}`. |
| `unreachable` (medium) | No link from a flow's start reaches the screen. | Link to it from where people would come, or give it its own flow. |
| `dead-end` (high) | A screen people reach has no way on and no Back. | Add a back interaction or a link onwards. |
| `overlay-no-close` (high) | An overlay nothing closes. | A close button (`closeOverlay`), or open it with close on a click outside. |
| `static-states` (medium) | A component set has Hover, Pressed, Selected or Open variants, but nothing switches to them. | Change-to interactions on its variants (onHover → Hover), or accept it when the states are only for the developers, saying so. |

`design.rules {}` lists every rule with its severity.

### Review: as the people who will use it
When `next.step` is `review`: go through each flow and each page as the person's users would, case by case, and hold it against the purpose, audience, rules and don'ts and usability in the brief:
- **empty**: no data yet (no rooms, no bills): a friendly line and the first action, not a blank list;
- **error**: a failed payment, a wrong password: what happened and what to do, next to where it happened;
- **loading**: skeletons where the content will be, the layout not jumping;
- **long text**: long names, addresses and amounts (Rp12.500.000) don't break the row;
- **first use**: what a new person sees first and what they do first;
- **no permission**: what a person without rights sees instead of the action;
- **slow network**: what shows while waiting, and that tapping twice doesn't pay twice.

Critique like a senior designer, fix, and save each finding with stage `ux`, then `stages: ["check", "review"]`. Nothing high may stay open. A good entry names the case, the page and the fix:
```
{"stage": "ux", "severity": "high", "case": "empty", "page": "Tagihan", "finding": "No bills this month showed an empty list; added 'Belum ada tagihan bulan ini' with a 'Buat tagihan' button", "status": "fixed"}
```
Not: `{"finding": "looks fine"}` or `{"finding": "improve UX"}`.

## 7. Working with the people in the file
Once the page "00 · Design System" exists, the portal writes the brief there as a document layer named **"Design brief"** (its id is `layer` in each answer), beside "Design guidelines", and rewrites it as the brief changes:
- It is written in the brief's language (its `language` field, saved from `ask_user`'s `lang` when it has none, else the system spec's): save `language` early. Each field is a line: `- **palette**: Teal tenang: #0F766E _(chosen)_`; in Indonesian the key stays and a label goes beside it: `- **palette** (Warna): Teal tenang _(dipilih)_`. The badge says where it came from: said (the person said it), chosen (they picked your option), assumed (you decided). Lists, page contents, flows, components, the assumptions, your decisions and the check and review findings follow as their own sections.
- People change a line in the editor: the text after the field's name. On your next `design_brief` call the portal reads the layer, keeps what they changed as their answer (source `user`, via `editor`) and says which fields in `notes`. Read them and redo what they affect.
- Not editable there: `pageContents`, `components`, `flows`, `built`, `review` and the lifecycle fields. Those change only through `design_brief`; ask the person in the chat and save it.
- Say to the person, once, that they can read and correct the brief there.

## 8. Summary for the person
When `next.step` is `done`, end in the chat with: what you made (screens, design system), what they said and chose, **everything you assumed** (`readiness.assumed`, `decisions`), and what the check and the review found and fixed, so they can curate it.

## 9. Worked examples
Each example is the calls in order: `tool` and its `args`, and what the answer then shows (`expect`, by path; `null` means absent). A string `"$path"` stands for the value at that path in the same agent's previous answer: `"$version"` is the brief's version you just read, `"$next.frames"` the frames to check. Calls with `agent` come from another session in the same file. The portal's tests run every example.

**1. Guided, from the first question to done (KosKu).**
```json
{"example": "guided", "calls": [
  {"tool": "design_brief", "args": {}, "expect": {"mode": "guided", "next.step": "ask"}},
  {"tool": "design_brief", "args": {"version": "$version", "asked": true, "source": "user", "set": {
    "purpose": "Kelola kos: kamar, penyewa, tagihan bulanan", "audience": "Pemilik kos kecil, 1-3 rumah, terbiasa WhatsApp",
    "platform": "mobile", "features": ["Tagihan otomatis", "Status kamar", "Pengingat jatuh tempo"], "pages": ["Beranda", "Tagihan"],
    "language": "id"}},
    "expect": {"readiness.missing.core": [], "next.step": "ask"}},
  {"tool": "design_brief", "args": {"version": "$version", "asked": true, "source": "chosen", "set": {
    "appName": {"value": "KosKu", "source": "user"}, "logo": "none", "palette": "Teal tenang: #0F766E, aksen #F59E0B",
    "fonts": "Plus Jakarta Sans + Inter", "style": "tenang, rapi, ramah", "references": "none"}},
    "expect": {"readiness.ready": true, "next.step": "design-system"}},
  {"tool": "design_brief", "args": {"version": "$version", "source": "assumed", "set": {"system": {"product": "KosKu", "platform": "mobile",
    "language": "id", "primary": "#0F766E", "accent": "#F59E0B", "neutral": "cool", "headingFont": "Poppins", "bodyFont": "Inter",
    "radius": "round", "modes": "light", "tone": "tenang, rapi"}}}},
  {"tool": "batch", "args": {"commands": [
    {"command": "design.system", "params": {"spec": {"product": "KosKu", "platform": "mobile", "language": "id", "primary": "#0F766E",
      "accent": "#F59E0B", "neutral": "cool", "headingFont": "Poppins", "bodyFont": "Inter", "radius": "round", "modes": "light",
      "tone": "tenang, rapi"}}},
    {"command": "design.components", "params": {}}]}},
  {"tool": "batch", "args": {"commands": [
    {"command": "node.create", "as": "home", "params": {"type": "frame", "name": "Beranda", "x": 0, "y": 1200, "width": 390, "height": 844,
      "props": {"layout": "vertical", "gap": 16, "padding": 24}}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "home"}], "field": "fill", "variable": "Background"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "home"}], "field": "gap", "variable": "Space/16"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "home"}], "field": "paddingHorizontal", "variable": "Space/24"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "home"}], "field": "paddingVertical", "variable": "Space/24"}},
    {"command": "node.create", "as": "hello", "params": {"type": "text", "parent": {"$ref": "home"}, "characters": "Halo, Bu Sari"}},
    {"command": "style.apply", "params": {"ids": [{"$ref": "hello"}], "style": "Heading 2"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "hello"}], "field": "fill", "variable": "Text"}},
    {"command": "node.create", "as": "due", "params": {"type": "text", "parent": {"$ref": "home"},
      "characters": "3 tagihan jatuh tempo minggu ini: Rp2.550.000"}},
    {"command": "style.apply", "params": {"ids": [{"$ref": "due"}], "style": "Body"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "due"}], "field": "fill", "variable": "Text muted"}},
    {"command": "instance.create", "as": "open", "params": {"component": "$1.made.button", "parent": {"$ref": "home"}}},
    {"command": "instance.setProperties", "params": {"ids": [{"$ref": "open"}], "properties": {"Label": "Lihat tagihan"}}},
    {"command": "node.create", "as": "bills", "params": {"type": "frame", "name": "Tagihan", "x": 440, "y": 1200, "width": 390, "height": 844,
      "props": {"layout": "vertical", "gap": 16, "padding": 24}}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "bills"}], "field": "fill", "variable": "Background"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "bills"}], "field": "gap", "variable": "Space/16"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "bills"}], "field": "paddingHorizontal", "variable": "Space/24"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "bills"}], "field": "paddingVertical", "variable": "Space/24"}},
    {"command": "node.create", "as": "title", "params": {"type": "text", "parent": {"$ref": "bills"}, "characters": "Tagihan Juni"}},
    {"command": "style.apply", "params": {"ids": [{"$ref": "title"}], "style": "Heading 2"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "title"}], "field": "fill", "variable": "Text"}},
    {"command": "instance.create", "as": "room", "params": {"component": "$1.made.card", "parent": {"$ref": "bills"}}},
    {"command": "instance.setProperties", "params": {"ids": [{"$ref": "room"}],
      "properties": {"Title": "Kamar 12 · Rina Lestari", "Body": "Rp850.000, jatuh tempo 5 Juni"}}},
    {"command": "instance.create", "as": "back", "params": {"component": "$1.made.button", "parent": {"$ref": "bills"}}},
    {"command": "instance.setProperties", "params": {"ids": [{"$ref": "back"}], "properties": {"Label": "Kembali", "Type": "Ghost"}}},
    {"command": "proto.interaction.add", "params": {"id": {"$ref": "open"}, "dest": {"$ref": "bills"}}},
    {"command": "proto.interaction.add", "params": {"id": {"$ref": "back"}, "action": {"type": "back"}}},
    {"command": "proto.flow.add", "params": {"start": {"$ref": "home"}, "name": "Lihat tagihan"}}]}},
  {"tool": "design_brief", "args": {}, "expect": {"next.step": "check"}},
  {"tool": "run_command", "args": {"command": "design.audit", "params": {"ids": "$next.frames", "minSeverity": "medium"}},
    "expect": {"counts.high": 0}},
  {"tool": "run_command", "args": {"command": "proto.check", "params": {}}, "expect": {"counts.dead-end": null, "counts.dead-link": null}},
  {"tool": "design_brief", "args": {}},
  {"tool": "design_brief", "args": {"version": "$version", "source": "assumed", "set": {
    "review": [{"stage": "check", "severity": "medium", "page": "Beranda", "status": "accepted",
      "finding": "Button has Hover and Disabled variants that nothing switches to: accepted, the states are for the developers"}],
    "stages": ["check"], "decisions": ["Tagihan lists this month first", "Back is a ghost button under the bills"]}},
    "expect": {"next.step": "review"}},
  {"tool": "design_brief", "args": {"version": "$version", "source": "assumed", "set": {
    "review": [{"stage": "check", "severity": "medium", "page": "Beranda", "status": "accepted",
      "finding": "Button has Hover and Disabled variants that nothing switches to: accepted, the states are for the developers"},
      {"stage": "ux", "severity": "high", "case": "empty", "page": "Tagihan", "status": "fixed",
       "finding": "No bills this month showed an empty list; added 'Belum ada tagihan bulan ini' with a 'Buat tagihan' button"},
      {"stage": "ux", "severity": "medium", "case": "long text", "page": "Tagihan", "status": "fixed",
       "finding": "A long tenant name pushed the amount off the card; the title wraps to two lines"}],
    "stages": ["check", "review"]}},
    "expect": {"next.step": "done"}}
]}
```

**2. Autopilot: the person says "terserah".** Everything is decided and marked assumed, and what you chose is in `decisions`.
```json
{"example": "autopilot", "calls": [
  {"tool": "design_brief", "args": {"mode": "autopilot"}, "expect": {"mode": "autopilot", "next.step": "decide"}},
  {"tool": "design_brief", "args": {"version": "$version", "source": "assumed", "set": {
    "purpose": "Pesan dan lacak laundry kiloan dari HP", "audience": "Mahasiswa dan pekerja muda di kota, sibuk, serba HP",
    "platform": "mobile", "features": ["Pesan jemput", "Lacak status cucian", "Bayar e-wallet"], "pages": ["Beranda", "Pesan", "Lacak"],
    "appName": "Cucikilat", "logo": "Wordmark Cucikilat with a water drop", "palette": "Biru segar #0369A1, aksen kuning #FACC15, netral dingin",
    "fonts": "Manrope + Inter", "style": "cerah, cepat, ramah", "references": ["aplikasi ojek online"],
    "layouts": "Bottom navigation, cards, one main action per screen",
    "decisions": ["Mobile first: orders are made on the go", "Pick-up time defaults to the next hour"]}},
    "expect": {"readiness.ready": true, "brief.core.purpose.source": "assumed", "brief.identity.palette.source": "assumed",
      "brief.lifecycle.decisions.source": "assumed", "next.step": "design-system"}}
]}
```

**3. Systematic: the person gave a detailed spec.** Only what they listed: one page, no extra features, defaults marked assumed.
```json
{"example": "systematic", "calls": [
  {"tool": "design_brief", "args": {"mode": "systematic", "source": "user", "set": {
    "purpose": "Karyawan masuk ke portal HR", "audience": "Karyawan kantor, di komputer", "platform": "web",
    "features": ["Masuk dengan email dan kata sandi", "Lupa kata sandi"], "pages": ["Masuk"],
    "palette": "#1D4ED8 sebagai warna utama, netral", "fonts": "Inter",
    "pageContents": {"Masuk": "Judul 'Masuk ke Portal HR', email, kata sandi, tombol Masuk, tautan Lupa kata sandi"},
    "system": {"product": "Portal HR", "platform": "web", "primary": "#1D4ED8", "headingFont": "Inter", "bodyFont": "Inter",
      "radius": "soft", "spacing": 8, "modes": "light"}}},
    "expect": {"mode": "systematic", "readiness.ready": true, "next.step": "design-system"}},
  {"tool": "batch", "args": {"commands": [
    {"command": "design.system", "params": {"spec": {"product": "Portal HR", "platform": "web", "primary": "#1D4ED8", "headingFont": "Inter",
      "bodyFont": "Inter", "radius": "soft", "spacing": 8, "modes": "light"}}},
    {"command": "design.components", "params": {"kinds": ["button", "input"]}}]}},
  {"tool": "design_brief", "args": {}, "expect": {"next.step": "build", "next.pages": ["Masuk"]}}
]}
```

**5. Two agents in one brief.** B saves first; A's change from the version it read is refused with the brief as it is now; A redoes it on that version.
```json
{"example": "two-agents", "calls": [
  {"agent": "A", "tool": "design_brief", "args": {}},
  {"agent": "B", "tool": "design_brief", "args": {}},
  {"agent": "B", "tool": "design_brief", "args": {"version": "$version", "set": {"rules": ["Merah hanya untuk error"]}},
    "expect": {"changed": ["rules"]}},
  {"agent": "A", "tool": "design_brief", "args": {"version": "$version", "set": {"usability": "Huruf minimal 16 px"}},
    "expect": {"refused": "*", "brief.detail.usability": null}},
  {"agent": "A", "tool": "design_brief", "args": {"version": "$version", "set": {"usability": "Huruf minimal 16 px"}},
    "expect": {"changed": ["usability"], "brief.detail.rules.value": ["Merah hanya untuk error"]}}
]}
```
Example 4, a file with an older "Design System" frame, is in bidtech://guide/design-system.
"##
        ),
    },
    Guide {
        name: "design-system",
        title: "Working with a file's design system",
        description: "A file that already has a design system, or an older \"Design System\" frame: read it, move the frame onto the system page, change the system without copies, and add components beyond the base kit.",
        text: r##"# Working with a file's design system

For a file that already has a design system, or an older one to bring in. Making one from scratch is in bidtech://guide/design-brief, "Design system first".

## 1. Read what is there
- `run_command design.system {}` (no spec) changes nothing and answers `{page, guidelines, collections, made: 0}`: the page "00 · Design System" (`null` when there is none), the guidelines text, and the collections.
- `design_brief {}`: `readiness.designSystem` counts the variables, text and paint styles and components, says whether the guidelines are there, and gives `frame`, an older top-level frame named "Design System" on another page.
- `run_command variable.list {}` and `run_command style.list {}` list the variables (by collection: Primitives, Theme, Sizes) and the styles with their ids; `run_command design.configure {}` shows the review settings.
- Read the guidelines text and look at the page with a screenshot before you build on it. Build with what is there: don't make a second system beside it.

## 2. An older "Design System" frame
Files made before the page existed often have a frame named "Design System" with colour swatches, type samples and components. Bring it onto the page:
1. Read its colours, fonts and corners (`get_node`, `inspect_document`, a screenshot).
2. `design.system` with a spec of those values, then `design.components`: the page, variables and styles from the frame's look.
3. `object.moveToPage {"ids": [<frame>], "page": <the system page>}`: the frame goes onto the page, beside the new variables, and no longer counts as an older system. Components in it stay components; their instances keep working.
4. Bind the screens' raw colours, spacing and text to the variables and styles (`design.audit` lists them as `token.hardcoded-color`, `token.off-system-spacing`, `token.off-system-size`; `design.fix` binds exact matches).

```json
{"example": "older-frame", "calls": [
  {"tool": "design_brief", "args": {}, "expect": {"readiness.designSystem.frame": "*", "readiness.designSystem.page": null}},
  {"tool": "run_command", "args": {"command": "design.system", "params": {}}, "expect": {"page": null, "made": 0}},
  {"tool": "batch", "args": {"commands": [
    {"command": "design.system", "params": {"spec": {"product": "Toko Sari", "primary": "#B91C1C", "neutral": "warm", "headingFont": "Inter",
      "bodyFont": "Inter", "radius": "soft"}}},
    {"command": "design.components", "params": {}}]}},
  {"tool": "design_brief", "args": {}, "expect": {"readiness.designSystem.page": "*", "readiness.designSystem.frame": "*"}},
  {"tool": "run_command", "args": {"command": "object.moveToPage",
    "params": {"ids": ["$readiness.designSystem.frame"], "page": "$readiness.designSystem.page"}}},
  {"tool": "design_brief", "args": {}, "expect": {"readiness.designSystem.frame": null, "readiness.designSystem.page": "*"}}
]}
```
(The calls are in the format of bidtech://guide/design-brief, "Worked examples": `"$path"` is the value at that path in your previous answer.)

## 3. Change the system
Run `design.system` again with the whole spec, changed where it should be: it updates the same variables, styles and guidelines and makes nothing twice. Save the spec in the brief's `system` field. Screens bound to the variables follow.

## 4. A component beyond the kit
`design.components` makes Button, Input and Card. For others (a badge, a list row, a tab bar), make them on the system page, beside the "Components" frame, built from the system:
- `node.create {"type": "component", "parent": <the system page>, "name": "Badge", "props": {"layout": "horizontal", …}}`, then bind its fill, stroke, padding, gap and corners to Theme and Sizes variables and apply text styles to its text, the way the kit does;
- variants: make each state a component, then `component.combineVariants`; text the instances change: `component.addProperty` (a text property) and `component.bindProperty` to the text;
- check it: `design.audit {"ids": [<component>]}` should report nothing medium or high.

```json
{"example": "extra-component", "calls": [
  {"tool": "batch", "args": {"commands": [
    {"command": "design.system", "params": {"spec": {"product": "KosKu", "primary": "#0F766E", "radius": "round"}}},
    {"command": "design.components", "params": {}}]}},
  {"tool": "run_command", "args": {"command": "design.system", "params": {}}, "expect": {"page": "*"}},
  {"tool": "batch", "args": {"commands": [
    {"command": "node.create", "as": "badge", "params": {"type": "component", "parent": "$page", "name": "Badge", "x": 0, "y": 2000,
      "props": {"layout": "horizontal", "padding": 4, "sizingH": "hug", "sizingV": "hug"}}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "badge"}], "field": "fill", "variable": "Primary"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "badge"}], "field": "cornerRadius", "variable": "Radius/Full"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "badge"}], "field": "paddingHorizontal", "variable": "Space/8"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "badge"}], "field": "paddingVertical", "variable": "Space/4"}},
    {"command": "node.create", "as": "text", "params": {"type": "text", "parent": {"$ref": "badge"}, "characters": "Lunas"}},
    {"command": "style.apply", "params": {"ids": [{"$ref": "text"}], "style": "Caption"}},
    {"command": "variable.bind", "params": {"ids": [{"$ref": "text"}], "field": "fill", "variable": "On primary"}},
    {"command": "design.audit", "params": {"ids": [{"$ref": "badge"}], "minSeverity": "medium"}}]},
    "expect": {"8.counts.high": 0, "8.counts.medium": 0}},
  {"tool": "run_command", "args": {"command": "design.system", "params": {}}, "expect": {"made": 0}}
]}
```
"##,
    },
];

/// A task template: its name, title, what it does, its arguments (name, description, required)
/// and its text (`{argument}` filled in).
struct Prompt {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    args: &'static [(&'static str, &'static str, bool)],
    defaults: &'static [(&'static str, &'static str)],
    text: &'static str,
}

const PROMPTS: &[Prompt] = &[
    Prompt {
        name: "build_page_from_url",
        title: "Build a page from a web address",
        description: "Take a live web page into a portal file as an editable design, at a width, and check it against the page.",
        args: &[
            ("url", "The page's address", true),
            ("width", "Browser width in CSS pixels (default 1440; 390 for a phone)", false),
            ("file", "The portal file to put it in (default: ask, or create one named after the page)", false),
        ],
        defaults: &[("width", "1440"), ("file", "ask, or create one named after the page")],
        text: "Duplicate the web page {url} into the FigCraft portal as an editable design, {width} px wide. File: {file}.\n\nFollow the guide bidtech://guide/import-web-page (read it with resources/read). In short: open the file and snapshot_save; in a browser you control, set the width to {width}, load {url}, scroll to the bottom and back, run dom_snapshot_script's script; import_dom it (upload it with create_upload {\"kind\": \"snapshot\"} when it is large); read pictures.failed, fixedLeftOut and leftOut in the answer; compare part by part with screenshots of the page (compare_reference) and fix what differs; then tidy_structure (dryRun first). Report what came in, what you fixed and what still differs.",
    },
    Prompt {
        name: "parallel_agents",
        title: "Work with several agents at once",
        description: "Split a design task between sub-agents that each work on their own part of the file at the same time.",
        args: &[
            ("task", "What to build or fix, e.g. \"fix the imported home page against bidtech.co.id\"", true),
            ("agents", "How many sub-agents (default 3)", false),
            ("file", "The portal file (default: the one open)", false),
        ],
        defaults: &[("agents", "3"), ("file", "the one open")],
        text: "Do this with {agents} sub-agents working at the same time in the portal file ({file}): {task}.\n\nFollow the guide bidtech://guide/sub-agents (read it with resources/read). You lead: snapshot_save; give each sub-agent its own part (a frame id it alone works inside), a reference picture uploaded once and checked, the fonts and colours to use, and what to report. Each sub-agent opens the file with open_file {\"as\": \"Agent <letter> — <part>\"}, works in batches inside its frame only, checks with compare_reference, and reports. When all are done, look at the whole page, remove strays outside the parts, and report what each did.",
    },
    Prompt {
        name: "prototype_login",
        title: "Prototype a login flow",
        description: "Make (or wire existing) login screens into a clickable prototype with error, forgot-password and signed-in states.",
        args: &[
            ("app", "The product's name (default \"the app\")", false),
            ("device", "Frame preset for new screens (default \"iPhone 16\")", false),
        ],
        defaults: &[("app", "the app"), ("device", "iPhone 16")],
        text: "Make a clickable login prototype for {app} in the open portal file.\n\nFollow the guide bidtech://guide/prototyping (read it with resources/read). Screens: Login, Login — error, Forgot password, Home ({device} frames side by side, built with auto layout, or the file's existing ones if they are there). Wire them in one batch: Sign in navigates to Home; with a variable and a conditional action, a wrong password goes to Login — error instead; Forgot password? opens Forgot password; Back goes back. Add the flow (proto.flow.add, name \"Login\") and give the person proto.link's link. Check each button's interactions with get_node, and report.",
    },
    Prompt {
        name: "tidy_imported_page",
        title: "Tidy an imported page",
        description: "Turn a page frame (imported or drawn freehand) into a structure people can work with: components, auto layout, a spacing scale.",
        args: &[("frame", "The page frame's name or id (default: the largest top-level frame)", false)],
        defaults: &[("frame", "the largest top-level frame")],
        text: "Tidy the page frame {frame} in the open portal file. snapshot_save first. Run tidy_structure {\"dryRun\": true} on it and read the plan: repeated frames that become a component, frames that get auto layout or a grid. If it is right, run it with spacingScale 8. Then screenshot it and check nothing moved more than a few pixels; snapshot_restore if it did. Report the components made and anything left as it was.",
    },
    Prompt {
        name: "share_prototype",
        title: "Share a page as a public prototype",
        description: "Check a page scrolls and keeps its sidebar in place, then give the person its public prototype link (and the file's share link if asked).",
        args: &[
            ("page", "The page's name or id (default the page you are on)", false),
            ("view", "fill, fit or device (default fill)", false),
            ("access", "Also set the file's share link: viewer, commenter, editor or off (owners only; default leave it)", false),
        ],
        defaults: &[("page", "the page you are on"), ("view", "fill"), ("access", "leave it as it is")],
        text: "Share the page {page} of the open portal file as a public prototype, shown as {view}.

Follow the guide bidtech://guide/sharing (read it with resources/read). Check the page's screens with inspect_document and get_node: a tall dashboard screen should keep its sidebar and top bar in place while the rest scrolls; a sidebar the full height of the screen stays put by itself, anything else needs scrollPosition fixed (set_properties). Then prototype_link with the page and view, and share_link with access {access} if it is to change. Give the person the links and say what you set.",
    },
    Prompt {
        name: "design_from_brief",
        title: "Design from an idea",
        description: "Turn a short idea into a good design: gather what it needs (questions with options, or your own decisions), make the design system, build the screens on it, then check and review them.",
        args: &[
            ("idea", "What to design, e.g. \"dashboard aplikasi manajemen kos\"", true),
            ("mode", "guided (ask first, default), autopilot (decide everything) or systematic (a detailed spec: invent nothing)", false),
        ],
        defaults: &[("mode", "guided")],
        text: "Design this in the open portal file: {idea}. Mode: {mode}.

Follow the guide bidtech://guide/design-brief (read it with resources/read). Call design_brief first and follow its `next`: in guided mode ask the person at most 5 questions a round (your own question form if you have one, else ask_user), with 3-4 concrete options and room for their own answer, at most 2 rounds unless they ask for more (design_brief with more: true); if they choose to skip, switch to autopilot and decide yourself (a closed form is not a skip: ask in the chat); in systematic mode ask only for what is missing and invent nothing. Save everything with design_brief and its source, passing back its version. Then follow next.step to the end: design-system (run_command design.system with the spec you saved in the brief's system field, then design.components: the page \"00 · Design System\"); build (the screens with realistic content and every state, bound to the variables, text styles and component instances; save their frames in built and your own calls in decisions); check (design.audit on next.frames and proto.check: fix, save the findings in review, stages [check]); review (each page's cases: empty, error, loading, long text, first use, no permission, slow network: fix, save, stages [check, review]); done. Look at each screen with a screenshot, and end with a summary of what was said, chosen and assumed, and what the check and review found. If the file already has a design system: bidtech://guide/design-system.",
    },
];

/// The portal's guides, for `resources/list`.
pub(super) fn resources() -> Vec<Value> {
    GUIDES
        .iter()
        .map(|g| json!({"uri": format!("{GUIDE_PREFIX}{}", g.name), "name": g.name, "title": g.title, "description": g.description, "mimeType": "text/markdown"}))
        .collect()
}

/// Guide `uri`, for `resources/read`; None when there is no such guide.
pub(super) fn read(uri: &str) -> Option<Value> {
    let name = uri.strip_prefix(GUIDE_PREFIX)?;
    let g = GUIDES.iter().find(|g| g.name == name)?;
    Some(json!({"contents": [{"uri": uri, "mimeType": "text/markdown", "text": g.text}]}))
}

/// The portal's task templates, for `prompts/list`.
pub(super) fn prompts() -> Vec<Value> {
    PROMPTS
        .iter()
        .map(|p| {
            json!({"name": p.name, "title": p.title, "description": p.description,
                "arguments": p.args.iter().map(|(n, d, r)| json!({"name": n, "description": d, "required": r})).collect::<Vec<_>>()})
        })
        .collect()
}

/// Task template `name` with `args` filled in, for `prompts/get`: None when the portal has no
/// such template (FigCraft's own may); Err when an argument it needs is missing.
pub(super) fn prompt(name: &str, args: &Value) -> Option<Result<Value, String>> {
    let p = PROMPTS.iter().find(|p| p.name == name)?;
    let mut text = p.text.to_string();
    for (arg, _, required) in p.args {
        let given = match args.get(*arg) {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        };
        let value = match given.or_else(|| p.defaults.iter().find(|(k, _)| k == arg).map(|(_, d)| (*d).to_string())) {
            Some(v) => v,
            None if *required => return Some(Err(format!("prompt `{name}` needs argument `{arg}`"))),
            None => String::new(),
        };
        text = text.replace(&format!("{{{arg}}}"), &value);
    }
    Some(Ok(json!({"description": p.description, "messages": [{"role": "user", "content": {"type": "text", "text": text}}]})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompt_names_a_guide_that_exists_and_fills_its_arguments() {
        for p in PROMPTS {
            let mut args = serde_json::Map::new();
            for (name, _, _) in p.args {
                args.insert((*name).to_string(), json!(format!("<{name}>")));
            }
            let got = prompt(p.name, &Value::Object(args)).unwrap().unwrap();
            let text = got.pointer("/messages/0/content/text").and_then(Value::as_str).unwrap();
            for (name, _, _) in p.args {
                assert!(!text.contains(&format!("{{{name}}}")), "{}: `{name}` left unfilled: {text}", p.name);
            }
            for guide in text.split(GUIDE_PREFIX).skip(1) {
                let name: String = guide.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                assert!(read(&format!("{GUIDE_PREFIX}{name}")).is_some(), "{} names a guide that isn't there: {name}", p.name);
            }
        }
        assert!(prompt("build_page_from_url", &json!({})).unwrap().is_err(), "a required argument is asked for");
        assert!(prompt("no_such_prompt", &json!({})).is_none());
    }
}
