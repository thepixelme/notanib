# Fonts

They are built into the app, so notanib looks the same on every computer and never fetches a font. From Google Fonts, 2026-12-29, unchanged. All are under the SIL Open Font License 1.1, which is in each folder and goes into the app's bundle.

| Folder | For | Name of the family inside |
| --- | --- | --- |
| `SourceSerif4` | Notes, and the titles in the list | Source Serif 4 |
| `Inter` | Buttons, menus and messages | Inter 18pt |
| `SourceCodePro` | Code in notes | Source Code Pro |

Each has every Vietnamese letter and a real italic. Only the styles the app uses are here. They are loaded in `crates/app/src/fonts.rs`.
