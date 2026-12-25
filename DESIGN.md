# Rusted BG — Design System

## Identity
Premium cinematic Windows wallpaper manager. Dark charcoal, warm orange accents, artwork-first. Angular hexagonal R monogram; original SVG logo and consistent outlined icons, no emoji.

## Tokens
- Background #101115; sidebar #17181D; surface #202127; hover #292A32; border #34343D
- Accent #FA7842; hover #FF9467; selected #39261F
- Text #F4F3F1; secondary #A0A0AC; success #69C99A; error #F07878
- Typography: Segoe UI or bundled licensed modern sans; headings 28px, sections 18px, body 14px, metadata 12px.
- Spacing 4/8/12/16/24/32; cards 12px radius, controls 8px; title bar 40px; sidebar 220px expanded, 64px collapsed; content padding 24px.

## Screens
- Discover: featured cinematic banner, categories, search, responsive 16:9 cards, size and resolution, download/installed states, cached offline state.
- Library: local collection, Import video and drag/drop, search, sort, favorites, preview, apply, storage indicator and helpful empty state.
- Editor: large live preview, grouped settings panel, speed, brightness, palette, FPS, reset and save preset.
- Settings: monitors, performance, pausing while apps are in use, startup, storage, accessibility and catalog source.
- Favorites: filtered local collection.

## Components and behavior
Custom title bar, navigation rail, search field, primary/secondary buttons, icon buttons with tooltips, thumbnail cards, progress bars, toggles, sliders, dialogs, toasts, loading and error states. Orange primary actions; subtle hover, visible keyboard focus, selected border. Download cards show progress, speed, cancel and retry. Never stretch thumbnails. Responsive grid, high DPI, keyboard navigation, reduced motion, readable contrast. Transitions 120–200ms. No dead controls or default unstyled egui widgets. Render previews only when visible and pause when hidden.

## Setup
880x620 window over the live Neon Horizon scene. The six facets of the logo fly together, then the content fades in. The sun rises with the real install progress and the hexagon sends out one pulse when it is done; removal plays it backwards as a sunset. Motion never hides an error and never delays a step by more than about two seconds. It plays even when Windows animations are turned off, because it is short and only runs in setup.
