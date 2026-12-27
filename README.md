# SnapInk

SnapInk is a Rust screenshot editor with an in-memory dashboard and on-device OCR.

The Windows selection overlay now opts out of full-screen detection. This prevents the Do Not Disturb bell from flashing after free capture, fixed-region setup and window selection. SnapInk leaves your Windows notification settings unchanged.

In the Windows dashboard and editor, **Ctrl+C** copies the image even if text is selected in the OCR panel. After a direct screenshot, repeated copies use the new screenshot until you interact with the editor again. Use **Capture + OCR** or **Copy text** when you want text. You can still copy selected text while typing a label.

When SnapInk is in the tray, a regular capture already puts the image on the clipboard. Press **Ctrl+V** to paste it. The app in front handles **Ctrl+C** and can replace your screenshot with its own selection.

## Downloads

- [Windows 11 x64 installer v0.6.2](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.2/SnapInk-v0.6.2-Setup-x64.msi) · [Install or switch from the ZIP](#run-on-windows)
- [Windows x64 portable ZIP v0.6.2](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.2/SnapInk-v0.6.2-Windows-x64.zip) · [Release notes and checksum](https://github.com/Sentinel95/SnapInk/releases/tag/v0.6.2)
- [Apple silicon DMG v0.6.1](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.1/SnapInk-v0.6.1-macOS-arm64.dmg) · [Release notes and checksum](https://github.com/Sentinel95/SnapInk/releases/tag/v0.6.1)

## Apple silicon Macs (0.6.1)

SnapInk targets **macOS 13 Ventura or later on Apple silicon**.

Use **Command+C** for images in Dashboard and the editor. Choose **Copy text** for OCR results or press **Control+Shift+5** to capture text directly. With the app hidden, press **Command+V** to paste your screenshot.

Open the DMG and drag SnapInk into Applications. This build is ad hoc signed and has no Apple Developer ID or notarization. macOS may block it on first launch.

## Test and build on a Mac

1. Install Apple's Xcode Command Line Tools and stable Rust for Apple silicon from [rustup.rs](https://rustup.rs/). The first build needs internet access to download the locked dependencies.
2. Double-click **Build SnapInk.command**, or run `bash macos/build.sh` from the extracted project directory in Terminal. Run this from your desktop with other copies of SnapInk closed. The native test briefly opens a window and registers Control+Option+Shift+F7 and F8 in sequence.
3. The script runs the AppKit integration checks and Rust tests before building the app. It verifies the arm64 binary, deployment target, local signature, launch and disk image. On success, find `dist/SnapInk-v0.6.1-macOS-arm64.dmg` and drag SnapInk into Applications.

Read [the Mac guide](macos/ReadMe.txt) for shortcuts, screen recording access and menu bar behavior. Use the [manual checklist](macos/Checks.md) to verify captures and sign-in on the target computer.

The remaining sections describe the Windows version.

## Run on Windows

Choose one Windows package. Both run offline and include the same v0.6.2 capture, OCR and editing features.

### Install or switch from the portable ZIP

1. Save edits and any captures you want to keep. Right-click the tray icon and choose **Exit SnapInk**. Closing the window leaves SnapInk running. Exiting clears the in-memory dashboard.
2. Download the MSI above. It is unsigned. To check the download, run the command below from its folder and compare the result with the published SHA-256.
3. Open the MSI and select **Next**. Optionally check **Also create a desktop shortcut**, then select **Next**, **Install** and **Finish**. Setup installs to `%LOCALAPPDATA%\Programs\SnapInk` for your Windows account and adds SnapInk to Start.
4. Launch SnapInk from Start. Check your capture shortcuts and **Settings > Start in tray at sign-in**. Setup redirects an existing SnapInk tray startup entry to the installed copy. Your preferences remain in `%LOCALAPPDATA%\SnapInk\settings.json`.
5. If switching from the ZIP, test a capture and paste it with **Ctrl+V**. Once satisfied, move any personal files out of the old extracted folder before deleting it. Setup leaves that folder alone.

```powershell
Get-FileHash .\SnapInk-v0.6.2-Setup-x64.msi -Algorithm SHA256
```

Expected SHA-256 for the published MSI is `D125475FD664B0E0917DDF14396A8226CCD1919E4B620A7F419B704C8CEFC00F`.

### Upgrade or uninstall

Exit SnapInk from the tray before running a newer MSI. Setup replaces the older MSI installation and blocks downgrades. To remove SnapInk, turn off **Start in tray at sign-in**, exit the app and choose **Windows Settings > Apps > Installed apps > SnapInk > Uninstall**. Your settings file and exported PNGs remain on disk.

### Portable ZIP

Extract the ZIP to a permanent folder and run **SnapInk.exe**. If you move the portable folder, disable startup first and enable it again from the new location.

## Dashboard

Close SnapInk with **X** to leave it running in the tray. Take a screenshot with **Ctrl+Shift+4** or capture text with **Ctrl+Shift+5**. Click the tray icon to see the latest original and a strip of recent captures. Click a thumbnail and choose **Edit capture** or double-click it. All editing tools use the full-size image. **Copy image** copies the original, and **OCR** opens it for text recognition.

When SnapInk is hidden or minimized, each screenshot copies the latest image to the clipboard and keeps the original in Dashboard. Capture + OCR copies plain text instead and keeps the image too. Use **Ctrl+V** to paste. The editor stays hidden through repeated captures. Only the selection overlay appears for modes that need it. If copying or OCR fails, the image is still on Dashboard. Preview preferences apply only with the editor open. This replaces the old Stay in tray after capture switch.

### Return to an edit

Choose **Dashboard** while editing. The active capture is marked **Editing**. Click **Resume editing**, double-click its thumbnail or press **Enter** with that capture selected. From any other capture, choose **Back to editor**, click **Dashboard** again or press **Esc**. Your annotations, zoom, pan, OCR panel and undo history stay in place.

The dashboard previews the original. To start over, right-click the active capture and choose **Edit original...**. SnapInk asks before discarding changes or OCR results. One document can be open at a time. Save changes with **Save PNG** before replacing it or quitting.

### Open a capture in a photo viewer

Click **Open in viewer** for the default Windows PNG viewer. Right-click a thumbnail or the large preview and select **Open with...** to choose from the PNG apps Windows recommends. This leaves the Windows default unchanged. Right-click also offers editing, copying, text recognition and removal.

External apps receive a full-resolution temporary PNG of the original, including anything covered by edits. Use **Save PNG** in the editor to share an annotated or redacted image. SnapInk tries to remove temporary copies when the capture leaves history or the app exits. Files locked by a viewer or left after a crash may remain in the Windows temporary folder.

SnapInk keeps up to 12 captures in memory. Large captures can reduce that count. The oldest drop off first as the images reach 192 MiB, and the latest is always retained. **Remove** forgets one original. **Clear** forgets all listed originals. Neither clears the open document or clipboard. **Exit SnapInk** ends the session and discards the dashboard. Capturing alone keeps images in memory.

## Tray menu

The tray menu closes when the pointer stays outside it and its submenus for about 350 ms. Move back into the menu during that interval to keep it open, or use Esc to dismiss it immediately. The menu releases focus when dismissed. A capture shortcut received while the menu is open closes the menu before the capture runs.

If a tray menu stays open, press **Esc**, then right-click the icon again and choose **Exit SnapInk**.

## Quick start

Press **Ctrl+Shift+5**, select the text on screen, then press **Ctrl+V** in a text field once recognition finishes. Capture + OCR copies plain text by default. It does not paste for you. If no text is detected, SnapInk leaves the clipboard untouched. Right-click the tray icon to check the last copy result.

Press **Ctrl+Shift+4** to take a regular screenshot. With the editor closed it goes to both the clipboard and Dashboard.

Right-click the tray icon and point to **Settings**. Use the submenus without opening the editor.

- **Screenshot (editor open)** controls whether a screenshot opens in the editor or copies as an image.
- **Capture + OCR (editor open)** controls whether you can review and correct recognized text first or copy it immediately.
- **Capture mode** changes the selection method. **Set fixed region** lets you redraw the rectangle.
- **Capture shortcut** and **OCR shortcut** let you choose a modifier combination and a key. Checked entries show the current choices.
- **Start in tray at sign-in** toggles Windows startup.

These preferences also appear in the main window. Direct copy preserves the current document and keeps a hidden editor hidden. An immediate preview replaces the current image, so save your changes first. OCR may confuse similar characters, such as I and l. Use Preview for text that needs checking.

## Capture a game or app

Choose a mode in the second toolbar. It applies to both capture commands, including the global shortcuts and tray menu.

| Mode | What happens |
| --- | --- |
| Free capture | Drag a rectangle anywhere on the frozen desktop, including part of an app. |
| Fixed region | The first capture saves your rectangle and takes a shot. Future captures reuse those screen coordinates. Use **Set area** to redraw it without replacing the current image. |
| App window | Hover over an app to see the outline, then click to capture its visible bounds. |
| Full screen | Capture the whole desktop across displays. |

Press **Esc** or right-click to cancel a selection. Keep your game visible. Windowed or borderless mode is recommended. Other windows covering the game can appear, and exclusive fullscreen or protected content can be blank. A fixed region stays in the same screen position when a window moves. After rearranging displays, use **Set area** again.

## Shortcuts and background operation

| Action | Global default | In the editor |
| --- | --- | --- |
| Capture | Ctrl+Shift+4 | Ctrl+N |
| Capture and run OCR | Ctrl+Shift+5 | Ctrl+Shift+N |
| Read the current image | | Ctrl+R |

Open **Settings**, choose the modifiers and key for each shortcut, then click **Apply** on each changed row. If Windows refuses a combination, choose another or close the conflicting app and click **Retry**. A failed change preserves your previous working shortcut. In OCR preview mode, click **Copy text** when ready.

Close the editor with **X** to keep it in the notification area. Click the tray icon to reopen or right-click to capture or **Exit SnapInk**. You can also quit from Settings. If Windows cannot create a tray icon, the editor stays accessible and warns that closing will exit.

**Start SnapInk in the tray when I sign in** is off by default. Turn it on in Settings to register the current executable for your Windows user. Turn it off before moving or deleting the executable. The option uses the SnapInk entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Mode, region, output choices, background behavior and shortcuts are stored in `%LOCALAPPDATA%\SnapInk\settings.json`.

## Editing

- Use **Open** (Ctrl+O), drop an image, or paste an image (Ctrl+V). PNG, JPEG, BMP and WebP files are supported. Transparent pixels are composited over white.
- Drag with Pen, Arrow, Box, Highlight, Blackout or Crop. Click the image with Text to add a label. Drag the pixel value to adjust thickness or font size.
- Scroll to zoom relative to the fitted view. Right-drag or middle-drag to pan. **Fit** resets the view.
- Ctrl+Z undoes the last edit and Ctrl+Y redoes it. The app keeps a limited undo history for the current image only.
- **Copy** (Ctrl+C) copies the edited image. **Save PNG** (Ctrl+S) writes the full-resolution result. Save before opening another image, opening another preview, creating a text image or quitting. These actions replace or discard the current document without a prompt.

## Move text on a screenshot

1. Choose **Text**, click the image, type a label and click **Add text**.
2. With **Text** selected, point at the label to see its outline. Drag it into position and release. Press **Esc** during a drag to cancel.
3. Use the curved left arrow (**Ctrl+Z**) to undo a move or the curved right arrow (**Ctrl+Y**) to redo it. Each drag counts as one edit.

You can switch tools and return to **Text** to move earlier labels. Use **Back to editor** from Dashboard to resume the same document. Labels remain movable while that document is open. Saved PNGs and clipboard images contain the finished pixels, so reopening them won't restore movable labels.

## Text

**OCR** (Ctrl+R) reads the current edited pixels with Windows OCR. Correct the text in the side panel and click **Copy text**. OCR needs a locally installed Windows OCR language. It uses a supported profile language or the first installed recognizer. For small text, crop first. Editing the image clears the OCR panel.

**Text to image** makes a new black-on-white image from typed or pasted text. To annotate an existing image, select **Text** and click where the label should start.

## Privacy

Capture, annotations and OCR run on the PC. SnapInk keeps the original screenshot in its in-memory dashboard even after OCR, a failed copy or a Blackout edit. Remove that original if it contains sensitive details. The clipboard is shared with Windows and other clipboard managers when you copy something, including automatic copies. Use **Blackout** to cover details before copying or saving. **Highlight** is translucent. Undo can recover covered pixels in the current session.

## Building from source

Use stable Rust for x86_64-pc-windows-msvc with Visual Studio C++ tools and a Windows SDK. The first build needs access to the locked dependencies or an existing Cargo cache.

```powershell
cargo build --locked --release
cargo test --locked --release
```

The default output is target/release/SnapInk.exe. Add --offline when all dependencies are cached. Tests include brief selection windows with synthetic pixels and English OCR checks. Run the optional live shortcut test on a normal Windows desktop with Ctrl+Alt+Shift+F8 through F10 free using `cargo test --locked --release hotkey_conflict -- --ignored`. To test pasting into a native Windows text field and copying an image, start with an empty clipboard and run `cargo test --locked --release paste_ocr_into_windows_edit -- --ignored`. This test refuses to write to a nonempty clipboard. Run the native menu regression test on an idle desktop with `cargo test --locked --release popup_releases_focus -- --ignored --test-threads=1`. It opens real popup menus and posts test messages to SnapInk windows only. The Windows SDK resource compiler embeds the Explorer icon when available.

### Build and check the Windows installer

Use Windows PowerShell with WiX Toolset 3 and its UI extension. Run the Rust tests and release build above first. From the repository root, set `-Wix` to the directory containing `candle.exe` and `light.exe` if WiX did not set the WIX environment variable.

```powershell
.\setup\msi\Build.ps1 -Wix "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin"
.\setup\msi\Test-Plan.ps1
```

The output is `target\msi\SnapInk-v0.6.2-Setup-x64.msi`. The plan checks use Windows Installer without installing files. Run them on a clean Windows 11 x64 account to check the per-user path, both desktop shortcut choices, simulated Windows 10 rejection and downgrade protection. Use `-OfflineLink` only when Windows Installer validation is unavailable. It skips WiX validation. Rebuilt packages can have different hashes.

For a new release, update the Cargo and MSI versions, generate a new ProductCode, keep the UpgradeCode stable and update the test package path. Verify installation, startup, upgrade and removal on a test account before publishing.
