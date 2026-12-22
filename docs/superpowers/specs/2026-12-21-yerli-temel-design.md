# CyexsDock on a native base: design

Date: 2026-12-21. Status: proposal. No code of the new base is in this repository yet.

## Intent

The user wants PixelPerch's whole notch, the project to work like PixelPerch, ideas from Flux Launcher, and better optimisation.

## What was checked

| | CyexsDock 1.11.1 | PixelPerch 1.3.0 | Flux Launcher |
|---|---|---|---|
| Built with | Tauri, React, WebView2 | Rust, Direct2D, Windows Composition | Rust, windui |
| Idle memory (each project's own measurement) | 240 MB | 25 to 43 MB | 34 MB working set, on a CI machine |
| Idle CPU | 0.32% | 0 to 0.015% | not published |
| Licence | GPL-3.0 | MIT | PolyForm Noncommercial 1.0.0 |

- PixelPerch already has the rest of our roadmap: clipboard, search, screen time, to-do, tray icons, Jump Lists, and Turkish texts.
- MIT code may be used in our GPL-3.0 project if its copyright notice and licence text stay in the source and in the app's About page.
- Flux Launcher's licence does not fit GPL-3.0. We may build similar behaviour, but no code may be copied.

## Approaches

1. **Recommended: PixelPerch's code as the new base.** Rename it, then port what only we have. It gives the real notch and most of the memory saving. Cost: our React interface is not reused and our own features are rewritten in Rust.
2. Redraw the notch in React to look like PixelPerch. Less work, but WebView2 stays, so memory stays near 200 MB.
3. Native notch, current WebView2 dock. Two apps in one: two settings systems, two updaters, and WebView2 still runs.

Approach 1 replaces the 2026-12-15 decision to stay on WebView2.

## Order of work

1. Separate branch: PixelPerch source, CyexsDock name, icon and colours, MIT notice. The current app stays on main and keeps getting fixes.
2. Replace what belongs to PixelPerch: update address and key, notification package and certificate, Store parts, names of folders, mutex and registry entries.
3. Port our own features: prayer times, currency and gold, Turkish holidays, CalDAV, folder stacks, focus mode, AI chat, cat.
4. Move the user's data: pins, notes, to-dos, calendar entries, settings.
5. Search improvements in the style of Flux: Everything file search, `g ` for web search, actions on a result, history.
6. Measure memory and CPU against 1.11.1, then test the update from 1.11.1 to the new version before any release.

## Constraints

- Installed copies must update through the current `latest.json` and signing key.
- Users never see the names Nectar or PixelPerch, except in the licence notices.
- No release until the ported features work and the old data is carried over.

## State on branch `yerli-temel`

The new base is in `native/`, from PixelPerch commit 0d727db.

- Renamed to CyexsDock, with our icon. Its licence is kept in `native/LICENSE-PixelPerch`; it must also ship with the app and be named in About before a release.
- PixelPerch's updater, update key, setup, certificate and notification package are removed. `src/update` and `src/setup` are stubs until our own are connected. So the Notifications tab does not work yet.
- For side-by-side trials it has its own data folder (`%APPDATA%\com.yerel.kovan\native`), exe name, mutex and Run entry, and does not start with Windows by default. Before the release these must take over the 1.x names.

## Look (2026-12-22)

- **Daylight** is the default theme (`src/daylight.rs`): glass and accent follow the time of day, looked at every ten minutes when something is drawn anyway.
- The open tab is a pill with its name; names unfold as the pill slides (`src/ui/tabs.rs`). The open island is 620 wide for that.
- Every faint card has a lit upper edge, drawn in one place (`Painter::round_rect`).
- The closed island has a small sky with the sun or moon, with the real sunrise and sunset once the Prayer tab knows a town.
- **Prayer times** (`src/prayer/`): Diyanet's method through Aladhan, a month at a time and kept for offline use, a call at each time, a countdown in the last 45 minutes. On by itself only with a Turkish Windows.
- Pictures without starting the app: `NP_SHOTS=<folder> NP_LANG=tr NP_MINUTE=1020 cargo test picture_ -- --ignored --test-threads=1`, then `bun scripts/sheet.ts <folder> <out.png>`.

## Added later on 2026-12-22

- **Currency & gold** (`src/markets/`): eight prices from finans.truncgil.com, asked only when the tab is opened, and one box that converts all of them ("100", or "5000 TL" the other way round).
- **Türkiye's public holidays** in the calendar (`src/calendar/holidays.rs`), feasts known until 2030.
- **Moving from 1.x** (`src/moving.rs`): notes, tasks, coming one-time calendar entries and the weather's town, once, only reading the old file. Repeating entries, pins, settings and AI keys are not moved yet.
- The open island is 640 wide: 17 tabs with a name fit.
- First live run, from `cyexs-deneme\`: 33 to 39 MB private working set, 0.007 to 0.01% CPU while closed (1.11.1: 240 MB, 0.32%).
- Focus mode waits for the notifications: it would have nothing to hold back.
