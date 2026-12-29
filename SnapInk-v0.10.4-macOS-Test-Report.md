# SnapInk 0.10.4 for Apple silicon

Test report · 30 December 2026 · [Source at 6b43588](https://github.com/Sentinel95/SnapInk/commit/6b435889a87b6baf737de93872684d64e50ba47a)

## What changed

- **Set area** and **Settings → Capture mode → Set fixed region** now capture the selection immediately. Previously the selection handler saved the rectangle and returned before taking the screenshot. Both commands now save the rectangle, dismiss the overlay and request one screenshot. With the window open, Screenshot controls clipboard versus preview. When hidden, SnapInk copies the image and keeps the original in Dashboard without opening the editor. Escape leaves the prior area intact.
- **Option + drag** pans the editor. Scrolling during the drag zooms around the pointer from 25% to 1600% of the fitted view. Fit recenters the image. The export keeps its original resolution.
- **Version and updates.** The mounted volume and menu bar show the version. The menu bar’s Settings submenu checks GitHub for a stable Apple silicon DMG on request. Optional notifications check at launch and every 15 minutes. A download arrow signals an update without opening the dashboard. Installation stays manual. OCR and translation remain local.

## Verification

| Environment | Result |
| --- | --- |
| [Apple silicon, macOS 15.8.3](https://github.com/Sentinel95/SnapInk/actions/runs/52591206609/job/162742448951) | 108 standard Rust tests, one system pasteboard test and seven offline model tests passed. Native AppKit checks, launch, signing and mounted-image verification passed. This job produced the attached DMG. |
| [Apple silicon, macOS 26.7.3](https://github.com/Sentinel95/SnapInk/actions/runs/52591206609/job/162746973686) | All 116 Rust tests, native AppKit checks, launch and mounted-image verification passed. |
| [Intel fallback, macOS 15](https://github.com/Sentinel95/SnapInk/actions/runs/52591467953/job/162733855589) | Unsupported test host. One of 116 Rust checks failed. OCR read back “like to drink coffee” instead of “I like to drink coffee” from a translated image. Packaging stopped. Both Apple silicon jobs passed that exact test. The Intel discrepancy remains unresolved and no Intel binary is distributed. |
| macOS 13 and 14 | Deployment target starts at 13. Neither version was run here. |
| macOS 27 and later | Outside the supported range. [Earlier Vision failure](https://github.com/Sentinel95/SnapInk/actions/runs/52367149550/job/161982789659) on a hosted 27.0.1 system. |

The editor tests include reversing zoom during a drag, quarter-size drawing and undo, restoring Fit, and moving text and other annotations. Layout tests simulated 73 display configurations at three window sizes in two views. Four MacBook Neo presets were tested at 2× (1024 × 640, 1204 × 753, 1408 × 881 and 1637 × 1024 points). A simulated display cannot establish how a physical trackpad feels.

The AppKit tests sent drag, clipping, cancellation and stale release events to local responders. They intercepted the final screenshot command and checked the requested bounds and call count. Rust tested the delivery of synthetic Retina pixels, history, preview and clipboard routing. The separate pasteboard test used real macOS clipboard APIs for selected text. Live screen recording, permissions, physical gestures and notifications against a newly published release still require a personal Mac. See the [desktop checklist](https://github.com/Sentinel95/SnapInk/blob/v0.10.4/macos/Checks.md).

## Package

`SnapInk-v0.10.4-macOS-arm64.dmg` · 9,579,196 bytes · [Download DMG](https://github.com/Sentinel95/SnapInk/releases/download/v0.10.4/SnapInk-v0.10.4-macOS-arm64.dmg).

SHA-256 of the DMG

```text
a43c837c8567dd114828e5dc0ddf5f90c814a14d4c55e353f369f0743f97be85
```

The image is ad hoc signed, without Apple Developer ID signing or notarization. Its helper executable is bundled. The optional Hy-MT2 translation model stays separate. The mounted app and helper were compared with the original binaries.
