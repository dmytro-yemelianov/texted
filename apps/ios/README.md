# Suviy for iPad and iPhone

In development. It opens a plain text from Files or iCloud Drive and shows it in the editor's own handwriting. A finger scrolls the page and a pinch changes the size of the letters. It does not edit yet.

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
