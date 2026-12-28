# notanib · Binding Ribbon

The owner chose this layout on 2026-12-28. These twelve mockups replace the earlier Phase 6 designs. They show the intended interface. The app was built to them the same day. What still differs is in [DESIGN](../../DESIGN.md#where-the-app-differs-from-the-pictures).

| Light | Dark |
| --- | --- |
| ![Timeline in light mode](timeline-light.png) | ![Timeline in dark mode](timeline-dark.png) |
| ![Menu in light mode](menu-light.png) | ![Menu in dark mode](menu-dark.png) |
| ![Folders in light mode](folders-light.png) | ![Folders in dark mode](folders-dark.png) |
| ![Bookmarks in light mode](bookmarks-light.png) | ![Bookmarks in dark mode](bookmarks-dark.png) |
| ![Search in light mode](search-light.png) | ![Search in dark mode](search-dark.png) |
| ![Focus in light mode](focus-light.png) | ![Focus in dark mode](focus-dark.png) |

## How it works

- The sidebar has one row. Its first control shows the current view and opens a menu with Timeline, Folders and Bookmarks. Switching views keeps the note and caret in place.
- Search replaces the row. Escape restores the previous view. The plus button creates a note.
- The ribbon toggles the current note in Bookmarks. Keep that choice in local state without touching the Markdown file.
- The sidebar button hides just the library. Focus also hides the ribbon and formatting controls and centres the writing column. Escape restores the previous layout.
- Settings lives in the macOS app menu (⌘,). The sidebar has no footer. (Since then the owner asked for a sign in the window too: see [DESIGN](../../DESIGN.md#settings).)
