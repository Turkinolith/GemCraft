# Installing GemCraft

GemCraft 1.0 runs on Windows 10/11 (x64), macOS 11 or later (Apple silicon and Intel) and 64-bit Linux. It works offline and needs no account. It needs a graphics driver with Vulkan, Metal, DirectX 12 or OpenGL 3.3.

## Windows

**Installer (`GemCraft-1.0.1-x64.msi`).** Double-click it and follow the steps. It installs to `Program Files\GemCraft` and adds GemCraft to the Start menu and the desktop. It also opens `.gemcraft` designs on double-click. Installing a newer version replaces the old one. Remove GemCraft in **Settings › Apps › Installed apps**; your settings and designs are kept.

The installer is not code-signed yet. If Windows SmartScreen says it "protected your PC", choose **More info › Run anyway**.

**Portable (`GemCraft-1.0.1-win64.zip`).** Extract the whole ZIP into a writable folder, for example on a USB stick, and open `GemCraft.exe`. Nothing is installed.

## macOS

Open `GemCraft-1.0.1-macos.dmg` and drag **GemCraft** onto **Applications**. The app is not notarized by Apple, so the first time, right-click (or Control-click) GemCraft in Applications, choose **Open**, then **Open** again. After that it opens normally.

The first time you turn on **Phone / tablet** in the Cutting Assistant, macOS asks whether GemCraft may find devices on your local network. Allow it so your phone can connect.

To open a design, use **File › Open** in GemCraft. Double-clicking `.gemcraft` files in Finder does not open them in GemCraft yet.

## Linux

**Debian and Ubuntu (`gemcraft_1.0.1_amd64.deb`).** Requires Ubuntu 22.04 or later, or Debian 12 or later:

```
sudo apt install ./gemcraft_1.0.1_amd64.deb
```

GemCraft appears in the applications menu, and `.gemcraft` designs open in it. Remove it with `sudo apt remove gemcraft`.

**Any distribution (`GemCraft-1.0.1-linux-x86_64.tar.gz`).** Extract it and run `./gemcraft` in the extracted folder. It needs GTK 3 and xkbcommon, which desktop distributions include, and works on X11 and Wayland.

## Where GemCraft keeps your data

| Copy | Settings, recovery, saved materials | Default output folder |
|---|---|---|
| Windows installer | `%APPDATA%\GemCraft` | `Documents\GemCraft` |
| macOS | `~/Library/Application Support/GemCraft` | `~/Documents/GemCraft` |
| Linux `.deb` | `~/.local/share/gemcraft` | `~/Documents/GemCraft` |
| Portable ZIP or tarball | `portable-data` beside the program | the program folder |

A portable copy keeps everything beside the program while its `portable-data` folder exists. Delete that folder to make it use your user profile like an installed copy. The `GEMCRAFT_DATA_DIR` environment variable chooses another settings folder.

Designs are saved where you choose. Uninstalling GemCraft never removes your designs or settings.

## Desktop MCP connection

The **Desktop MCP** connection that lets an AI assistant edit the open design uses a Windows named pipe, so it is available on Windows only. The separate `gemcraft-mcp` program (`GemCraftMcp.exe` on Windows) works on every platform with `--workspace` and `--library`. See [the library and MCP guide](DESIGN_LIBRARY_AND_MCP.md).
