---
name: "Rust MC Launcher — Industrial Voxel System"
description: "Rugged, utilitarian design system blending Corten Steel industrial tones with sharp voxel-aligned geometry across light and dark themes."
---

## Overview

Rust MC Launcher pairs the tactile, weathered steel aesthetic of industrial survival hardware with the crisp, block-aligned structure of Minecraft. Built for players managing heavily modded instances across PC, tablets, foldables, and mobile devices, the interface favors high-contrast legibility, unambiguous state indicators, and mechanical precision over decorative gloss.

## Colors

The palette anchors on **Corten Steel** (`#B45309` / `#903F00`) for primary launch actions and active navigation states, paired with **Industrial Verdigris** (`#006A61` / `#6BD8CB`) for secondary server and hosting telemetry. Neutral surfaces step cleanly between **Ironworks Charcoal** in dark mode and **Chalkstone Concrete** in light mode.

```yaml
colors:
  accent: "#0D9488"
  success: "#16A34A"
  warning: "#D97706"
  light:
    primary: "#903F00"
    on-primary: "#FFFFFF"
    primary-container: "#B45309"
    on-primary-container: "#FFF1EB"
    secondary: "#006A61"
    on-secondary: "#FFFFFF"
    secondary-container: "#86F2E4"
    on-secondary-container: "#006F66"
    tertiary: "#005998"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#0072C0"
    on-tertiary-container: "#EEF3FF"
    error: "#BA1A1A"
    on-error: "#FFFFFF"
    error-container: "#FFDAD6"
    on-error-container: "#93000A"
    background: "#FBF8FC"
    on-background: "#1B1B1E"
    surface: "#FBF8FC"
    surface-dim: "#DCD9DD"
    surface-bright: "#FBF8FC"
    surface-container-lowest: "#FFFFFF"
    surface-container-low: "#F6F2F7"
    surface-container: "#F0EDF1"
    surface-container-high: "#EAE7EB"
    surface-container-highest: "#E4E1E6"
    on-surface: "#1B1B1E"
    surface-variant: "#FADDCE"
    on-surface-variant: "#564338"
    outline: "#897267"
    outline-variant: "#DDC1B3"
    inverse-surface: "#303033"
    inverse-on-surface: "#F3F0F4"
    inverse-primary: "#FFB68E"
  dark:
    primary: "#FFB68E"
    on-primary: "#532200"
    primary-container: "#B45309"
    on-primary-container: "#FFF1EB"
    secondary: "#6BD8CB"
    on-secondary: "#003732"
    secondary-container: "#29A195"
    on-secondary-container: "#001D1A"
    tertiary: "#9FCAFF"
    on-tertiary: "#003259"
    tertiary-container: "#0072C0"
    on-tertiary-container: "#EEF3FF"
    error: "#FFB4AB"
    on-error: "#690005"
    error-container: "#93000A"
    on-error-container: "#FFDAD6"
    background: "#131316"
    on-background: "#E4E1E6"
    surface: "#131316"
    surface-dim: "#131316"
    surface-bright: "#39393C"
    surface-container-lowest: "#0E0E11"
    surface-container-low: "#1B1B1E"
    surface-container: "#1F1F22"
    surface-container-high: "#2A2A2D"
    surface-container-highest: "#353438"
    on-surface: "#E4E1E6"
    surface-variant: "#564338"
    on-surface-variant: "#DDC1B3"
    outline: "#A48C7F"
    outline-variant: "#564338"
    inverse-surface: "#E4E1E6"
    inverse-on-surface: "#303033"
    inverse-primary: "#9B4500"
```

## Typography

**Schibsted Grotesk** delivers bold, stamped-metal clarity for headers and instance titles. **Commissioner** handles body copy, mod descriptions, and settings controls with high legibility at small sizes. **Spline Sans Mono** renders version tags, JVM memory allocations, server IPs, and frame-rate telemetry with `tabular-nums`.

```yaml
typography:
  display-lg:
    fontFamily: "Schibsted Grotesk"
    fontSize: 36px
    fontWeight: 700
    lineHeight: 42px
    letterSpacing: -0.5px
  display-lg-mobile:
    fontFamily: "Schibsted Grotesk"
    fontSize: 28px
    fontWeight: 700
    lineHeight: 34px
    letterSpacing: -0.25px
  headline-lg:
    fontFamily: "Schibsted Grotesk"
    fontSize: 24px
    fontWeight: 700
    lineHeight: 30px
    letterSpacing: -0.2px
  headline-md:
    fontFamily: "Schibsted Grotesk"
    fontSize: 18px
    fontWeight: 700
    lineHeight: 24px
    letterSpacing: 0px
  title-md:
    fontFamily: "Schibsted Grotesk"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 22px
    letterSpacing: 0px
  body-lg:
    fontFamily: "Commissioner"
    fontSize: 15px
    fontWeight: 400
    lineHeight: 22px
    letterSpacing: 0px
  body-md:
    fontFamily: "Commissioner"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 16px
    letterSpacing: 0.1px
  label-lg:
    fontFamily: "Schibsted Grotesk"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 18px
    letterSpacing: 0.2px
  label-sm:
    fontFamily: "Spline Sans Mono"
    fontSize: 11px
    fontWeight: 600
    lineHeight: 16px
    letterSpacing: 0.4px
  mono-md:
    fontFamily: "Spline Sans Mono"
    fontSize: 13px
    fontWeight: 500
    lineHeight: 18px
    letterSpacing: 0px
```

## Layout & Spacing

The launcher uses a **Fluid Responsive Shell** anchored on an 8px base grid (with 4px micro-steps):
- **Desktop & Large Tablets (`>=1024px`)**: Persistent 260px left sidebar housing primary navigation (`Home`, `Discovery`, `Skins`, `Screenshots`, `Hosting`), the `Instances` list with `+` creation trigger, and `Settings`, paired with a 64px top bar and fluid multi-column content grid.
- **Foldables & Tablets (`640px–1023px`)**: Collapsible or compact navigation rail with 2-column instance/mod grids.
- **Mobile (`<640px`)**: Compact top bar with menu drawer trigger and `Playing as` account switcher, single-column content stack, and a slide-over navigation drawer containing all tabs, instances, and settings.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 16px
  gutter-lg: 24px
  gutter-xl: 32px
  section: 40px
  page-margin: 20px
```

## Elevation & Depth

Hierarchy relies on **flat tonal layers and crisp 2px structural borders** rather than soft drop shadows or translucent glassmorphism. Cards sit on `surface-container` or `surface-container-low` with `outline-variant` 2px borders; active or focused items step to `surface-container-high` with `primary` or `outline` borders. Do not use `backdrop-blur` on panels.

## Shapes

Sharp, voxel-aligned corners reinforce the Minecraft-industrial hybrid identity. Interactive buttons, instance cards, and badges use tight 2px–4px radii, keeping every panel feeling machined and solid.

```yaml
rounded:
  none: 0px
  sm: 2px
  DEFAULT: 4px
  md: 6px
  lg: 8px
  full: 9999px
```

## Motion & Micro-interaction

Interactions snap like mechanical switches. Button presses and tab switches resolve in `100ms`, while drawers and modals decelerate smoothly in `180ms`. Honor `prefers-reduced-motion` and animate only `transform`, `opacity`, and color.

```yaml
motion:
  state-change:
    duration: 100ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  surface-exit:
    duration: 120ms
    delay: 0ms
    timingFunction: cubic-bezier(0.3, 0, 1, 1)
```

## Voice & Content Strategy

Copy is terse, utilitarian, and direct—built for players who know their modloaders (`Fabric`, `NeoForge`, `Forge`, `Quilt`) and JVM flags.
- **Action labels**: Use clear verbs (`Launch Instance`, `Create Instance`, `Add Account`, `Allocate RAM`).
- **Telemetry**: Format versions, memory (`8.0 GB / 16 GB`), and playtimes in monospace `tabular-nums`.

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Dropdown Menu** → `@components/dropdown-menu.html` — `dropdown-menu-standard`, `dropdown-menu-with-icon`, `dropdown-menu-with-submenu`
- **Input Field** → `@components/input-field.html` — `input-field-text`, `input-field-icon`
- **Toggle** → `@components/toggle.html` — `toggle-standard`, `toggle-label`, `toggle-description`
