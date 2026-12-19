# QuickFind

[简体中文](README.zh-CN.md) · Windows x64 · Rust + Tauri · [MIT](LICENSE)

Search files and folders on Windows by name, Chinese pinyin or initials. Combine a file type with an extension, or narrow a search to folders. QuickFind runs locally and needs no external index service.

[Download the Windows x64 ZIP](https://github.com/yemuysy/quickfind/releases/latest) and extract the entire QuickFind directory. Open `QuickFind.exe`. WebView2 Runtime is required.

![QuickFind in dark mode with synthetic launch documents](docs/screenshots/en.png)

## Find a file

1. Select **Choose Drives** and confirm one or more local fixed drives, or use **Choose Folder** (**Ctrl + O**) for a smaller search. Nothing is selected on first launch.
2. Optionally save the index. QuickFind stores names and paths in `%LOCALAPPDATA%\QuickFind\index-v1.qfi` without encryption. On restart it restores the snapshot and rescans the selected locations to catch changes made while closed. Results may be incomplete during verification. Switching scope replaces the current selection. Use **×** next to Refresh and confirm to stop watching and delete the saved index. Your files are untouched.
3. Choose **Filename**, **Pinyin** or **Initials**. Find 项目计划.pdf by entering `xiangmujihua` or `xmjh`. Leave the query empty to filter by type or extension. Clear the extension to include folders. **Ctrl + F** focuses search. **↑** and **↓** select results. Click once to select. Press **Enter** or double-click to open a file, folder or shortcut directly.
4. While the app runs, it monitors names in the chosen locations. If monitoring pauses or results seem stale, refresh the index. If a saved location has changed or the snapshot is unreadable, delete the saved index and select the location again.
5. **Ctrl + Enter** selects the item in Explorer. **Ctrl + Shift + C** copies its full path. **Alt + Enter** shows properties. Right-click or press **Shift + F10** to access these commands and Copy Name. **Page Up / Down** moves within the current page. **Esc** dismisses the menu, clears filters or closes the search window.
6. If an item moves or changes, select it again or refresh. QuickFind rechecks the current scope, query and item identity before dispatch. Only open programs and shortcuts you trust.

## Combine search terms

| Search | Meaning |
|---|---|
| `Meeting Notes` | Both terms, in either order |
| `"Meeting Notes" !draft` | Exact phrase, excluding names containing `draft` |
| `type:document ext:pdf;docx` | Documents with either extension |
| `folder: Work` or `file: Report` | Only folders or only files |
| `path:"D:\Team Files" report !ext:zip` | Inside one indexed folder tree, excluding ZIP files |
| `D:\Work\ 项目 ext:pdf` | PDF names containing 项目 under the indexed Work folder |
| `xmjh ext:pdf !旧版` | In Initials mode, find 项目计划 PDFs and exclude 旧版 |

Names and extensions are case-insensitive. The visible filters still apply. Type values include `file`, `folder`, `document`, `image`, `video`, `audio`, `archive`, `code`, `app` and `other`. Use double quotes for spaces or a literal leading exclamation mark. In Pinyin or Initials mode at least one positive name term must match a spelling. The others may match a spelling or the filename, in any order. For example, `pdf xmjh !旧版` and `xmjh pdf !旧版` yield the same set in Initials mode. Exclusions check both spellings and names. One folder condition narrows indexed parent paths by whole components. A pasted full path can also match an exact item. Nothing here adds a folder or scans a drive. Press Esc in the search or extension field to clear filters. Empty results and invalid queries disable result actions. Limit each query to 32 terms.

## Settings

Choose **Settings…** in the lower left or press **Ctrl + ,**. The language initially follows Windows. Search, filters, scope, pause and index removal stay in the main window.

- **Shortcut**. Turn on **Ctrl + Alt + Space** to wake a running copy. With an index available after the main window has been released, you can start typing in a Windows edit field while the results view loads. The shortcut lasts for this session unless you select **Keep enabled on next launch**. If the key is taken, open the window manually.
- **Keep running in the tray on close** is off by default. Enable it to keep the index and folder monitoring in memory. The view is released after about ten idle seconds, waiting for an active load to finish. Reopening reuses your index and search. The query stays in the running process only. Open Search, pause live updates or quit from the tray. Pausing keeps the previous results searchable. Resuming rechecks selected locations.
- **Start at login** is off by default and requires tray mode. Enable it separately for the current Windows account. A login launch hides the main window and restores only a previously saved index. Windows can block startup from system settings. Turn off login before disabling tray mode. Quitting stops monitoring and releases the shortcut while retaining preferences.
- Before moving or removing this portable app, turn off login, remove the saved index if desired, then quit. Background and shortcut preferences live in `%LOCALAPPDATA%\QuickFind\background-v1.json`. Updates keep your choices.

![QuickFind Settings](docs/screenshots/settings-en.png)

## Coverage

- Search matches names within the selected scope. Path filters use indexed parent folders. File types come from extensions. QuickFind does not read file contents. It skips hidden, system, offline, inaccessible and reparse entries, network paths and unsupported names. The skipped count can represent an entire subtree.
- Initial scan limits include 4 million entries, 160 MiB of name data, 750,000 directory paths, 96 MiB of directory text and a depth limit. These are safeguards, not memory or speed guarantees. Choose a smaller scope if coverage is limited. Some alternate pronunciations may be omitted.
- The Windows test fixture covers live changes and snapshot recovery. Full-drive coverage, real login, physical shortcut activation, IME handoff, Explorer selection and like-for-like performance against Everything still need verification. Keep your existing search tool until it meets your needs. Screenshots use synthetic data.

## Linux and macOS core

Windows is the packaged desktop target. The Rust core also supports a manually selected Unix folder. It keeps distinct spellings of names, including case variants on case-sensitive volumes. Search remains case-insensitive. Use `/` as a separator. A backslash is part of a filename. Regular UTF-8 names can contain colons, trailing spaces and trailing dots. The scanner skips control characters, invalid UTF-8 and symbolic links. A filesystem root, a path through a symbolic link and overlapping roots are refused. Choose a trusted local folder. Mounted filesystems and dotfiles can be included. These checks do not lock a Unix directory against concurrent replacement.

A Unix snapshot uses a separate format. Select the folder again to rebuild a legacy index, which may have omitted valid names. Windows keeps its existing snapshot format. The folder-only interface offers manual refresh and opening the parent directory. Drive selection, automatic monitoring, Properties, background mode, system-wide shortcuts and login launch remain Windows features.

Run `cargo test --locked --workspace --no-default-features --release --lib --test unix_scope` for core checks without a desktop runtime. Linux under WSL has been tested with synthetic folders. Linux and macOS graphical integration, permissions and native shortcuts still require device checks. No Unix installer is available.

## Build and checks

Use a Windows x64 Rust MSVC toolchain, Visual Studio C++ build tools, WebView2 Runtime and Node.js for the checks.

```sh
node tests/strings.cjs
cargo test --locked --workspace --release --lib
cargo test --locked --release --bin QuickFind
cargo build --locked --release --bin QuickFind
```

Run `target/release/QuickFind.exe` beside its loader DLL if emitted. Windows CI packages each main build. Only matching stable version tags publish releases. Regenerate the screenshots with `node tests/screenshots.cjs <chrome-path>`. The optional `tests/window.js` harness needs an isolated WebView with a synthetic 1,000-file fixture and test-only mutation, action log and completion commands. Record shell dispatches in the fixture instead of launching external apps. It is excluded from the application. See [third-party notices](THIRD-PARTY.txt).

Optional offline UI tests use Playwright and Chromium. Run `node tests/search.cjs` with `QUICKFIND_PLAYWRIGHT` and `QUICKFIND_CHROMIUM` set to local paths when needed. It replaces Tauri and clipboard operations with in-memory fixtures.
