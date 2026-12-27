# Suviy for iPad and iPhone

In development. It opens and creates plain texts in Files or iCloud Drive and writes them in the editor's own handwriting with the system keyboard. A finger scrolls the page and a pinch changes the size of the letters.

Texts save themselves shortly after the last letter, in their own encoding and line endings. If another device or program changes the file meanwhile, the version that would be lost becomes a copy in Suviy's folder in Files.

Under **Аа → Своя рука** letters are written one by one with Apple Pencil or a finger, up to six times each, and become a hand of the reader's own. The rest of the alphabet is filled by the plain hand meanwhile. The recordings (`pen.json`) and the face made from them lie in `hands/own-hand` beside the settings; the face is an ordinary one, see [the format](../../docs/handwriting-format.md).

Swift owns the screen, the gestures and the files. The editor (`crates/suviy-ios`, declared in `Suviy/suviy.h`) lays out the text and draws it on a Metal layer.

## Build

Needs Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and Rust with the iOS targets:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cd apps/ios
xcodegen
open Suviy.xcodeproj
```

The Xcode project is made from `project.yml` and is not kept in the repository. The build runs `build-rust.sh`, so the editor is always current. The simulator needs a Mac with Apple Silicon. To run on a device, choose your team under Signing.

The tests in `Tests` scroll, pinch and turn a text in the simulator.
