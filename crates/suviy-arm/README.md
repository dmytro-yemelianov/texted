# An arm that writes

Strokes in, a movement in space out: the angle of each joint, which muscles pull, how high the pen is, how steep it stands and how hard it presses, five hundred times a second. No dependencies.

```rust
let motion = suviy_arm::write(&Writer { pace: 1.4, ..Writer::default() }, &strokes);  // millimetres
motion.strokes;                      // where the pen touched: points, force, speed, slant and time
let frame = &motion.frames[600];
frame.steep();                       // the pen over the page, in radians
let bones = motion.pose(frame);      // where every bone is
motion.zone(frame);                  // what the pen reaches while the hand stays
```

| Joints | Move |
|---|---|
| shoulder 3, elbow 1 | the wrist along the line, and to the next one |
| forearm 1 | the palm down and up |
| wrist 2 | the hand to its back and to its side |
| thumb, index, middle finger, 3 each | the pen in and out, down and up |

The pen is a stiff rod. It touches the pads of three fingers and lies on the hand behind them; its tip is where the joints bring it, not where the letter is. Each joint is a mass between two muscles and follows its aim only as fast as they can. So nobody draws hurried letters: at twice the pace they become round, then flat, for the fingers are late.

The heel of the hand lies still while the pen is in its zone, is dragged when it leaves it, and is lifted for a new line. The zone is what the pen reaches before a joint of the wrist or of a finger is strained, 22 mm back and 17 mm on for a right hand.

A left hand is worked out as the mirror image of a right one.

| `Writer` | |
|---|---|
| `hold` | `Right`, `Left`, `LeftSide`, `LeftHook` |
| `pace` | 1 is ordinary, 2 twice as fast |
| `press` | in newtons |
| `uneven` | how much the pressure wavers over words and letters |
| `skill` | how well the slowness of the muscles is made up for |
| `tremor` | from a steady hand, 0, to a shaking one, 1 |
| `tone` | how far the muscles are tensed against each other; tense ones are quicker |

See it with `hand` of `suviy-hand-tool`:

```sh
hand write cursive "Мамо, я пишу рукою!" arm.html --width 90
hand write cursive "Мамо, я пишу рукою!" arm.html --width 90 --pace 2.2 --skill 0.3 --side left_hook
```

`Live::on_paper` of [suviy-live](../suviy-live/README.md) gives these strokes to [suviy-ink](../suviy-ink/README.md).

## Limits

- The numbers are chosen to look right. They are not measured on people.
- Pulls are what moves a joint by itself. Weight, and how one bone's movement pulls at the next, are left out.
- The far joint of a finger bends with the one before it. The shoulder stays where it is. Ring and little finger are only drawn.
- Muscles do not tire, and the hand slides without friction.
