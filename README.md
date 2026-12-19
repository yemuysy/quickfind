# QuickFind

[简体中文](README.zh-CN.md) · Windows x64 · Rust + Tauri · [MIT](LICENSE)

Search a local folder by filename, Chinese pinyin or initials. Combine a file type with an extension to narrow the results. QuickFind works independently and does not rely on a separate index service.

![QuickFind in dark mode with synthetic launch documents](docs/screenshots/en.png)

## Find a file

1. Select **Choose Folder** or press **Ctrl + O**. Pick a regular folder on a local drive. The app indexes names in that folder and its subfolders in memory.
2. Choose **Filename**, **Pinyin** or **Initials**. For example, search for 项目计划.pdf with `xiangmujihua` or `xmjh`. Choose **Documents** or enter `pdf` to filter without a query.
3. Press **↑** or **↓** to select a result. Press **Enter** to locate it in File Explorer. **Ctrl + F** focuses the search field. Refresh after changes. Use the × next to Refresh to remove the folder.
4. The language menu follows Windows initially and remembers your selection. The keyboard button offers **Ctrl + Alt + Space** for this session only. Enable it explicitly to bring back a minimized window. Click again to disable. If registration fails, use the window normally.

## Scope and current limits

This source build searches a single folder. It does not scan all drives on installation, maintain a persistent index, monitor changes or start at login. A minimized window still holds the index. Closing it quits the app and releases the shortcut. Keep your existing search tool until coverage and performance have been verified for your workload.

- No file content indexing. Results show relative paths. File type is based on the extension. Folder names are not separate results.
- The scan skips hidden, offline, system, inaccessible and reparse entries. Drive roots and network folders are excluded. The snapshot stops at 100,000 files, 20,000 directories or 16 MiB of stored path text. This is not a total memory cap. Narrow the scope if the limit is reached. Some alternate pronunciations may be omitted.
- Real global shortcut activation, Explorer selection, multi-drive updates and end-to-end search latency still need separate testing. The screenshot uses synthetic results in the actual interface.

## Build and checks

Use a Windows x64 Rust MSVC toolchain, Visual Studio C++ build tools, WebView2 Runtime and Node.js for the checks.

```sh
node tests/strings.cjs
cargo test --locked --workspace --release --lib
cargo build --locked --release --bin QuickFind
```

Run `target/release/QuickFind.exe` beside its loader DLL if emitted. Windows CI packages each main build. Only matching stable version tags publish releases. Regenerate both screenshots with `node tests/screenshots.cjs <chrome-path>`. The optional `tests/window.js` harness needs an isolated WebView with a synthetic 1,000-file fixture and a test-only completion command. It is excluded from the application. See [third-party notices](THIRD-PARTY.txt).
