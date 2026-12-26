# SnapInk desktop checks for macOS

Run these on an Apple silicon Mac after the automated checks pass. Use a test screenshot with no personal information. Save any clipboard contents you need first.

1. Launch the app from Applications. Check its icon in the menu bar. In Settings, confirm free capture and OCR direct copy. Press Control+Shift+4. Allow screen recording if prompted and reopen SnapInk. Cancel one selection with Escape and confirm history stays unchanged.
2. Capture a rectangle around a text sample, then a window, then the main display. Check that SnapInk itself is hidden during capture. Set a fixed region and take two shots. Compare their bounds. Repeat on an external display if available.
3. With a large text sample reading "Offline capture 4827", press Control+Shift+5 and paste into TextEdit with Command+V. Verify plain text and the number. Select the OCR preview option and check the result in the editor.
4. Add two text labels, move them, cancel one drag with Escape and test undo and redo. Crop the image. Return to Dashboard, select another thumbnail, then click Back to editor. Verify labels, zoom and history. Save a PNG and compare the exported image with the editor.
5. Control-click a thumbnail or use a two-finger click. Open the original in the default viewer, then choose Preview from Open with. Check that the edit is still intact.
6. Close the main window, switch to TextEdit and take two screenshots. The editor should stay hidden. Verify that the latest image pastes and that the menu bar opens both originals in Dashboard. Repeat with OCR while hidden.
7. Assign two distinct shortcuts. Reject a duplicate and confirm the old shortcut remains active. Change capture mode from the menu bar without opening the editor.
8. If desired, enable start at login. Sign out and back in. Confirm the menu bar icon appears with no editor window. Disable start at login afterward and quit from the menu. Confirm shortcuts are released.
