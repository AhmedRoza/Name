<p align="center"><img src="assets/logo.png" alt="Name" width="420"></p>

# Name

Rename a whole folder of files at once, without writing a formula.

**Name is a portable Windows app for batch renaming.** Point it at a folder, clean up the names, shape the new name with tokens, number and sort the files, and move them into folders, all from one window with a live preview of every old name and new name before anything changes. It is one `.exe`: no installer, no admin rights, nothing left behind. The interface is Arabic, right to left.

<table>
<tr>
<td align="center"><img src="docs/screenshots/preview.png" width="100%" alt="Preview before applying"><br><sub>Live preview: old name and new name</sub></td>
<td align="center"><img src="docs/screenshots/settings.png" width="100%" alt="Settings"><br><sub>Settings</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/screenshots/history.png" width="100%" alt="History"><br><sub>History and undo</sub></td>
<td align="center"><img src="docs/screenshots/theme.png" width="100%" alt="Custom theme"><br><sub>Your own colours</sub></td>
</tr>
</table>

### Highlights

- **Nothing is overwritten, ever.** If a new name already exists, that file is held back and shown as a conflict. A file is never replaced, and a move never lands on an existing file.
- **Every operation can be undone.** Each run is written to a log with the exact old and new path, and the undo button puts every file back, including removing folders the run created.
- **Preview first.** The list shows old name and new name side by side, what changed, what was skipped and why, before you press apply. Dry-run can be switched on permanently.
- **One `.exe`, portable.** Settings, presets and the undo log live in a `nem-data` folder beside the exe. Nothing is written to AppData or the registry, except the optional "start with Windows" entry, which is written for the current user only and removed when you turn it off.
- **No internet.** The app works fully offline.

## How it works

Eight steps down the side panel. Each one can be collapsed, and the preview updates as you type.

1. **Clean the names.** Build a list of words and fragments to remove, or pick from suggestions Name spots in your files. One click removes video release noise (`1080p`, `WEB-DL`, `x264`...), symbols, or bracketed text. It also fixes broken Arabic letters, and turns dots and underscores into spaces.
2. **Your rules.** Find and replace, with a counter in the replacement (`Episode {n}`), a one-click `S{n}` / `E{n}` pair, numbers spelled out in words, Arabic-Indic digits, and a regex mode for the whole panel.
3. **The new name.** Ready templates for series, movies, photos, documents and lectures, a template field, a prefix and a suffix, and tags you click to add. If the folder looks like a series, Name reads the title, the season and the episode count and offers a name shape.
4. **Numbering and sorting.** Start value and step, `{index:3}` zero padding, and sorting by name, modified date, size, created date or the date the photo was taken. The date format is yours.
5. **Letters and extension.** Case as it is, lowercase, uppercase, first letter, or first sentence. Convert digits between Arabic-Indic and Western forms. Change the extension.
6. **Move files into folders.** No move, series and season folders, season folders, by kind, or by extension. Folders are created inside each file's own folder, and undo removes the ones the run created and left empty.
7. **Options.** Include subfolders, keep a subtitle file paired with its video's name and number, add a number when a name repeats, shorten names that are too long for Windows, dry-run, and work only on the extensions you list.
8. **Your saved presets.** Save the whole panel under a name and load it next time.

## Tags

| Tag | What it becomes |
| --- | --- |
| `{name}` | The cleaned original name |
| `{index}`, `{index:3}` | The counter, plain or zero-padded |
| `{series}`, `{season}`, `{ep:2}` | Series title, season number, episode number |
| `{size}` | File size (MB, GB) |
| `{res}` | Resolution (video) |
| `{dur}` | Duration (video) |
| `{date}` | Today's date, in your format |
| `{created}` | File created date |
| `{photodate}` | The date the photo was taken |
| `{parent}` | The parent folder name |

## Safety

- **No replacement.** A target name that already exists is reported, never written over. Moves use the same no-replace rule.
- **Undo log.** Every applied run is recorded (`undo.json`, plus a readable `changes-<time>.txt`). The round arrow takes back the last run; the History page lists them all.
- **Hidden and system files** can be protected so they are never touched.
- **Dry-run** shows the full result without touching anything.

## Settings

The gear at the top opens a settings screen in sections.

- **General:** start with Windows, start minimised, ask before applying, always dry-run.
- **Look:** dark, light, AMOLED black, or your own background colour; eight accent colours or any `#RRGGBB`; four interface sizes; reduce motion.
- **Files and safety:** protect hidden and system files, include subfolders, pair subtitles, automatic numbering, shorten long names for Windows.
- **Names:** separators to spaces, regex mode, numbers as words, Arabic-Indic digits, date format.
- **History and data:** open or clear the history, and the path of the data folder.

## Download and run

Download `Name.exe` (version 2.1.1) from the latest release and double-click it. Windows 10/11, x64. Nothing to install.

The exe is not code-signed, so Windows SmartScreen may warn about an unknown app. Check the SHA-256 on the release page against the file you downloaded.

## Build from source

Rust stable, edition 2021 (built with 1.100).

```
cargo build --release
```

The result is `target/release/nem.exe`. To build the Windows exe from Linux, `cargo zigbuild --release --target x86_64-pc-windows-gnu` with cargo-zigbuild does the same job. `assets/nem.rc` holds the icon and the version resource; it is compiled into `assets/nem_icon.obj` with `zig rc`, and `build.rs` links that object into the exe, so Windows shows the version in the file's properties. `assets/Name.ico` is the icon file on its own.

The two crates under `vendor/` are patched copies of `iced_core` and `iced_tiny_skia`, wired in through `[patch.crates-io]` in `Cargo.toml`.

## Where Name keeps its data

Everything goes in `nem-data` beside the exe: `settings.json`, `undo.json`, `history.json` and the `changes-*.txt` logs. Delete the exe and that folder and nothing is left. If the exe sits in a folder it cannot write to, Name says so instead of saving somewhere else.

## Notes

- File size is read for every file. Resolution and duration are read for MP4 and MKV.
- The photo date comes from JPEG EXIF.
- Names are checked against Windows rules (forbidden characters, reserved names, trailing dots and spaces, the 260-character path limit) before anything is applied.

## License

MIT. See [LICENSE](LICENSE). The two bundled fonts, NemSans Regular and Bold, are under the SIL Open Font License 1.1; the licence text is in [assets/fonts/OFL.txt](assets/fonts/OFL.txt).
