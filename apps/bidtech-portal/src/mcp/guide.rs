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
    "headingFont": "Plus Jakarta Sans", "bodyFont": "Inter", "radius": "soft", "modes": "light", "tone": "tenang, rapi"}}},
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

1. `list_files` (or `list_files {"search": "part of a name"}`), then `open_file {"file": "<id>"}`. One file per session.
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
4. Check: `screenshot {"id": <frame>}` (1400 px at most; `render_start`/`render_result` for long pages), `find_nodes`, `compare_reference` against a picture of what it should be.
5. Saving is automatic: `saved: true`, or `saved: "pending"` (on its way; carry on — a later answer says when it is saved, or `failed` with why).
6. Speed: the calls of one session run one after another. Put work in one `batch` or in the `items` of `place_svg`, `place_icon` and `place_image_url`. `durationMs` in each answer is the server's time; the rest is the network.
7. Retrying: give a call that changes the design an `opId`; the same `opId` again returns the first answer instead of running twice.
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
5. Check it: `screenshot` part by part, or `compare_reference` with a screenshot of the page at the same width. Fix what differs; `tidy_structure` makes repeated cards components.
6. Another width: a second snapshot and import (`x` beside the first).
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
- Screenshots you are shown draw transparent parts over a light checkerboard: they are transparent in the design.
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
        description: "Before a new design: gather what it needs (ask, offer options, or decide), keep it in the design brief, make the design system, then build screens that don't look generic.",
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
- **detail**: what each page shows (`pageContents`), the components each page uses (`components`), the main flows step by step (`flows`), rules and don'ts (`rules`), comfort of use: accessibility, density, language (`usability`), layout, an existing design system, and the spec for `design.system` (`system`). Draft these yourself and show them.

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
When `next.step` is `design-system`: make the system from the brief in one step with `design.system`. It writes the page **"00 · Design System"** (first in the file): colour ramps and Theme roles (light and dark when asked), Sizes (spacing, radius), text styles, shadow styles, review settings and a "Design guidelines" text. It keeps what the file already has: run it again with a changed spec to update, never duplicate. `run_command design.system {}` (no spec) reports what is there. Then `design.components` adds the base button, input and card, bound to the Theme and Sizes variables, on the same page.

Spec fields (all optional, the rest are good defaults): product, description, audience, platform (mobile|web|both), language, primary, secondary, accent, neutral (cool|neutral|warm), success, warning, danger, info, modes (light|dark|both), headingFont, bodyFont, monoFont, scale (compact|default|large), spacing (4|8), radius (sharp|soft|round|pill), elevation (flat|subtle|raised), border, iconSet, iconStyle, iconStroke, iconSize, tone, imagery, contrast, notes. Take them from the brief's palette, fonts, style and platform.

Example, in one `batch`:
```json
"##,
            design_system_example!(),
            r##"
```
Then set `designSystem {"status": "made"}`. On every screen bind fills, text colours, gaps and radii to the variables (`variable.bind`), apply the text styles (`style.apply`) and use instances of the components. An older file with a frame named "Design System": run `design.system` with the colours and fonts it uses, and move the rest onto the page.

## 5. Screens that don't look generic
- Realistic content for the person's context: for a boarding-house app, kos names, room numbers, prices in rupiah (Rp850.000), Indonesian tenant names, due dates. Never lorem ipsum.
- A clear type hierarchy (one display size, two or three heading sizes, body, caption).
- One bold accent colour; neutrals for the rest; status colours only for status.
- Spacing from the 4/8 scale, the same everywhere; auto layout and grids, not loose x/y.
- Empty, error and loading states for the main lists and forms.
- Convincing sample data: totals that add up, dates that make sense.
- Components for everything that repeats.

Checklist before handing over: every screen uses the variables and text styles; nothing overflows or overlaps; text contrast at least 4.5:1; a screenshot of each screen looked at.

While building, save each page's frames (`built`: `{"Beranda": [12]}`; a frame named like the page counts by itself), the contents, layouts and components you chose (source `assumed`), and what you decided on your own (`decisions`).

## 6. Check, then review
When `next.step` is `check`: `run_command design.audit {"ids": <frames>, "minSeverity": "medium"}` (contrast, overflow, clipping, overlapping layers, spacing and sizes off the design system, sample text left in instances) and `run_command proto.check {}` (dead links, unreachable screens, dead ends, overlays nothing closes, state variants that never switch). Fix with `design.fix` where it can, the rest yourself; save what you found in `review` (`{"stage": "check", "severity", "finding", "page", "frame", "status": "open|fixed|accepted"}`, the whole list each time), then `stages: ["check"]`.

When `next.step` is `review`: go through each flow and each page as the person's users would, case by case: empty, error, loading, long text, first use, no permission, slow network. Hold it against the purpose, audience, rules and don'ts and usability in the brief. Critique like a senior designer, fix, save the findings with stage `ux`, then `stages: ["check", "review"]`. Nothing high may stay open.

## 7. Summary for the person
When `next.step` is `done`, end in the chat with: what you made (screens, design system), what they said and chose, **everything you assumed** (`readiness.assumed`, `decisions`), and what the check and the review found and fixed, so they can curate it.
"##
        ),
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
        description: "Turn a short idea into a good design: gather what it needs (questions with options, or your own decisions), make the design system, then the screens.",
        args: &[
            ("idea", "What to design, e.g. \"dashboard aplikasi manajemen kos\"", true),
            ("mode", "guided (ask first, default), autopilot (decide everything) or systematic (a detailed spec: invent nothing)", false),
        ],
        defaults: &[("mode", "guided")],
        text: "Design this in the open portal file: {idea}. Mode: {mode}.

Follow the guide bidtech://guide/design-brief (read it with resources/read). Call design_brief first and follow its `next`: in guided mode ask the person at most 5 questions a round (your own question form if you have one, else ask_user), with 3-4 concrete options and room for their own answer, at most 2 rounds unless they ask for more (design_brief with more: true); if they choose to skip, switch to autopilot and decide yourself (a closed form is not a skip: ask in the chat); in systematic mode ask only for what is missing and invent nothing. Save everything with design_brief and its source. Make the design system first (run_command design.system with a spec from the brief, then design.components: the page \"00 · Design System\"), then the screens with realistic content and every state. Check each with a screenshot, and end with a summary of what was said, chosen and assumed.",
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
