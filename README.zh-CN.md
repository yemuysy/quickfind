# QuickFind 文件搜索

[English](README.md) · Windows x64 · Rust + Tauri · [MIT](LICENSE)

在 Windows 上按名称、全拼或首字母找文件和文件夹。支持组合类型和扩展名筛选，也可以只查文件夹。QuickFind 在本机独立运行，无需其他索引服务。

[下载 Windows x64 压缩包](https://github.com/yemuysy/quickfind/releases/latest)，完整解压 QuickFind 文件夹后运行 `QuickFind.exe`。需要 WebView2 运行时。

![QuickFind 浅色界面中的合成发布文档](docs/screenshots/zh-CN.png)

## 查找文件

1. 点击「选择磁盘」，勾选一个或多个本机固定磁盘并确认。也可以点「选择文件夹」或按 **Ctrl + O** 限定范围。首次打开时没有预选磁盘。
2. 可勾选保存索引。文件名和路径以未加密形式保存在 `%LOCALAPPDATA%\QuickFind\index-v1.qfi`。下次启动先载入快照，再扫描已选位置，核对关闭期间的变化。核对时结果可能不全。更换范围会替换当前选择。点击刷新旁的 **×** 并确认，可停止监听并删除已保存的索引。原文件不受影响。
3. 选择「文件名」「全拼」或「首字母」。例如输入 `xiangmujihua` 或 `xmjh` 找到「项目计划.pdf」。留空搜索框可以只按类型或扩展名筛选。清空扩展名后才会匹配文件夹。按 **Ctrl + F** 聚焦搜索框，按 **↑ ↓** 选择结果，单击只选中。按 **Enter** 或双击直接打开文件、文件夹或快捷方式。
4. 运行期间，程序监听所选范围内的名称变化。若提示实时更新暂停或结果滞后，请刷新索引。如果原位置已改变或快照损坏，可清除已保存的索引并重新选择。
5. **Ctrl + Enter** 在资源管理器中定位选中项，**Ctrl + Shift + C** 复制完整路径，**Alt + Enter** 查看属性。右键或 **Shift + F10** 还可以复制名称。**Page Up / Down** 在当前页内移动。**Esc** 依次关闭菜单、清空筛选或关闭搜索窗口。
6. 如果结果被替换或移动，请重新选择或刷新。程序会在执行操作前检查当前范围、查询和目标身份。请只打开可信程序和快捷方式。

## 设置

在左下角点 **设置…** 或按 **Ctrl + ,**。语言首次跟随 Windows，更改后立即生效并保留。可选的 **Ctrl + Alt + 空格** 只在本次运行中唤醒搜索，默认关闭。快捷键被占用时仍可使用窗口。最小化保留窗口、索引和监听，关闭窗口会退出并释放热键。程序不会注册登录启动项或后台服务。

![QuickFind 设置](docs/screenshots/settings-zh-CN.png)

## 范围与限制

- 按名称匹配，路径用于定位，文件类型由扩展名判断。不读取文件正文。跳过隐藏、系统、脱机、无法访问的项目、重解析点、网络路径及不支持的名称。跳过一项可能包含整个子目录。
- 首次扫描受 400 万项、160 MiB 名称数据、75 万个目录路径、96 MiB 目录文本和深度限制保护。这些上限不代表总内存或速度保证。覆盖不全时请缩小范围。部分多音字组合可能被截断。
- Windows 已在隔离样本中验证文件变化和快照恢复。整盘覆盖率、真实快捷键唤醒、资源管理器定位及与 Everything 的同范围性能对照仍待验证。建议先保留原搜索工具。截图使用合成数据。

## 构建与检查

需要 Windows x64 Rust MSVC 工具链、Visual Studio C++ 生成工具、WebView2 运行时。检查脚本使用 Node.js。

```sh
node tests/strings.cjs
cargo test --locked --workspace --release --lib
cargo build --locked --release --bin QuickFind
```

运行 `target/release/QuickFind.exe`，如果生成了加载器 DLL 请放在同一目录。Windows 持续集成会为主分支打包，仅版本一致的正式标签触发发布。运行 `node tests/screenshots.cjs <Chrome路径>` 可重新生成四张截图。可选的 `tests/window.js` 需要隔离的 WebView、1,000 个合成文件和专用测试回调。通过 calls 记录系统操作，测试时不启动外部程序。测试脚本不随应用加载。参见[第三方声明](THIRD-PARTY.txt)。
