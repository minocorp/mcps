# mcps Web Panel Design System

## Tokens & Surfaces

- Three neutral surface levels only: `--bg` (canvas), `--surface` (panels and table containers), `--surface-hover` (interactive row/button hover).
- Hairline borders everywhere: `1px solid` at subtle opacity (`--border`). Never use thick `2px` outlines or nested card-inside-card stacks.
- Restraint on color: neutral zinc palette for chrome, muted semantic status tokens (`--status-ok`, `--status-warn`, `--status-error`, `--status-pending`) reserved strictly for live states and dots.
- Typography: `Geist Variable` for UI copy; `Geist Mono Variable` with `tabular-nums` for URLs, slugs, tool names, JSON payloads, durations, and hashes.

## Responsive Rules

- Desktop (`>= 1024px`): fixed `220px` hairline sidebar, fluid main column (`max-w-5xl`), right-side slide-over `Sheet` for inspectors.
- Mobile (`< 1024px`): sticky `52px` top bar with drawer navigation, tables collapse into stacked rows without horizontal clipping, `Sheet` expands cleanly to full width, minimum `40px–44px` touch targets on primary actions (`Connect`, `Approve`, `Deny`).

## Primitives

Built on Radix UI + CVA + `tailwind-merge` under `src/components/ui/`:
`Button`, `Input`, `Switch`, `Select`, `Badge`, `Dialog`, `Sheet`, `Tabs`, `Command`.
