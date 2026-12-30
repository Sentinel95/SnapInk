# SnapInk 0.10.6 for Apple silicon

The [Apple silicon workflow](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786) built and checked [this source](https://github.com/Sentinel95/SnapInk/commit/54cf7966ca1183249b28fdb2b9a7ad8512c9163a) on two versions of macOS. The public [DMG](https://github.com/Sentinel95/SnapInk/releases/download/v0.10.6/SnapInk-v0.10.6-macOS-arm64.dmg) comes from the macOS 15.8.3 job.

## What changed

Click the SnapInk menu bar icon to show the window. Click it again to hide it. Capture shortcuts keep working in the background. Right-click or Control-click the icon for **Settings**, capture commands and **Quit SnapInk**.

When you drag the title bar, SnapInk clears the previous hover position once so mouse movement can stop requesting unnecessary redraws. Hold **Option** and drag inside the editor to pan the image. Scroll during the drag to zoom from 25% to 1600%.

## What passed

| Apple silicon environment | Test results | Display coverage |
| --- | --- | --- |
| macOS 15.8.3 | [116 Rust tests passed on 15.8.3](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786/job/163265203277). Native AppKit and disk image checks passed. | 12 display modes reported by the runner and four simulated MacBook Neo presets |
| macOS 26.7.3 | [116 Rust tests passed on 26.7.3](https://github.com/Sentinel95/SnapInk/actions/runs/52747380786/job/163255422529). Native AppKit and disk image checks passed. | 12 display modes reported by the runner and four simulated MacBook Neo presets |

Each job ran 108 standard Rust tests, a separate macOS pasteboard test and seven offline translation checks. The app launched on both runners. Each job verified the arm64 architecture, macOS 13 deployment target and ad hoc signature, then mounted the DMG and compared the app executable and translation helper with their build outputs. The optional model stays outside the installer.

The native tests simulated three title-bar drags with 60 movement notifications each. Each drag cleared hover once. Live resize and a second window left hover alone. The tests also checked cleanup after shutdown, four show-and-hide cycles, secondary clicks, shortcut registration and capture while hidden. The right-click test checked menu routing with a test menu.

The editor tests exercised Option-drag, zooming out during a drag, annotation movement and PNG export. The MacBook Neo presets were 1024 × 640, 1204 × 753, 1408 × 881 and 1637 × 1024 points at 2×.

## Limits

The checks did not measure frame rates on a physical MacBook or exercise a real trackpad, screen recording permissions or a display handoff. See the [desktop checklist](https://github.com/Sentinel95/SnapInk/blob/v0.10.6/macos/Checks.md) for those steps. SnapInk targets Apple silicon on macOS 13 through 26. Versions 13 and 14 were not run. Intel Macs and macOS 27 or later remain unsupported.

## Download verification

SHA-256 for SnapInk-v0.10.6-macOS-arm64.dmg

```text
66017630ca2a50be0618b28e7d29b0e5a3d37675d5e92587a455855b16934110
```
