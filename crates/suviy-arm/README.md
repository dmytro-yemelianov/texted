# An arm that writes

Strokes in, a movement out: where each bone is, which muscles pull, how high the pen is and how hard it presses, five hundred times a second. No dependencies.

```rust
let motion = suviy_arm::write(&Writer { pace: 1.4, ..Writer::default() }, &strokes);  // millimetres
motion.strokes;            // what the pen left where it touched, with its own times
motion.zone(frame.wrist);  // what the pen reaches while the hand stays
```

| Part | Moves | Muscles |
|---|---|---|
| shoulder and elbow | the wrist along the line, and to the next one | on, back |
| wrist | the hand around its heel, 9° to a side | to either side |
| three fingers | the pen out and in, 11 mm each way | extensors, flexors |
| three fingers | the pen down to the paper and up | press, lift |

Each is a mass between two muscles and follows its aim only as fast as they can. So nobody draws hurried letters: at twice the pace they become round, then flat, for the fingers are late. The heel of the hand lies still while the pen is in its zone, is dragged when it leaves it, and is lifted for a new line.

| `Writer` | |
|---|---|
| `hold` | `Right`, `Left`, `LeftSide`, `LeftHook` |
| `pace` | 1 is ordinary, 2 twice as fast |
| `press` | in newtons |
| `skill` | how well the slowness of the muscles is made up for |
| `tremor` | from a steady hand, 0, to a shaking one, 1 |
| `tone` | how far the muscles are tensed against each other; tense ones are quicker |

See it with `hand` of `suviy-hand-tool`:

```sh
hand write cursive "Мамо, я пишу рукою!" arm.html --width 90
hand write cursive "Мамо, я пишу рукою!" arm.html --width 90 --pace 2.2 --skill 0.3 --side left_hook
```

## Limits

- The numbers are chosen to look right. They are not measured on people.
- The arm is seen from above. Fingers have one reach between them, not a joint each; the page draws their bones to fit. Forearm rotation and the tilt of the pen are missing.
- Muscles do not tire, and the hand slides without friction.
- `suviy-ink` and live forms do not use it yet: they have a simpler hand of their own.
