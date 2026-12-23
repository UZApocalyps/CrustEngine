# Palette and visual identity

CrustEngine: a modern memory scanner for Windows, written in Rust.
Concept: **strata** (layers of memory / crust) crossed by a cyan **scan line** that reveals a grid of bytes. Dark, technical, fast mood.

## Brand colors

| Role | Hex | Use |
|---|---|---|
| Accent (electric mint) | `#36f1cd` | Scan, focus, links, active elements |
| Deep accent | `#0fb5a8` | Bottom of gradients, hover, pressed state |
| Secondary accent (copper) | `#b06a42` | Rare and discreet touch (a nod to Rust), never on a CTA |
| Deep copper | `#7a4528` | Bottom of the copper gradient |

## Dark theme (default)

| Role | Hex |
|---|---|
| Background (page) | `#0b0b0d` (brand gradient `#1c1c1f` to `#050506`) |
| Surface (panels) | `#141417` |
| Raised surface (cards, menus) | `#1c1c1f` |
| Border | `#2a2a30` |
| Strong border / top edge line | `#3c3c43` |
| Text | `#f2f2f4` |
| Muted text | `#9a9aa5` |
| Disabled text | `#5f5f69` |
| Accent | `#36f1cd` (text on accent: `#04120f`) |
| Secondary accent | `#c8794a` |
| Success | `#3ddc97` |
| Warning | `#f5b84a` |
| Error | `#ff5d6c` |
| Selection | `#36f1cd` at 18% opacity |

## Light theme

| Role | Hex |
|---|---|
| Background (page) | `#f6f7f8` |
| Surface (panels) | `#ffffff` |
| Raised surface | `#eceef0` |
| Border | `#d8dbe0` |
| Strong border | `#b8bdc6` |
| Text | `#16161a` |
| Muted text | `#5b5f6a` |
| Disabled text | `#9a9ea8` |
| Accent | `#0a8f85` (enough contrast on white; text on accent: `#ffffff`) |
| Secondary accent | `#a85f36` |
| Success | `#14804a` |
| Warning | `#a86400` |
| Error | `#c8283a` |
| Selection | `#0a8f85` at 14% opacity |

## Gradients and effects

- Brand background: vertical `#1c1c1f` to `#050506`.
- Accent: vertical `#36f1cd` to `#0fb5a8`.
- Glow: radial `#36f1cd` at 16-35% to 0%, never more than one glow per screen.
- Light edge line: 1-2 px on the top edge, white at 35% to 0% (or cyan as a horizontal gradient).
- Corner radii: 8 px (controls), 14 px (cards), 24 px and more (large panels).

## Typography

- Interface and logotype: `'Inter', 'Segoe UI', system-ui, sans-serif`.
- Name: "Crust" in bold (800), "Engine" in normal weight (400) and muted color. Mixed case, never all lowercase or all capitals.
- Memory values, addresses, hexadecimal: `'JetBrains Mono', 'Cascadia Mono', 'Consolas', monospace`, tabular digits.
- Indicative scale: 12 / 13 / 14 (base) / 16 / 20 / 28 px.

## Files

- `logo.svg`: 512x512 pictogram with its own background (app icon).
- `logo-mono.svg`: one color (`currentColor`), for very small sizes, print, stamp.
- `logo-wordmark.svg`: pictogram + name, for dark backgrounds.
- `banner.svg` (1280x320) and `social-preview.svg` (1280x640): README and GitHub preview.
- `preview/`: PNG check renders.

## Logo usage rules

- **Clear space**: at least 1/8 of the pictogram width on each side.
- **Minimum sizes**: pictogram 16 px (use `logo-mono.svg` below 24 px if the background is light or busy); horizontal logo 120 px wide.
- The colored logo goes on a dark or neutral background. On a light background, use the pictogram (it carries its own background) or the mono version.
- The name alone is always written "CrustEngine".

**Avoid**: distorting or rotating the logo; changing the accent color; adding shadows or outlines; replacing the scan line with another symbol; using copper as the dominant color; placing the logo on a saturated cyan or orange background; writing the name in lowercase or as two words.
