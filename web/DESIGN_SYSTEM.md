# MCPs Design System

## Brand Identity

- **Name**: `MCPs` (proportional `Geist Variable` in brand chrome; lowercase `mcps` reserved for the CLI command).
- **Mark**: *Conduit M* on an integer `24×24` grid (`3..21` optical box, exact pixel alignment at 16px, 24px, and 32px). Containerless adaptive `/favicon.svg` switches between `#16181d` (light) and `#e6e8ed` (dark).
- **Document Titles**: Page-first with interpunct — `{Page} · MCPs` (e.g. `Servers · MCPs`, `Directory · MCPs`, `Authorize Cursor · MCPs`).

## Calm Color Tokens

Eye-comfortable cool-graphite neutrals that avoid harsh `#000000`/`#ffffff` halation in dark mode while clearing WCAG AA (>= 4.5:1) across all neutral surfaces in both themes:

- **Light**: `--bg: #f6f7f9`, `--surface: #fcfcfd`, `--surface-subtle: #eff1f4`, `--surface-hover: #eceef2`, `--fg: #16181d`, `--fg-muted: #555b66`, `--fg-subtle: #646c79`.
- **Dark**: `--bg: #0e1013`, `--surface: #14171c`, `--surface-subtle: #191d24`, `--surface-hover: #1c2028`, `--fg: #e6e8ed`, `--fg-muted: #949ba8`, `--fg-subtle: #808898`.
- **Borders**: 1px hairlines (`--border` / `--border-strong`). Never use thick `2px` outlines or nested bordered cards.
- **Status Colors**: Desaturated semantic tokens (`--status-ok`, `--status-warn`, `--status-error`, `--status-pending`) used strictly for live connection dots, risk tags, and rule actions.
- **Theme Persistence**: Inline pre-paint script in `index.html` restores `localStorage['mcps-theme']` or `prefers-color-scheme` with synchronized `color-scheme` and `<meta name="theme-color">`.

## Typography & Rhythm

- **Sans**: `Geist Variable` (`18px` page titles with `-0.02em` tracking, `15px` modal/sheet titles, `13px` row primaries, `12px` metadata, `11px` uppercase section headers).
- **Mono**: `Geist Mono Variable` with `tabular-nums` strictly for slugs, URLs, tool names, hashes, timestamps, durations, JSON, and keyboard hints.
- **Control Heights**: `sm` (`h-8 sm:h-7`), `md` (`h-9 sm:h-8`), `icon` (`h-8 w-8 sm:h-7 sm:w-7`), touch-critical mobile approvals (`min-h-10 sm:min-h-8`).

## Anti-Slop Discipline

- Zero decorative gradients, glows, glassmorphism, or marketing filler copy.
- Maximum one semantic `Badge` per row (risk or rule action only). Descriptive metadata renders as calm inline text separated by `·`.
- Every interactive control exposes an accessible `focus-visible` ring (`--focus-ring`), every form submits on Enter, and every permanent destructive action requires explicit confirmation.
- Brand SVG icons in `Directory` and `Servers` use uniform hairline `--surface-subtle` tiles with 3-tier WCAG luminance adaptation across light and dark modes.
