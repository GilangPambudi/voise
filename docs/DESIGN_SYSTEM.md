# Design System & UI Specification — Voise

- **Document Version:** 2.0 (Synced to v5/v6 — Blue Accent + Pixel V + General & Shortcuts Tabs)
- **Last Updated:** 2026-12-09
- **Visual References:**
  - [voise-ui-mockup-v6.html](mockups/voise-ui-mockup-v6.html) (Complete MVP reference incl. Audio, General, Shortcuts)
  - [voise-ui-mockup-v5.html](mockups/voise-ui-mockup-v5.html) (Approved Audio + General visual baseline)
  - [voise-logo.svg](mockups/voise-logo.svg) (Pixel V brand mark)
- **UI Framework:** Native Rust `eframe` / `egui`

## 1. Design Philosophy

1. **Familiar Yet Cleaner than Voicemod:** Preserves Voicemod's intuitive spatial layout (Left Sidebar, Top Tabs, Basic/Mixer Mode, Bottom Floating Dock, Right Preset/EQ Panel) while replacing neon gaming clutter with crisp Zinc surfaces, high-contrast sliders, boxed `tabular-nums` values, and generous spacing.
2. **Token-Driven Dark & Light Themes:** Every color comes from a single `ThemeTokens` struct (`voise-ui/src/theme.rs`). Zero hardcoded hex colors inside view files. Cyan (`v1`) is permanently dropped in favor of high-contrast **Blue (`#5B8CFF` dark / `#2F5FE0` light)**.
3. **Performance-First Visuals:** Zero `backdrop-blur`, zero translucent glassmorphism, zero heavy banner images. Sharp vector icons, crisp 1px borders, and smooth 28-segment meters.
4. **English UI Copy:** Direct, human English copy throughout (`Microphone`, `Headphones`, `Noise reduction`, `Noise gate`, `Bypass Windows audio effects`, `Basic Mode`, `Mixer Mode`, `Voice · Ears`, `Voice · Mic`, `Clean mic`, `Flat`, `System shortcuts`, `Push to talk`).

## 2. Brand Mark (`docs/mockups/voise-logo.svg`)

- **Pixel V:** A `5 × 6` grid of rounded square cells (`rx="1.5"` in a `48×48` inner viewBox, placed inside a `64×64` `rx="15"` tile filled with `--v-accent`).
- **Lit cells (`100%` white):** Form the `V` silhouette:
  - Row 1: cols `1, 5`
  - Row 2: cols `1, 5`
  - Row 3: cols `2, 4`
  - Row 4: cols `2, 4`
  - Row 5: col `3`
  - Row 6: col `3`
- **Dimmed cells (`22%` white):** All remaining grid cells.
- **Tray Variants:** Render crisp at `16×16` / `32×32` Windows system tray sizes: Blue tile (active), Red tile (mic muted), Zinc gray tile (processing bypassed).

## 3. Color Tokens (`voise-ui/src/theme.rs`)

### 3.1 Dark Theme (Default)

| Token | Hex | RGB / RGBA (`Color32`) | Usage |
| --- | --- | --- | --- |
| `bg` | `#09090B` | `(9, 9, 11)` | Main content canvas |
| `sidebar` | `#0F0F12` | `(15, 15, 18)` | Titlebar, Left sidebar, Right preset panel |
| `surface` | `#17171C` | `(23, 23, 28)` | Primary cards, segmented container, bottom dock pill |
| `surface_2` | `#22222A` | `(34, 34, 42)` | Inputs, dropdowns, `.v-val` boxes, keybind chips, dock buttons |
| `surface_hover` | `#2D2D37` | `(45, 45, 55)` | Hover states, active nav/segment pill |
| `border` | `#34343F` | `(52, 52, 63)` | High-contrast 1px card & control borders |
| `fg` | `#FAFAFA` | `(250, 250, 250)` | Primary text |
| `muted` | `#B6B6C2` | `(182, 182, 194)` | Secondary labels, descriptions, fader icons |
| `faint` | `#777785` | `(119, 119, 133)` | Disabled tabs, inactive dots |
| `accent` | `#5B8CFF` | `(91, 140, 255)` | Brand tile, filled slider tracks, slider thumb rings, active switches, active tab underline, primary mic dock button, active meter segments |
| `accent_fg` | `#FFFFFF` | `(255, 255, 255)` | Text/icons on solid `accent` |
| `accent_soft` | `rgba(91,140,255,0.16)` | `(91, 140, 255, 41)` | Recording shortcut chip tint, subtle highlight |
| `track` | `#3A3A46` | `(58, 58, 70)` | Unfilled slider tracks, OFF toggle track |
| `thumb` | `#FFFFFF` | `(255, 255, 255)` | Slider & vertical fader thumb interior |
| `green` | `#22C55E` | `(34, 197, 94)` | Live status dot |
| `amber` | `#F59E0B` | `(245, 158, 11)` | High-level meter segments (22..27), conflict/missing-cable warnings |
| `red` | `#EF4444` | `(239, 68, 68)` | Mic muted state, error banner |
| `red_soft` | `rgba(239,68,68,0.18)` | `(239, 68, 68, 46)` | Muted mic dock button fill |
| `meter_off` | `#2C2C36` | `(44, 44, 54)` | Unlit input meter segments |

### 3.2 Light Theme

| Token | Hex | RGB / RGBA (`Color32`) | Usage |
| --- | --- | --- | --- |
| `bg` | `#EEF0F3` | `(238, 240, 243)` | Main content canvas |
| `sidebar` | `#FFFFFF` | `(255, 255, 255)` | Titlebar, Left sidebar, Right preset panel |
| `surface` | `#FFFFFF` | `(255, 255, 255)` | Primary cards, bottom dock pill |
| `surface_2` | `#E9ECF1` | `(233, 236, 241)` | Inputs, dropdowns, `.v-val` boxes, keybind chips |
| `surface_hover` | `#DDE1E8` | `(221, 225, 232)` | Hover states, active nav/segment pill |
| `border` | `#CFD5DE` | `(207, 213, 222)` | Crisp 1px borders |
| `fg` | `#0D0F14` | `(13, 15, 20)` | Primary text |
| `muted` | `#474E5C` | `(71, 78, 92)` | Secondary labels & descriptions |
| `faint` | `#7D8494` | `(125, 132, 148)` | Disabled tabs & inactive dots |
| `accent` | `#2F5FE0` | `(47, 95, 224)` | Accessible high-contrast blue on light surfaces |
| `accent_fg` | `#FFFFFF` | `(255, 255, 255)` | Text/icons on solid `accent` |
| `accent_soft` | `rgba(47,95,224,0.12)` | `(47, 95, 224, 31)` | Recording shortcut chip tint |
| `track` | `#CDD3DC` | `(205, 211, 220)` | Unfilled slider tracks, OFF toggle track |
| `thumb` | `#FFFFFF` | `(255, 255, 255)` | Slider thumb interior |
| `green` | `#15803D` | `(21, 128, 61)` | Live status dot |
| `amber` | `#C2410C` | `(194, 65, 12)` | High-level meter segments & warning accents |
| `red` | `#DC2626` | `(220, 38, 38)` | Muted & error state |
| `red_soft` | `rgba(220,38,38,0.12)` | `(220, 38, 38, 31)` | Muted mic dock button fill |
| `meter_off` | `#D6DBE3` | `(214, 219, 227)` | Unlit input meter segments |

## 4. Typography & Bundled Fonts

Embed official open-source TTFs in `apps/voise/assets/fonts/` via `include_bytes!`:

1. **Primary UI Font (`FontFamily::Proportional`):** **Figtree** (Regular 400, Medium 500, SemiBold 600, Bold 700).
2. **Numeric & Keybind Font (`FontFamily::Monospace`):** **JetBrains Mono** (Regular 400, Medium 500) with tabular alignment (`tabular-nums`) for all `.v-val` boxes, telemetry pill, and shortcut key chips (`Alt + Q`, `LAlt + F`, `Q`).

### Type Scale
- Preset Title (Right Panel): `16px` Bold
- Brand Title: `15px` Bold
- Top Tab / Card Title / Toggle Label: `14px` SemiBold
- Body Copy / Descriptions / Controls / Shortcut Action Labels: `13px` Regular/Medium/SemiBold
- Telemetry Pill / Mixer Fader Names / Keybind Chips: `12px` Medium/SemiBold
- `Soon` Badges: `11px` SemiBold

## 5. Layout Geometry & Views

- **Default Window Size:** `1060 × 640` logical px (`min 860 × 560`)
- **Shell Structure:**
  1. **Titlebar (`52px` height):** Left = `28×28` Pixel V tile + `Voise`; Right = Metric Pill (`~32 MB · 48 kHz · 10 ms`) + Dark/Light theme button.
  2. **Left Navigation Sidebar (`56px` width):** `Audio` (active), `Soundboard` (`Soon`), `Voice lab` (`Soon`), `Shortcuts` (active — jumps directly to `Shortcuts` tab), bottom `Settings` (jumps to `General` tab).
  3. **Right Preset Panel (`260px` width):** Clean header (`Clean mic` + short description, no heavy box wrapper), full-width segmented toggle (`Clean mic` | `Flat`), and 4 roomy EQ rows (`Volume`, `Bass`, `Mid`, `Treble`) each with a boxed `.v-val` readout and filled-track 18px-thumb slider.
  4. **Center Main Workspace (fluid):**
     - **Top Tabs (`40px`, 2px blue bottom indicator):** `Audio` | `General` | `Shortcuts` (all three active in MVP!).
     - **`Audio` Tab:**
       - Mode Bar: `Basic Mode` | `Mixer Mode` segmented control on left; `Reset to default` button on right.
       - *Basic Mode:* 2×2 card grid:
         1. **Microphone:** Device dropdown, 28-segment input meter (blue 0..21, amber 22..27; **stays active even when Power is OFF**, only stops when **Muted**), gain slider (`0..150`) + `.v-val`.
         2. **Headphones:** Monitor dropdown, single-line route summary (`Your voice goes out through CABLE Input.`), monitor volume slider (`0..100`) + `.v-val`.
         3. **Noise reduction:** Toggle switch, description, inner `.v-stack` containing `RNNoise | DeepFilterNet3` segmented switch + dynamic 1-line description. **Dims (`opacity 0.4`, inert) when Noise reduction toggle is OFF.**
         4. **Noise gate:** Toggle switch, description, threshold slider (`-80 dB` to `-10 dB`) + `.v-val` (**dims and disables when Noise gate is OFF**), plus inline `Bypass Windows audio effects` toggle row.
       - *Mixer Mode:* 3-column card grid (`1fr : 2fr : 1.4fr`): **Input** (`Mic gain`), **Channels** (`Voice · Ears`, `Voice · Mic`, plus dimmed Phase-5 `SFX · Ears`, `SFX · Mic`), **Output** (`Headphones`, `Virtual mic`). Every vertical fader displays a **headphone (`ears`) or microphone (`mic`) icon** directly above the fader track so monitor vs virtual channels are unmistakable while keeping the unified blue palette.
     - **`General` Tab (Active in MVP):**
       - Left Card (**App**): `Launch at Windows startup`, `Start minimized to tray`, `Close to tray` toggles.
       - Right Card (**Virtual mic**): Manual virtual sink selector (`CABLE Input · auto` default) with clear loopback explanation (`CABLE Output` blocked as mic input).
     - **`Shortcuts` Tab (Active in MVP — `DEC-014`):**
       - Top Sub-mode Bar: `System shortcuts` (active) | `My shortcuts` (`Soon` — Phase 5 Soundboard/preset binds) + `Clear all` ghost button.
       - Description line: `Global shortcuts work in the background and in games without blocking your keys.`
       - **2-Column Action List** inside clean surface cards (matching Voicemod's scannable rows):
         - Left column: `Swap preset`, `Processing on`, `Processing off`, `Processing on/off`, `Hear myself on`, `Hear myself off`, `Hear myself on/off`.
         - Right column: `Noise reduction on/off`, `Switch denoiser`, `Mute mic on/off`, `Push to talk`, `Bring to front`, plus dimmed Phase-5 preview row `Stop all sounds` (`Soundboard`).
       - Each row has: action label on left + interactive **keybind button** on right:
         - Unbound state: `Add shortcut` subtle button (`surface_2`, `muted` text, keyboard icon).
         - Bound state: crisp monospace chip (`Alt + Q`, `LAlt + F`, `Q`) with hover clear `×` action.
         - Recording state: accented border + `Press keys... (Esc)` pulsing/tinted chip (`accent_soft` fill + `accent` border).
         - Push-to-Talk helper row below `Push to talk` (when bound): compact `Release delay` readout (`150 ms`) so users know trailing speech won't cut abruptly.
         - Inline conflict notice banner if user binds an already-used key combo (auto-replaces or highlights).
     - **Bottom Floating Dock:** Centered rounded pill with **Power** (solid `fg` inverted circle when ON, neutral when OFF), **Mic Mute** (`44px` circular accent button; turns `red_soft` + `red` border when Muted), and **Hear Myself** (`36px` headphone toggle), plus clean status line underneath (`On · DeepFilterNet3` / `On · DeepFilterNet3 · rustcord.exe` / `Off · Raw mic goes straight through` / `Muted`).

## 6. Custom `egui` Widget Rules

Never rely on default stock `egui` slider/checkbox visuals for primary controls. Build custom-painted widgets in `crates/voise-ui/src/widgets/`:

1. **`styled_slider`**: `6px` rounded track with `accent` filled left segment and `track` right segment, `18px` white circular thumb with `3px` `accent` stroke, paired with boxed `48×28px` monospace `.v-val` chip (`44×24px` in Right Panel).
2. **`vertical_fader`**: `6px` vertical filled track (`150px` tall), `26×14px` rounded rectangular white thumb with `2px` `accent` stroke, paired with `15px` headphone/mic icon above and `.v-val` below.
3. **`pill_switch`**: `38×22px` full-pill track (`track` OFF -> `accent` ON) with smooth `16px` white knob.
4. **`segmented_meter`**: 28 rounded pill segments (`6px` tall, `3px` gap), `accent` for segments `0..22`, `amber` for segments `22..28`, `meter_off` when unlit.
5. **`keybind_chip`**: `28px` tall monospace button showing `Add shortcut`, bound combo (`LAlt + F`), or active `Press keys...` recording state with inline clear `×`.
6. **Disabled/Dimmed Group (`.v-off`)**: Paint child widgets at `0.40` alpha and disable pointer interaction when parent toggle is OFF.

## 7. Anti-Patterns (Strictly Forbidden)

1. No cyan `#14D8E8` / `#0891B2` remnants anywhere in code or assets.
2. No `backdrop-blur` or glassmorphism overlays.
3. No bare floating numbers next to sliders — always render inside a bordered `.v-val` box with `tabular-nums`.
4. No unrequested debug labels, inconsistent control heights, or Indonesian strings inside the UI.
5. Never freeze/zero the input meter when `Power` is OFF (only when `Muted`).
