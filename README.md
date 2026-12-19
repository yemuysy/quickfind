# QuickFind

[简体中文](README.zh-CN.md) · Windows x64 · Rust + Tauri · [MIT](LICENSE)

Search files and folders on Windows by name, Chinese pinyin or initials. Combine a file type with an extension, or narrow a search to folders. QuickFind runs locally and needs no external index service.

[Download the Windows x64 ZIP](https://github.com/yemuysy/quickfind/releases/latest) and extract the entire QuickFind directory. Open `QuickFind.exe`. WebView2 Runtime is required.

![QuickFind in dark mode with synthetic launch documents](docs/screenshots/en.png)

## Find a file

1. Select **Choose Drives** and confirm one or more local fixed drives, or use **Choose Folder** (**Ctrl + O**) for a smaller search. Nothing is selected on first launch.
2. Optionally save the index. QuickFind stores names and paths in `%LOCALAPPDATA%\QuickFind\index-v1.qfi` without encryption. On restart it restores the snapshot and rescans the selected locations to catch changes made while closed. Results may be incomplete during verification. Switching scope replaces the current selection. Use **×** next to Refresh to stop watching and delete the saved index. Your files are untouched.
3. Choose **Filename**, **Pinyin** or **Initials**. Find 项目计划.pdf by entering `xiangmujihua` or `xmjh`. Leave the query empty to filter by type or extension. Clear the extension to include folders. **Ctrl + F** focuses search. **↑** and **↓** select results. **Enter** requests selection in File Explorer.
4. While the app runs, it monitors names in the chosen locations. If monitoring pauses or results seem stale, refresh the index. If a saved location has changed or the snapshot is unreadable, delete the saved index and select the location again.
5. The language follows Windows initially and remembers your choice. Click the keyboard button to enable **Ctrl + Alt + Space** for this session only. Click again to disable. If unavailable, use the window directly. Minimizing keeps the window, index and monitoring active. Closing quits and releases the shortcut. No login item or background service is installed.

## Coverage

- Search matches names. Paths provide context. File types come from extensions. QuickFind does not read file contents. It skips hidden, system, offline, inaccessible and reparse entries, network paths and unsupported names. The skipped count can represent an entire subtree.
- Initial scan limits include 4 million entries, 160 MiB of name data, 750,000 directory paths, 96 MiB of directory text and a depth limit. These are safeguards, not memory or speed guarantees. Choose a smaller scope if coverage is limited. Some alternate pronunciations may be omitted.
- The Windows test fixture covers live changes and snapshot recovery. Full-drive coverage, physical shortcut activation, Explorer selection and like-for-like performance against Everything still need verification. Keep your existing search tool until it meets your needs. Screenshots use synthetic data.

## Build and checks

Use a Windows x64 Rust MSVC toolchain, Visual Studio C++ build tools, WebView2 Runtime and Node.js for the checks.

```sh
node tests/strings.cjs
cargo test --locked --workspace --release --lib
cargo build --locked --release --bin QuickFind
```

Run `target/release/QuickFind.exe` beside its loader DLL if emitted. Windows CI packages each main build. Only matching stable version tags publish releases. Regenerate both screenshots with `node tests/screenshots.cjs <chrome-path>`. The optional `tests/window.js` harness needs an isolated WebView with a synthetic 1,000-file fixture and test-only mutation and completion commands. It is excluded from the application. See [third-party notices](THIRD-PARTY.txt).
