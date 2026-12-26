# SnapInk

SnapInk is an offline screenshot editor for Windows 11 x64, written in Rust. Capture a region, a window or the entire desktop. Copy an image or extract text with Windows OCR, then reopen the original from the tray to edit it.

## Windows download

Get **SnapInk-v0.4.1-Windows-x64.zip** from [Releases](https://github.com/Sentinel95/SnapInk/releases).

SHA-256 of the Windows ZIP is `c1e16ad4e8b5509e3f1c8e09061b3862c0f727063640c0fd5050b9ee05aad7a9`.

Extract the ZIP to a permanent folder and open **SnapInk.exe**. Exit the previous version first so it releases the capture shortcut. SnapInk works offline and needs no installer.

## Dashboard

Close SnapInk with **X** to leave it running in the tray. Take a screenshot with **Ctrl+Shift+4** or capture text with **Ctrl+Shift+5**. Click the tray icon to see the latest original and a strip of recent captures. Click a thumbnail and choose **Edit capture** or double-click it. All editing tools use the full-size image. **Copy image** copies the original, and **OCR** opens it for text recognition.

When SnapInk is hidden or minimized, each screenshot copies the latest image to the clipboard and keeps the original in Dashboard. Capture + OCR copies plain text instead and keeps the image too. Use **Ctrl+V** to paste. The editor stays hidden through repeated captures. Only the selection overlay appears for modes that need it. If copying or OCR fails, the image is still on Dashboard. Preview preferences apply only with the editor open. This replaces the old Stay in tray after capture switch.

Use **Dashboard** beside Settings to browse again. **Back to editor** or Esc resumes the current document with its undo history. Opening another shot for editing asks before discarding edits or OCR results. The dashboard keeps originals, so save edited versions with **Save PNG**.

SnapInk keeps up to 12 captures in memory. Large captures can reduce that count. The oldest drop off first as the images reach 192 MiB, and the latest is always retained. **Remove** forgets one original. **Clear** forgets all listed originals. Neither clears the open document or clipboard. **Exit SnapInk** ends the session and discards the dashboard. No screenshots are automatically saved to disk.

## Tray menu

The tray menu closes when the pointer stays outside it and its submenus for about 350 ms. Move back into the menu during that interval to keep it open, or use Esc to dismiss it immediately. The menu releases focus when dismissed. A capture shortcut received while the menu is open closes the menu before the capture runs.

Exit the older copy from its tray icon before launching this update. If the old menu is stuck, press Esc and use Settings > Exit SnapInk. The update keeps your shortcuts, capture mode and editor preferences. If you move the executable, turn startup off in the old copy, then turn it back on in the new one.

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
