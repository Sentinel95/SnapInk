SnapInk 0.6.1 for Apple silicon
Target system: macOS 13 Ventura or newer, running natively on an Apple silicon Mac.

Drag SnapInk into Applications. Launch it there before turning on start at login.
The local build is ad hoc signed. It has no Apple Developer ID or notarization.

Capture
Press Control+Shift+4 to take a screenshot or Control+Shift+5 to copy recognized text.
On first use, allow SnapInk under System Settings > Privacy & Security > Screen Recording
(or Screen & System Audio Recording), then quit and reopen it. Recognition runs locally
using Apple Vision. Use Command+V to paste.

In Dashboard and the editor, Command+C copies the image even if OCR text
is selected. After a direct screenshot, repeated copies use the new image
until you interact with the editor again. Choose Copy text for OCR results.
When SnapInk is hidden, Command+C belongs to the foreground app.

Use Settings to change shortcuts or the preview and clipboard actions.
Free capture lets you drag a rectangle. Fixed region saves the selected rectangle
in screen points. Use Set area to change it. App window uses the system window picker.
Full screen captures the main display. A temporary PNG is removed after decoding.

Background use
Close the window to leave SnapInk in the menu bar. Capturing while hidden sends
images or OCR text to the clipboard and keeps the original in Dashboard.
Choose Open SnapInk from the menu bar to see recent captures. Quit SnapInk ends
the session and drops the history. Start at login is optional.

Editing
Choose Edit capture, then use Text to add and reposition labels. Press Esc to cancel
a drag, Command+Z to undo, and Command+Shift+Z to redo. Back to editor resumes an
unfinished edit. Command+S saves a PNG. Exported labels become part of the image.
Right-click a dashboard image for Open with. External viewers receive a temporary
copy of the original, including anything hidden by your edits. Save a redacted PNG
from the editor before sharing it.
