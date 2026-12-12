# Attribution

Every asset bundled in this repository (images, icons, fonts, data files) is listed here with its
author, source and licence. `cargo xtask assets` fails if a file under `assets/`, `docs/brand/` or
`docs/images/` is missing from this list.

FigCraft's user-interface icons are drawn in code (`crates/ui-egui/src/icons.rs`): original work,
MIT OR Apache-2.0. No third-party icon sets are used.

## Assets in this repository

| Path | Author | Source | Licence | Notes |
|---|---|---|---|---|
| `assets/app-icon/` (all files: `figcraft.svg`, `figcraft-small.svg`, `figcraft-*.png`, `figcraft.ico`, `hicolor/`) | The project owner (engraving-style drawing, vectorised) | Original work, see [`assets/app-icon/README.md`](assets/app-icon/README.md); derived files rendered by `cargo xtask icon` | MIT OR Apache-2.0, [`assets/app-icon/LICENSE.txt`](assets/app-icon/LICENSE.txt) | FigCraft app icon (chameleon) |
| `docs/brand/artcraft-logo.svg`, `docs/brand/artcraft-logo.png`, `docs/brand/artcraft-logo-white.svg`, `docs/brand/artcraft-logo-white.png`, `docs/brand/artcraft-mark.svg`, `docs/brand/artcraft-mark.png`, `docs/brand/artcraft-mark-black.svg`, `docs/brand/artcraft-mark-black.png` | ArtCraft Team | ArtCraft brand kit | ArtCraft brand terms (`docs/brand/LICENSE-brand.txt`), not open source | Trademarks; unmodified use within FigCraft only |
| `docs/images/` (all screenshots and exports: `shot-*.png`, `art-*.png`) | FigCraft contributors | Screenshots of FigCraft showing synthetic demo documents made in FigCraft, and PNG exports of those documents by FigCraft's renderer | MIT OR Apache-2.0 | No third-party artwork |
| `apps/bidtech-portal/assets/apps/claude.svg`, `codex.svg`, `gemini.svg` | Anthropic (Claude), OpenAI (Codex), Google (Gemini) | Supplied by the Bidtech operator on 2026-12-09 as SVG files; included unmodified | Not open source: trademarks of their owners | Bidtech fork only. Shown on the portal's Connected apps page to say which AI client is connected (nominative use). Included by the operator's decision, departing from clean-room.md 3.2/3.3 and naming.md 2 (see `docs/bidtech/progres.md`); upstream FigCraft must not take them |
| `apps/bidtech-portal/assets/bidtech-logo.webp` | Bidtech | Supplied by the Bidtech operator on 2026-12-09 (WebP, 600×135); included unmodified | Bidtech's own trademark, not open source | Bidtech fork only: the portal's sign-in pages show FigCraft × Bidtech. Upstream FigCraft must not take it |
| `assets/guest-avatars/` (`rendang.svg`, `nasi-goreng.svg`, `soto.svg`, `sate.svg`, `bakso.svg`, `gado-gado.svg`, `martabak.svg`, `pempek.svg`, `rawon.svg`, `gudeg.svg`, `klepon.svg`, `cendol.svg`) | FigCraft contributors (drawn for the Bidtech fork, 2026-12-12) | Original work: simple shapes written by hand as SVG, no references traced, no third-party art | MIT OR Apache-2.0 | Guests' pictures: a guest named after a dish shows its illustration as their avatar (`crates/ui-egui/src/guest_avatars.rs`) |
| `assets/libraries/` (`ui-kit.json`, `ui-kit.figcraft`) | FigCraft contributors | Original work: the built-in UI kit library, made in FigCraft by running the command script `ui-kit.json` with `figcraft-cli run` (see [`assets/libraries/README.md`](assets/libraries/README.md)); invented copy, shapes and colours, no images, no embedded fonts, no third-party kit | MIT OR Apache-2.0 | Text names Inter (OFL, from craft-fonts or the system); the font itself is not embedded |
| `examples/*.figcraft` | FigCraft contributors | Synthetic demo documents built through FigCraft's command API; invented copy, shapes and vectors drawn from scratch, no images or embedded fonts | MIT OR Apache-2.0 | Text uses Inter (OFL, from craft-fonts or the system); no third-party artwork |

## Fonts (build input, not in this repository)

Release builds embed fonts from the optional craft-fonts build input
([storytold/craft-fonts](https://github.com/storytold/craft-fonts), `CRAFT_FONTS_DIR`). Its own
`ATTRIBUTION.md` and licence files are authoritative; the packages ship each font's licence.

| Family | Licence | Upstream |
|---|---|---|
| Figtree (the interface font) | SIL Open Font License 1.1 | https://github.com/erikdkennedy/figtree |
| Inter | SIL Open Font License 1.1 | https://github.com/rsms/inter |
| Archivo | SIL Open Font License 1.1 | [Google Fonts / Archivo](https://github.com/google/fonts/tree/6c70c829f09ea345d3590406693220ea35c6553f/ofl/archivo) |
| Roboto, Montserrat, Lato, Open Sans, Poppins, Nunito Sans, Merriweather, Playfair Display, Carlito, Caladea | SIL Open Font License 1.1 | Google Fonts / upstream repositories (see craft-fonts) |
| Liberation Sans, Serif, Mono | SIL Open Font License 1.1 | https://github.com/liberationfonts |
| BIZ UDPGothic, BIZ UDMincho, Shippori Mincho, Noto Sans Arabic, Noto Sans Georgian | SIL Open Font License 1.1 | Google Fonts (see craft-fonts) |
| Noto Sans Thai, Lao, Hebrew, Devanagari, Bengali, Gurmukhi, Gujarati, Oriya, Tamil, Telugu, Kannada, Malayalam (script fallbacks) | SIL Open Font License 1.1 | Google Fonts / notofonts (see craft-fonts) |

The central catalog also contains Adobe-authored Source Sans 3 and Source Serif 4.
FigCraft filters both families from every build in accordance with its asset policy.

### Fonts in the Bidtech portal image (fork only)

`packaging/bidtech/fonts.lock` lists fonts fetched at a fixed commit, checked by SHA-256 and copied into
the portal's container image (`/usr/share/fonts/bidtech`), with their licence file. They are not in
this repository. Bidtech fork only: upstream FigCraft keeps fonts in craft-fonts (AGENTS.md rule 25).

| Family | Licence | Upstream |
|---|---|---|
| Plus Jakarta Sans | SIL Open Font License 1.1 | [Google Fonts / Plus Jakarta Sans](https://github.com/google/fonts/tree/8b11abe44fd77de37dc0b451d782c2b21335d684/ofl/plusjakartasans), [tokotype/PlusJakartaSans](https://github.com/tokotype/PlusJakartaSans) |
| Noto Color Emoji (CBDT build, v2.051) | SIL Open Font License 1.1 | [googlefonts/noto-emoji](https://github.com/googlefonts/noto-emoji/blob/f3ae03f5e9b3b8516fa151f7168159ca1a3e7515/fonts/NotoColorEmoji.ttf), in the Bidtech portal image only (`packaging/bidtech/fonts.lock`) |

egui's default fonts (compiled into the `egui`/`epaint` crates) keep their own licences (OFL / Apache-2.0 / Ubuntu Font Licence); see those crates.

## egui dependency font icons

| Asset | Author | Source | Licence | Use |
|---|---|---|---|---|
| `epaint_default_fonts::EGUI_ICONS`, `epaint_default_fonts::EMOJI_ICON` (dependency font inputs) | John Slegers | [egui 6d518fc7](https://github.com/storytold/egui/tree/6d518fc799681571963842f95b55a6b68431b15a/crates/epaint_default_fonts/fonts), [emoji-icon-font](https://github.com/jslegers/emoji-icon-font) | MIT (Copyright (c) 2014 John Slegers; full upstream text in `NOTICE`) | egui-icons.ttf is the five-glyph subset, included by default_fonts independently of monochrome_emoji_fonts; emoji-icon-font.ttf is the full monochrome fallback. Dependency assets unmodified here; no font file copied into this repository. |

## Arabic interface catalog

| Path | Contributor | Source | Licence | Review |
|---|---|---|---|---|
| `crates/ui-egui/locales/ar.toml` | @hussain-hz with OpenAI Codex (AI-assisted) | Original Arabic wording from FigCraft's English catalog and engine command labels; no proprietary localisation consulted | MIT OR Apache-2.0 | Draft; native-speaker review and maintainer approval pending |
