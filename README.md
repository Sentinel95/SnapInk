# SnapInk

Capture a region or window, annotate the screenshot, and copy text with on-device OCR. On Windows and Apple silicon Macs, SnapInk can translate text directly on the image. Switch between the original and translated previews or copy the translated image. Screenshots and recognized text stay on your device.

## Apple silicon release · 0.10.6

[Read the macOS test report](SnapInk-v0.10.6-macOS-Test-Report.md) for the verified DMG, checksum and compatibility details. Both Apple silicon runs passed on macOS 15.8.3 and 26.7.3. The supported range remains 13 through 26.

Click the SnapInk menu bar icon to show the window. Click it again to hide it. Capture shortcuts keep working in the background. Right-click or Control-click the icon for **Settings**, capture commands and **Quit SnapInk**.

When you drag the title bar, SnapInk clears the previous hover position once so mouse movement can stop requesting unnecessary redraws. Hold **Option** and drag inside the editor to pan the image. Scroll during the drag to zoom from 25% to 1600%.

## Downloads

| Download | What you need |
| --- | --- |
| [SnapInk v0.9.9 for Windows 11 x64](https://github.com/Sentinel95/SnapInk/releases/download/v0.9.9/SnapInk-v0.9.9-Setup-x64.msi) | 29.08 MB MSI. Includes the translation engine and Chinese OCR. |
| [SnapInk v0.10.6 for Apple silicon](https://github.com/Sentinel95/SnapInk/releases/download/v0.10.6/SnapInk-v0.10.6-macOS-arm64.dmg) | **macOS 13 through 26** on Apple silicon only. [Check your macOS version and OCR support](#apple-silicon-macs-0106). |
| [Optional offline translation pack](https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF/resolve/main/Hy-MT2-1.8B-Q4_K_M.gguf?download=true) | 1.13 GB from [Tencent on Hugging Face](https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF). Keep the file on a local drive, then choose **Dashboard → Languages → Select pack**. |

Already using the Hy-MT2 pack? Keep your existing file. SnapInk reads it in place. [See setup and verification instructions](#optional-ai-translation-pack).

The Windows selection overlay now opts out of full-screen detection. This prevents the Do Not Disturb bell from flashing after free capture, fixed-region setup and window selection. SnapInk leaves your Windows notification settings unchanged.

Select text in **Extracted text** and press **Ctrl+C** to copy the selection. Use **Copy text** for the entire field. Without a text selection, Ctrl+C in the editor copies the image. After a direct screenshot, Ctrl+C keeps copying the latest screenshot until you interact with the editor again.

When SnapInk is in the tray, a regular capture already puts the image on the clipboard. Press **Ctrl+V** to paste it. The app in front handles **Ctrl+C** and can replace your screenshot with its own selection.

## Windows 0.9.9

In **Edit capture**, press **V** to move an annotation. Drag anywhere in its selection box, even between pen strokes or inside a hollow shape. Press **Esc** to deselect it when marks overlap. Press **T** to add or edit text. [See all editing shortcuts](#move-annotations-and-edit-text).

The Windows installer asks the installed copy to exit before checking for files in use. It leaves portable copies in other folders alone and skips tray processes it cannot inspect. Save your edits before upgrading.

Zoom either Dashboard image with **+**, **-** or the wheel. Drag to pan and choose **Fit** to reset. Switching between the original and translation keeps your position. At the bottom, **Copy image** and **Save image** use the entire visible version at full resolution. Saving creates a PNG. In the editor, **OCR**, **Copy** and **Save PNG** are together at the bottom right.

When you request image translation, SnapInk starts opening the local model while OCR reads the image. The translator waits until OCR finishes before allocating its inference buffers. On larger CPUs it can use up to eight threads for input and six for generation. The worker exits after the translation. Standard OCR keeps its models ready for five seconds between captures, then frees them. Your existing language pack still works.

SnapInk 0.9.9 for Windows keeps the Hy-MT2 1.8B translation model optional. Both Dashboard and the editor translate on the PC. The previous online translation options have been removed.

### Do I need the translation pack?

**No pack is needed to capture an image or copy text from it.** In **Settings → OCR language**, leave **Auto** selected to use built-in Chinese recognition and Windows OCR. That setting controls which text SnapInk reads. It does not translate the clipboard contents.

| Windows feature | Without the pack | With the Hy-MT2 pack |
| --- | --- | --- |
| Capture, edit, zoom, copy and save images | Available | Available |
| Capture + OCR and copy recognized text | Available | Available |
| Chinese OCR | Built in | Built in |
| OCR for other languages | Uses installed Windows recognizers | Same Windows recognizers |
| Dashboard → Translate to English | Basic Chinese-to-English dictionary preview. Unrecognized phrases may stay unchanged. | Offline AI translation |
| Dashboard → Languages → choose a translation target | Unavailable | Available for supported languages |
| Editor → translate extracted text | Unavailable | Available offline |

The model does not install additional Windows OCR languages. If you only want to paste recognized text, use **Ctrl+Shift+5** with the default shortcuts, then **Ctrl+V**.

### Capture and copy

**Ctrl+Shift+5** copies recognized text directly by default. To review it, open a capture in the editor and press **Ctrl+R**. Select part of the result and press **Ctrl+C**, or click **Copy text** for the entire result. Both use standard Windows Unicode text. Paste with **Ctrl+V**. A failed recognition leaves the clipboard unchanged. Right-click the tray icon for the latest result.

Auto uses built-in Chinese and Windows OCR. You can also select Chinese or a recognition language already available in Windows. SnapInk no longer scans optional .snaplang files. Old pack choices return to Auto. Existing files are left untouched. Recognition quality and language coverage depend on the image and installed Windows recognizers.

### Optional AI translation pack

Capture, editing, OCR and basic Chinese-to-English dictionary previews work without a pack. For multilingual translation, download [Hy-MT2-1.8B-Q4_K_M.gguf](https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF/resolve/main/Hy-MT2-1.8B-Q4_K_M.gguf?download=true) from Tencent to a permanent folder on a local drive. Keep the original filename. Its SHA-256 is dc5f44fcf1fa496ee7ad725982c0c8c553a4de00259b53af84c4b89fb0c06699.

Select a capture and choose **Dashboard > Languages... > Select pack...**. Choose that file. SnapInk stores only its location in %LOCALAPPDATA%\SnapInk\translation-pack.txt and loads the model in place. No restart is needed. If you move it, select it again. You can also place the file inside the Translator\Language Packs subfolder next to the installed translation engine. Uninstalling SnapInk leaves your own model file alone.

### Offline translation in the editor

Choose **OCR** or press **Ctrl+R**. Correct the extracted text if needed, select the target language and click **Translate offline**. Use **Copy translation** for the whole result, or select part and press **Ctrl+C**. **Show original** restores the editable OCR field. Changing the text or language clears the previous translation. The OCR hotkey still copies the recognized source text.

## Previous downloads

- [Windows 11 x64 installer v0.6.2](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.2/SnapInk-v0.6.2-Setup-x64.msi) · [Install or switch from the ZIP](#run-on-windows)
- [Windows x64 portable ZIP v0.6.2](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.2/SnapInk-v0.6.2-Windows-x64.zip) · [Release notes and checksum](https://github.com/Sentinel95/SnapInk/releases/tag/v0.6.2)
- [Apple silicon DMG v0.6.1](https://github.com/Sentinel95/SnapInk/releases/download/v0.6.1/SnapInk-v0.6.1-macOS-arm64.dmg) · [Release notes and checksum](https://github.com/Sentinel95/SnapInk/releases/tag/v0.6.1)

## Apple silicon Macs (0.10.6)

**SnapInk 0.10.6 supports Apple silicon Macs running macOS 13 Ventura through macOS 26 Tahoe.** Intel Macs are unsupported. macOS 26 is the highest verified major version.

| macOS version | Status for SnapInk 0.10.6 |
| --- | --- |
| 13 Ventura and 14 Sonoma | Within the target range. This release was not tested on these versions. |
| 15 Sequoia | [116 Rust tests passed on 15.8.3](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786/job/163265203277). Native AppKit and disk image checks passed. |
| 26 Tahoe | [116 Rust tests passed on 26.7.3](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786/job/163255422529). Native AppKit and disk image checks passed. |
| 27 and later | Outside the supported range. OCR may fail on macOS 27. |

**What happened on macOS 27?** Apple Vision failed to read a simple English image on a [hosted Mac running 27.0.1](https://github.com/Sentinel95/SnapInk/actions/runs/52367149550/job/161982789659), even after a CPU retry. This can prevent **Capture + OCR** from copying text and block image translation. We have not confirmed the issue on physical Macs. The app does not enforce an upper version limit.

The published DMG was built on macOS 15.8.3. Both successful runs used the same app code and verified the mounted disk image. The MacBook Neo display tests used simulated sizes.

[Mac source for this build](https://github.com/Sentinel95/SnapInk/tree/v0.10.6) · [Tests and DMG verification](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786)

SHA-256 for `SnapInk-v0.10.6-macOS-arm64.dmg`

```text
66017630ca2a50be0618b28e7d29b0e5a3d37675d5e92587a455855b16934110
```

Use **Control+Shift+4** for a screenshot or **Control+Shift+5** to copy text. Paste with **Command+V**. Set the OCR language in Settings or the menu bar. Apple Vision reads the text locally, including Chinese. Available languages depend on your version of macOS. **Command+C** copies selected OCR text, or the image when no text is selected. Closing the window keeps captures in Dashboard without reopening the editor.

Press **T** to add or edit text and **V** to move annotations by dragging anywhere in their selection box. Double-click a label or select it and press Return to edit it. Delete removes the selection. Use **Command+Z** to undo and **Command+Shift+Z** to redo.

Capture, OCR and basic Chinese-to-English dictionary previews work without a model. For multilingual image translation and translation of extracted text, use the same [optional Hy-MT2 file](#optional-ai-translation-pack) as Windows. Keep it outside the app on a local drive and select it in **Dashboard → Languages → Select pack**. SnapInk remembers the path. Zoom, pan, copy or save either image. Copy and Save use the full resolution.

Quit any running copy of SnapInk, open the DMG and drag SnapInk into Applications. Grant Screen Recording access when prompted. This build is ad hoc signed and has no Apple Developer ID or notarization. macOS may block it on first launch.

## Test and build on a Mac

1. Install Apple's Xcode Command Line Tools, CMake 3.20 or newer and stable Rust for Apple silicon from [rustup.rs](https://rustup.rs/). The first build needs internet access to download the locked Rust dependencies and pinned llama.cpp source. The app itself works offline.
2. [Download and extract the Mac v0.10.6 source](https://github.com/Sentinel95/SnapInk/archive/refs/tags/v0.10.6.zip). Double-click **Build SnapInk.command**, or run `bash macos/build.sh` from the extracted project directory in Terminal. Run this from your desktop with other copies of SnapInk closed. The native test briefly opens a window and registers Control+Option+Shift+F7 and F8 in sequence.
3. The script runs the AppKit integration checks and Rust tests before building the app. It verifies the arm64 binary, deployment target, local signature, launch and disk image. On success, find `dist/SnapInk-v0.10.6-macOS-arm64.dmg` and drag SnapInk into Applications.

Set `SNAPINK_TEST_MODEL` to the absolute path of the optional GGUF file to include the seven model tests in a local build. The GitHub Actions runner checks the model checksum, runs these tests and checks the real pasteboard. The disk image includes the CPU helper and excludes the model.

The display suite covers the four MacBook Neo scaling presets, MacBook Air and Pro sizes, iMac, Studio Display, Pro Display XDR, and landscape, ultrawide and portrait monitors. It checks Dashboard and the editor at three window sizes for each of 73 display configurations (41 at 2× and 32 at 1×). The resulting 438 layout checks cover button placement. The suite also checks the position of Chinese text on 73 full-size images and tests zoom, pan, PNG export and offline translation at all four Neo sizes. AppKit checks initial window placement for every display mode reported by the test Mac without switching resolutions. These are simulations and geometry checks. They do not replace physical display tests. [Review the test sizes](src/display_tests.rs).

[The separate macOS 26.7.3 run](https://github.com/Sentinel95/SnapInk/actions/runs/52371519758/job/161988692753) passed all 16 display and editor tests, including five additional small monitor modes. SnapInk needs at least **790 × 490 points** of content space, plus the title bar. On a 640 × 480 desktop the window cannot fit. The test checks the minimum window in that case.

To repeat just the layout and MacBook Neo interaction checks on an Apple silicon Mac, run the following from the project directory. These tests use synthetic images and do not need a translation pack.

```sh
cargo test --locked --bin SnapInk -- mac_display_layout_ macbook_neo_retina_drag_zoom_and_png --test-threads=1
```

Read [the Mac guide](https://github.com/Sentinel95/SnapInk/blob/v0.10.6/macos/ReadMe.txt) for shortcuts, screen recording access and menu bar behavior. Use the [manual checklist](https://github.com/Sentinel95/SnapInk/blob/v0.10.6/macos/Checks.md) to verify captures and sign-in on the target computer.

The remaining sections describe the Windows version.

## Run on Windows

Use Windows 11 x64. The MSI includes Chinese OCR and the translation engine. The separate model takes 1.13 GB on the drive you choose. The CPU runtime uses the Microsoft Visual C++ x64 runtime.

### Install or switch from the portable ZIP

1. Save edits and any captures you want to keep. For a portable copy, right-click the tray icon and choose **Exit SnapInk**. Closing the window leaves SnapInk running. Exiting clears the in-memory dashboard.
2. Use the SnapInk 0.9.9 MSI. It is unsigned. To check the download, run the command below from its folder and compare the result with the published SHA-256.
3. Open the MSI and select **Next**. Optionally check **Also create a desktop shortcut**, then select **Next**, **Install** and **Finish**. Setup installs to `%LOCALAPPDATA%\Programs\SnapInk` for your Windows account and adds SnapInk to Start.
4. Launch SnapInk from Start. Check your capture shortcuts and **Settings > Start in tray at sign-in**. Setup redirects an existing SnapInk tray startup entry to the installed copy. Your preferences remain in `%LOCALAPPDATA%\SnapInk\settings.json`.
5. If switching from the ZIP, test a capture and paste it with **Ctrl+V**. Once satisfied, move any personal files out of the old extracted folder before deleting it. Setup leaves that folder alone.

```powershell
Get-FileHash .\SnapInk-v0.9.9-Setup-x64.msi -Algorithm SHA256
```

The published v0.9.9 Windows MSI has SHA-256 `eb84e4ff37d0a0229dc901d50159b16feb1151426e4c94200f21279d2662e0e7`.

### Upgrade or uninstall

Save any edits and captures before upgrading. After you click **Install**, setup asks the installed SnapInk to exit through its tray command and waits for it to close. This clears unsaved edits and in-memory history. If setup asks you to retry, finish any active capture, close any dialogs and choose **Exit SnapInk** in the tray, then select **Retry**. Setup replaces the older MSI installation and blocks downgrades. To remove SnapInk, turn off **Start in tray at sign-in**, save any work and choose **Windows Settings > Apps > Installed apps > SnapInk > Uninstall**. Your settings file and exported PNGs remain on disk.

### Portable ZIP

Extract the ZIP to a permanent folder and run **SnapInk.exe**. If you move the portable folder, disable startup first and enable it again from the new location.

## Dashboard

Close SnapInk with **X** to leave it running in the tray. Take a screenshot with **Ctrl+Shift+4** or capture text with **Ctrl+Shift+5**. Click the tray icon to see the latest original and a strip of recent captures. Click a thumbnail and choose **Edit capture** or double-click it. All editing tools use the full-size image. **Copy image** copies the original, and **OCR** opens it for text recognition.

When SnapInk is hidden or minimized, each screenshot copies the latest image to the clipboard and keeps the original in Dashboard. Capture + OCR copies plain text instead and keeps the image too. Use **Ctrl+V** to paste. The editor stays hidden through repeated captures. Only the selection overlay appears for modes that need it. If copying or OCR fails, the image is still on Dashboard. Preview preferences apply only with the editor open. This replaces the old Stay in tray after capture switch.

### Translate a screenshot offline

Select a capture and click **Translate to English**, or use its right-click menu. To choose another output language with the optional pack, click **Languages...**, choose the OCR source and target language, then click **Translate**. For example, choose your English recognizer and **Simplified Chinese**. Auto combines the built-in Chinese reader with the default Windows recognizer. To read another script, select its installed Windows OCR language. This selection is separate from your capture hotkey settings.

Choose **Original** or the target language to compare. The Dashboard keyboard shortcut **Ctrl+C**, right-click menu, **Open in viewer** and **Edit capture** still use the original. Changing captures or leaving Dashboard discards the translation preview.

Translation runs on the CPU in a hidden process. SnapInk sends text only through local pipes. The worker exits after each job or cancellation. Ordinary screenshots, tray captures and OCR do not start it. SnapInk never downloads a model or calls an online translation service.

Translation quality depends on OCR, the fonts available on your PC and the surrounding text. Small labels may be skipped. For a difficult image, open **OCR**, correct the text and translate it in the editor. Without the model, the quick English command retains the limited Chinese dictionary preview.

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
| Fixed region | The first capture saves your rectangle and takes a shot. Future captures reuse those screen coordinates. On Mac, **Set area** takes a screenshot immediately. Windows 0.9.9 saves the new area for the next shot. |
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

## Move annotations and edit text

1. In **Edit capture**, press **T** or choose the **T** icon. Click an empty spot, type a label and choose **Add text**.
2. Press **V** to activate **Move**. Drag a text label, pen stroke, arrow, box outline, highlight or blackout. Grab anywhere inside its selection box, including empty space or the outline. The selected box takes priority over overlapping marks. Press **Esc** to deselect it before choosing another mark. Press **Esc** during a drag to cancel. Choose a drawing tool or press **T** to leave Move mode. **Ctrl+V** still pastes.
3. Double-click a label, or select it and choose **Edit text** or press **Enter**. Change the wording or font size, then choose **Apply**. **Cancel** leaves the label unchanged. A partially cropped label opens with a blank replacement field so cropped text stays hidden.
4. Press **Delete** to remove the selected annotation, even during a drag. Inside a text field, Delete edits the field. Press **Esc** on the canvas to deselect.
5. Use **Ctrl+Z** to undo or **Ctrl+Y** to redo a change. Each edit, move or deletion is a single step.

Moving or deleting a blackout exposes the pixels underneath. Check the result before sharing. Crop changes the image boundary and can be undone. Use **Back to editor** from Dashboard to resume the same document. Annotations remain movable while that document is open. Saved PNGs and clipboard images contain the finished pixels, so reopening them won't restore movable labels.

## Text

**OCR** (Ctrl+R) reads the current edited pixels with Windows OCR. Correct the text in the side panel and click **Copy text**. Chinese recognition is included. Other input languages need a Windows OCR recognizer. It uses a supported profile language or the first installed recognizer. For small text, crop first. Editing the image clears the OCR panel.

**Text to image** makes a new black-on-white image from typed or pasted text. To annotate an existing image, select **Text** and click where the label should start.

## Privacy

Capture, annotations and OCR run on the PC. SnapInk keeps the original screenshot in its in-memory dashboard even after OCR, a failed copy or a Blackout edit. Remove that original if it contains sensitive details. The clipboard is shared with Windows and other clipboard managers when you copy something, including automatic copies. Use **Blackout** to cover details before copying or saving. **Highlight** is translucent. Undo can recover covered pixels in the current session.

## Building from source

Windows builds generate a compact word list from `models/cedict.txt` at compile time. Keep that file and the two `models/zh-*.tsv` files with the source. See `models/THIRD-PARTY-NOTICES.txt` for dictionary credits and licensing.

Use stable Rust for x86_64-pc-windows-msvc with Visual Studio C++ tools and a Windows SDK. The first build needs access to the locked dependencies or an existing Cargo cache.

```powershell
cargo build --locked --release
cargo test --locked --release
```

The default output is target/release/SnapInk.exe. Add --offline when all dependencies are cached. Tests use hidden selection windows with synthetic pixels, Windows English OCR, and built-in Chinese OCR. The optional visibility check shows a small test window. Run the optional live shortcut test on a normal Windows desktop with Ctrl+Alt+Shift+F8 through F10 free using `cargo test --locked --release hotkey_conflict -- --ignored`. To test pasting into a native Windows text field and copying an image, start with an empty clipboard and run `cargo test --locked --release paste_ocr_into_windows_edit -- --ignored`. This test refuses to write to a nonempty clipboard. Run the native menu regression test on an idle desktop with `cargo test --locked --release popup_releases_focus -- --ignored --test-threads=1`. It opens real popup menus and posts test messages to SnapInk windows only. The Windows SDK resource compiler embeds the Explorer icon when available.

### Background Windows paste check

On a test account, save any clipboard contents you need first. This optional test replaces the clipboard with synthetic text. Run `cargo rustc --release --locked --example ocr_paste -- --cfg test` and copy the resulting example into an empty directory as `SnapInk-Clipboard-Check.exe`. Launch that copy once. It posts simulated hotkey messages to its own hidden capture worker, uses real Windows clipboard writes and checks WM_PASTE in a hidden Edit control. The adjacent log must show four passes and a successful final result. No desktop pixels are captured. Physical shortcut registration and interactive selection need separate testing. The installer excludes this test executable.

### Stage the offline translator for Windows

For a full build use the official [llama.cpp b13368 release](https://github.com/ggml-org/llama.cpp/releases/tag/b13368) Windows CPU x64 ZIP and matching source ZIP. Place those two inputs in the current directory or adjust the paths below. Keep them outside version control. The build script checks their hashes, compiles the helper with MSVC and stages the files under `target\release\Translator`. Only the build requires these inputs.

```powershell
.\setup\translator\Build.ps1 -SourceZip .\llama.cpp-b13368.zip -CpuZip .\llama-b13368-bin-win-cpu-x64.zip
cargo test --locked --release --offline -- --test-threads=2
cargo test --locked --release --offline --bin SnapInk -- --ignored --test-threads=1 offline::tests model_dashboard
cargo build --locked --release --offline
```

For the optional model tests, first place Hy-MT2-1.8B-Q4_K_M.gguf under target\release\Translator\Language Packs. The MSI always excludes it. The model tests use synthetic text and generated cards. They read the translated pixels back, check that the original remains intact, exercise the language picker and test cancellation. They do not use the live clipboard.

### Build and check the Windows installer

Use Windows PowerShell with WiX Toolset 3 and its UI extension. Run the Rust tests and release build above first. From the repository root, set `-Wix` to the directory containing `candle.exe` and `light.exe` if WiX did not set the WIX environment variable.

```powershell
.\setup\msi\Build.ps1 -Wix "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin"
.\setup\msi\Test-Plan.ps1
```

The output is `target\msi\SnapInk-v0.9.9-Setup-x64.msi`. Run `setup\msi\Test-Upgrade.ps1` to test installer sequencing, exit handling and file replacement with hidden test processes in temporary folders. The plan checks use Windows Installer without installing files. Run them on a clean Windows 11 x64 account to check the per-user path, both desktop shortcut choices, simulated Windows 10 rejection and downgrade protection. Use `-OfflineLink` only when Windows Installer validation is unavailable. It skips WiX validation. Rebuilt packages can have different hashes.

For a new release, update the Cargo and MSI versions, generate a new ProductCode, keep the UpgradeCode stable and update the test package path. Verify installation, startup, upgrade and removal on a test account before publishing.
