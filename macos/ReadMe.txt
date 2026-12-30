SnapInk 0.10.6 for Apple silicon

Compatibility
SnapInk 0.10.6 supports macOS 13 Ventura through macOS 26 Tahoe on Apple silicon.
Intel Macs are unsupported. macOS 26 is the highest verified major version.
Versions 13 and 14 are targeted but untested.

macOS 27 and later are outside the supported range. On a hosted Mac running
27.0.1, Apple Vision failed to read text. This can affect Capture + OCR and
image translation. We have not confirmed the issue on physical Macs.

Drag SnapInk into Applications. Launch it there before turning on start at login.
The local build is ad hoc signed. It has no Apple Developer ID or notarization.

Capture
Press Control+Shift+4 to take a screenshot or Control+Shift+5 to copy recognized text.
On first use, allow SnapInk under System Settings > Privacy & Security > Screen Recording
(or Screen & System Audio Recording), then quit and reopen it. Recognition runs locally
using Apple Vision. Use Command+V to paste.

Select text in Extracted text and press Command+C to copy the selection.
Copy text copies the whole field. With no text selected, Command+C copies the
image. After a direct capture it copies the latest screenshot until you interact
with the editor. While hidden, SnapInk leaves Command+C to the foreground app.

In Settings or the menu bar, choose OCR language. Auto uses Apple Vision.
Recognition works without a translation pack. The OCR shortcut copies the
original words. It never translates them.

Translation and zoom
In Dashboard, choose Translate to English for a basic Chinese dictionary preview.
Use Languages to select a source and a target. Multilingual translation and
translation of extracted text in the editor require the optional Hy-MT2 pack.
Download Hy-MT2-1.8B-Q4_K_M.gguf once from
https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF/tree/main
Keep the original filename in a local folder outside SnapInk.app. Choose
Dashboard > Languages > Select pack. SnapInk remembers the path and reads the
model in place. If you move the file, select it again. Processing stays local.

Use + and - or scroll to zoom, drag to pan, and choose Fit to reset. Switch
between Original and English or the selected translation. Copy image and
Save image use the whole displayed version at full resolution. The original
capture stays available. Verify translations before relying on them.

Use Settings to change shortcuts or the preview and clipboard actions.
Free capture lets you drag a rectangle. Fixed region saves the selected rectangle
in screen points. Use Set area to change it. App window uses the system window picker.
Full screen captures the main display. A temporary PNG is removed after decoding.

Background use
Click the menu bar icon to show SnapInk. Click again to hide it and keep the
shortcuts active. Right-click or Control-click for capture, Settings and Quit.
Closing the window also leaves SnapInk running. Capturing while hidden sends
images or OCR text to the clipboard and keeps the original in Dashboard.
Choose Open SnapInk from the menu bar to see recent captures. Quit SnapInk ends
the session and drops the history. Start at login is optional.

Editing
Press T in Edit capture to add a label. Double-click existing text to change it,
or select it and press Return. Press V to move text, pen marks, arrows and shapes.
Drag anywhere in the selection box. Esc cancels the drag or clears the selection.
Delete removes the selected annotation. In a text field it deletes text instead.
Command+Z undoes and Command+Shift+Z redoes a change. Back to editor resumes
your edit. The bottom bar has OCR, Copy and Save PNG. Command+S saves a PNG.
Exported annotations become part of the image.
Right-click a dashboard image for Open with. External viewers receive a temporary
copy of the original, including anything hidden by your edits. Save a redacted PNG
from the editor before sharing it.

Set area saves the rectangle and immediately captures it. With the window
open, your Screenshot preference selects clipboard or preview. Escape cancels.
In Edit capture, Option-drag to pan and scroll to zoom between 25% and 1600%
of the fitted view, even during a drag. Fit resets the view.

The menu bar shows the installed version. In its Settings submenu, Check for
updates queries GitHub for a stable Apple silicon DMG. Notify me of updates
is optional and checks at launch and every 15 minutes. Downloads are manual.
A down arrow in the menu bar indicates an available update. Choose Check for
updates to view its release page.
No screenshots, recognized text or translations are sent in these checks.
