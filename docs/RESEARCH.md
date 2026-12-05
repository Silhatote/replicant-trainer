# How the cheats work

Notes from reverse engineering `NieR Replicant ver.1.22474487139.exe` (Steam, image size
`0x5339000`). Offsets are RVAs from the module base; the trainer finds every place by signature
(`src/game/sigs.rs`), so they are only here for orientation.

The executable keeps its RTTI, so class names (`StateActionFishing@snow`,
`ActorFishingRod@snow`, `CFishingMan`, `BattleFishLifeWidget`) and the sound cue names
(`Fishing_Bitten_Faint_1`, `Fishing_Bitten_S`, `Fishing_Just_Pull_L`, `Fishing_Up_Failure`…) are
good starting points.

## Fishing

A global fishing manager (`0x4345B00`) is updated every frame by `0x3A59E0` while its byte at
`+0x50` is set. It starts with a table of ten state handlers (`+0x00..+0x48`); the state is the
dword at `+0xB4`, `+0xB8` is "the state was just entered" and `+0xBC` the time spent in it
(float, seconds).

| State | Handler | What happens |
| --- | --- | --- |
| 0 | `0x3A6A40` | the cast; → 1 |
| 1 | `0x3A7360` | the float settles; pressing or moving the stick reels in (→ 4, empty), else after `+0xC0` seconds → 2 |
| 2 | `0x3A6600` | three nibbles (below); → 3 on a hooked bite, → 4 otherwise |
| 3 | `0x3A5B60` | the struggle; → 4 with `+0x52` = landed or not |
| 4 | `0x3A62B0` | reeling in: → 5 if `+0x52`, else → 6 (`Fishing_Up_Failure`) |
| 5, 7, 8 | `0x3A5EE0`, `0x3A6EA0`, `0x3A6E20` | the fish comes out of the water (`Fishing_Up_SS/S/L`); 7 shows the results box and waits for it to close; 8 adds the fish to the inventory |
| 6 | `0x3A6810` | the hook comes back empty (`Fishing_Land_Water`) |
| 9 | `0x3A6520` | done |

### Nibbles and the bite (state 2)

The bytes at `+0x89..+0x8B` are the types of the three nibbles of this cast and `+0xC4` the
current one. Type 1 and 2 are the faint nibbles (`Fishing_Bitten_Faint_1/2`), type 3 is the real
bite (`Fishing_Bitten_SS/S/L`). Each nibble resets the state timer and lasts `+0xC0` seconds
(`0x3A8DF0` picks it).

Every frame the handler checks for a pull: the button `0x2000011` through
`isPressed(input, id, 1, -1)` (`0x3D44B0`), or the stick tilted past a threshold. On a pull:

- current nibble is type 3 and the timer is still under **0.7 s** → `+0x51` = 1, the hit cue,
  state 3;
- anything else (a faint nibble, or too late) → `+0x188` = 1, state 4: the line comes back
  empty.

When the three nibbles pass without a pull, the fish leaves (state 4, empty).

**Auto-fish, part 1:** the hook replaces the `mov r9d,-1; lea rcx,[input]` before that button
check (`0x3A66CF`, 13 bytes). When the current nibble is type 3 it jumps straight to the "the
player pulled" path (`0x3A673E`), on the first frame of the bite; otherwise it runs the original
check. Faint nibbles are never pulled.

### The struggle (state 3)

On entry the manager's fish controller (`+0xE8`) is started with the fish data at `+0x60`
(`0x3A3680`): `+0x10` is a time limit (counting down), the fish's angle and the player's pull
are compared by `0x3A3460` to rumble `Fishing_Just_Pull` / `Fishing_Near_Pull` /
`Fishing_Wrong_Pull`. Each frame:

- `fishIsWornOut` (`0x3A35D0`: the fish's life is 0 and time is left) → `+0x52` = 1 (landed),
  state 4;
- out of time (`0x3A35B0`) → state 4 without `+0x52`;
- pressing button `0x2000007` gambles: a random roll against the remaining life ratio
  (`0x3A35F0`) lands it or loses it.

**Auto-fish, part 2:** the hook replaces `mov rcx,rdi; call fishIsWornOut` (`0x3A5E27`, 8 bytes).
While the trainer's flag is 1 it answers "worn out" without calling, so the fish is landed on the
first frame of the struggle (the state's entry code has already run by then). With the flag at 0
the original call runs and the player fights the fish.

### The results box (state 7)

State 7 compares the fish's size (`+0x7C`) and weight (`+0x84`) with the records of its kind,
shows the "Fishing Results" box through `ShowMessage(messageBox, id, ...)` (`0x45F640`), with a
"New Record!" page when one is beaten (message ids `0x9E2..0x9EB`), and stays in state 7 while
`isOpen(messageBox)` (`0xCA1C0`: its first dword is not 0) holds; then → 8. The message box is
a global (`0x4B24AA0`) shared by the whole game. Its state picks a handler from a table of six:
3 opening, **5 waiting for the confirm button**, 4 closing (→ 2, the next page, or → 0).

`CloseMessage(messageBox, immediately)` (`0x45FBC0`) with `immediately` = 0 is what the confirm
button does: it plays the confirm sound and moves the box to state 4, so the next page opens or
the box closes.

**Auto-fish, part 3:** while a session is in states 5–9 and the box waits in state 5 for 1.5 s,
the trainer calls `CloseMessage(messageBox, 0)` (once per page).

### Casting again

The bait menu calls `UseItem(itemManager, itemId)` (`0x3B6FB0`, item manager `0x435B560`). For a
bait (item category `0x1000`) it calls the player's action `0x6CF970(player, id, 13)`, whose
case 13 asks `0x6BB590(player)` for the fishing spot the player stands in (a volume id
`0x2AF8..0x2B5B`, or -1) and starts the cast; only if that succeeds is the bait taken from the
bag (`0x3B6DB0`). So using bait away from the water, or while the game won't let the player act,
fails and costs nothing. The end of a session (`0x3A85A0`) gives the bait back when no fish was
ever hooked, and always gives bait `0x67` back: that one is never used up.

Item counts are one byte per item id in the inventory (`0x4374A20`), at `+0xC0 + id`, or at
`+0xE44 + id` while `+0xE30` is 1 and a global flag is 0 (`getItemCount`, `0x3BBDA0`).

**Auto-fish, part 4:** game functions crash when called from another thread, so the trainer
hooks the frame update at the `cmp byte [fishActive],0` right before it calls the fishing
manager (`0x70CB25`, 7 bytes; no volatile register is live there). The hook reads a one-slot
mailbox (pending, function, two arguments, result), makes the call on the game thread and runs
the original compare. The trainer records the bait (`+0x54`) while a session runs; 0.8 s after
it ends it posts `UseItem(itemManager, bait)`, retrying every 1.5 s for up to 30 s, until the
bait count reaches 0.

A big fish pulls the player a few steps back while it is landed, out of the spot's volume, so
the game would refuse the next cast. State 5 picks the landing by the fish's size class
(`+0x150`: 0 small, 1 big, 2 tiny): `cmp dword [rdi+0x150],1; ...; jne` (`0x3A5F34`) plays motion
8 of the manager's player-motion table (`+0x1FC4`, motion 378) for a big fish and motion 7 (374)
otherwise, through `0x3A9930(manager, index, speed, ...)`; `0x3A9AD0` does the same for the rod
(`+0x1FE8`). Motion 378 carries root motion that walks the player back. Auto-fish turns that
`jne` into `jmp`, so big fish land with the small motion: measured, the player moves 0.12 units
instead of several. As a fallback, a second hook replaces the
`call spotAt(player)` of case 13 (`0x6CFC91`, 5 bytes): while the mailbox's spot slot is set it
answers with that spot; otherwise it calls `spotAt` and remembers the answer. The trainer sets
the slot to the last spot only if the player is within 1 unit of where they stood when the
session ended (position: `+0x9C/+0xAC/+0xBC` of the player, found as `[game+0x10B0]`, with the
game object from `getGame` `0x86870`, called once on the game thread), and the frame hook puts
it back to -1 after every call. A player who walks away is never cast for.

### Reporting

The trainer reads the manager's state a few times a second: a cast (states 0–3) followed by 5,
7 or 8 is a catch, followed by 6 an empty line. The manager is found through its update: the
frame update calls a few managers as `cmp byte [active],0; je; movaps xmm1,xmm6;
lea rcx,[manager]; call update`, and the one whose call goes to the fishing update is it.
