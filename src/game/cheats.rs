//! Installing and removing each cheat in the running game.
//!
//! Every cheat keeps the original bytes it overwrote and the memory it allocated, so it can be
//! removed cleanly (and is, when it's turned off or the trainer closes).

use std::time::Duration;

use super::asm::{jmp_patch, Asm, Target};
use super::process::Process;
use super::sigs::Sigs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CheatId {
    AutoFish,
}

/// How many modules there are.
pub const COUNT: usize = 1;

impl CheatId {
    pub const ALL: [CheatId; COUNT] = [CheatId::AutoFish];
}

struct Patch {
    addr: u64,
    original: Vec<u8>,
}

/// A cheat that is in the game right now.
pub struct Installed {
    patches: Vec<Patch>,
    allocs: Vec<u64>,
    /// Addresses the trainer keeps writing to while the cheat is on.
    pub vars: Vars,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vars {
    /// Auto-fish: land the fish without the struggle (byte, 0 or 1).
    pub fish_land: Option<u64>,
    /// Auto-fish: the mailbox of the per-frame hook (see [`mailbox`]).
    pub mailbox: Option<u64>,
}

/// A one-slot mailbox the per-frame hook reads on the game thread: when `PENDING` is 1 it
/// clears it, calls `FN(ARG1, ARG2)` and stores what it returned in `RESULT`. Game functions
/// must run on the game thread (calling them from another thread crashes the game).
pub mod mailbox {
    pub const PENDING: u64 = 0x00;
    pub const FN: u64 = 0x08;
    pub const ARG1: u64 = 0x10;
    pub const ARG2: u64 = 0x18;
    pub const RESULT: u64 = 0x20;
    /// The fishing spot the cast uses during this call, instead of the one the player stands
    /// in (i32; -1 = none). Put back to -1 after every call.
    pub const SPOT: u64 = 0x28;
    /// The last fishing spot a cast found the player in (i32; -1 = none yet).
    pub const LAST_SPOT: u64 = 0x2C;
}

impl Installed {
    fn new() -> Self {
        Self {
            patches: Vec::new(),
            allocs: Vec::new(),
            vars: Vars::default(),
        }
    }

    /// Overwrites code, remembering what was there.
    fn patch(&mut self, p: &Process, addr: u64, bytes: &[u8]) -> Result<(), String> {
        let original = p
            .read_vec(addr, bytes.len())
            .ok_or("could not read the game's code")?;
        if !p.write(addr, bytes) {
            return Err("could not write to the game's code".into());
        }
        self.patches.push(Patch { addr, original });
        Ok(())
    }

    /// Puts every original byte back, then frees the allocations once no thread can still be
    /// running inside them.
    pub fn remove(self, p: &Process) {
        for patch in self.patches.iter().rev() {
            p.write(patch.addr, &patch.original);
        }
        if !self.allocs.is_empty() {
            std::thread::sleep(Duration::from_millis(150));
            for a in &self.allocs {
                p.free(*a);
            }
        }
    }

    /// Undoes a half-installed cheat after an error.
    fn fail(self, p: &Process, e: impl Into<String>) -> Result<Installed, String> {
        self.remove(p);
        Err(e.into())
    }
}

pub fn install(id: CheatId, p: &Process, s: &Sigs, values: &Values) -> Result<Installed, String> {
    match id {
        CheatId::AutoFish => auto_fish(p, s, values.fish_land),
    }
}

/// The live values the cheats use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    /// Auto-fish: skip the struggle once the fish is hooked.
    pub fish_land: bool,
    /// Auto-fish: close the results box and cast the same bait again until it runs out.
    pub fish_recast: bool,
}

fn missing() -> String {
    "this game version is not supported (signature not found)".into()
}

/// Two hooks in the fishing manager (see `docs/RESEARCH.md`):
/// - in the nibble state, when the current nibble is the real bite (type 3), it takes the
///   "the player pulled" path at once, so the fish is hooked inside its 0.7 s window; on the
///   faint nibbles before it the player's input is ignored (pulling on those loses the fish);
/// - in the struggle state, while `[land]` is 1, "is the fish worn out?" answers yes, so the
///   fish is landed on the first frame of the struggle.
fn auto_fish(p: &Process, s: &Sigs, land: bool) -> Result<Installed, String> {
    let (Some(bite), Some(back), Some(pull), Some(input), Some(fight), Some(worn_out)) = (
        s.fish_bite,
        s.fish_bite_back,
        s.fish_pull,
        s.input,
        s.fish_fight,
        s.fish_worn_out,
    ) else {
        return Err(missing());
    };
    let mut c = Installed::new();
    let Some(mem) = p.alloc_near(bite, 0x1000) else {
        return Err("could not allocate memory in the game".into());
    };
    c.allocs.push(mem);
    let flag = mem;
    p.write(flag, &[land as u8]);
    c.vars.fish_land = Some(flag);

    // Bite hook (rbx = the fishing manager).
    let bite_hook = mem + 0x10;
    let mut a = Asm::new(bite_hook);
    a.bytes(&[0x0F, 0xB6, 0x83, 0xC4, 0x00, 0x00, 0x00]); //       movzx eax,byte [rbx+C4] (nibble)
    a.bytes(&[0x0F, 0xB6, 0x84, 0x18, 0x89, 0x00, 0x00, 0x00]); // movzx eax,byte [rax+rbx+89] (type)
    a.bytes(&[0x3C, 0x03]); //                                    cmp al,3 (the real bite)
    a.bytes(&[0x0F, 0x84]).rel32(Target::Abs(pull), 0); //        je pulled
    match s.fish_no_pull {
        // A faint nibble: nobody pulled, whatever the player presses or clicks.
        Some(no_pull) => {
            a.bytes(&[0xE9]).rel32(Target::Abs(no_pull), 0); //      jmp noPull
        }
        None => {
            a.bytes(&[0x41, 0xB9, 0xFF, 0xFF, 0xFF, 0xFF]); //        mov r9d,-1
            a.bytes(&[0x48, 0x8D, 0x0D]).rel32(Target::Abs(input), 0); // lea rcx,[input]
            a.bytes(&[0xE9]).rel32(Target::Abs(back), 0); //          jmp back
        }
    }
    let bite_code = match a.finish() {
        Ok(code) => code,
        Err(e) => return c.fail(p, e),
    };

    // Struggle hook (rdi = the fish controller, the call's argument).
    let fight_hook = mem + 0x60;
    let mut a = Asm::new(fight_hook);
    a.bytes(&[0x80, 0x3D]).rel32(Target::Abs(flag), 1).bytes(&[0x00]); // cmp byte [land],0
    a.bytes(&[0x74]).rel8("orig"); //                                    je orig
    a.bytes(&[0xB0, 0x01]); //                                           mov al,1
    a.bytes(&[0xE9]).rel32(Target::Abs(fight + 8), 0); //                jmp back
    a.label("orig");
    a.bytes(&[0x48, 0x8B, 0xCF]); //                                     mov rcx,rdi
    a.bytes(&[0xE8]).rel32(Target::Abs(worn_out), 0); //                 call fishIsWornOut
    a.bytes(&[0xE9]).rel32(Target::Abs(fight + 8), 0); //                jmp back
    let fight_code = match a.finish() {
        Ok(code) => code,
        Err(e) => return c.fail(p, e),
    };

    if !p.write(bite_hook, &bite_code) || !p.write(fight_hook, &fight_code) {
        return c.fail(p, "could not write the hooks");
    }
    let jumps = (|| -> Result<_, String> {
        Ok((jmp_patch(bite, bite_hook, 13)?, jmp_patch(fight, fight_hook, 8)?))
    })();
    let (j1, j2) = match jumps {
        Ok(j) => j,
        Err(e) => return c.fail(p, e),
    };
    for (site, bytes) in [(bite, &j1), (fight, &j2)] {
        if let Err(e) = c.patch(p, site, bytes) {
            return c.fail(p, e);
        }
    }

    // While the float settles, the game reels the line in (empty) on the pull button, the
    // stick or a left click, and it sees clicks even in the background: skip those checks so
    // clicking around in other windows doesn't lose the cast.
    if let (Some(settle), Some(timer)) = (s.settle_input, s.settle_timer) {
        let skip = match jmp_patch(settle, timer, 5) {
            Ok(j) => j,
            Err(e) => return c.fail(p, e),
        };
        if let Err(e) = c.patch(p, settle, &skip) {
            return c.fail(p, e);
        }
    }

    // A big fish (a shark) lands with the player walking a few steps back, away from the
    // water and out of the fishing spot: land it with the small motion, where they stay put.
    if let Some(landing) = s.big_landing {
        if let Err(e) = c.patch(p, landing, &[0xEB]) {
            return c.fail(p, e);
        }
    }

    // Recasting and closing the results box call game functions; without the per-frame hook
    // the module still hooks and lands the fish.
    if let Some(frame) = s.frame_hook {
        if let Err(e) = frame_mailbox(p, &mut c, s, frame) {
            return c.fail(p, e);
        }
    }
    Ok(c)
}

/// The per-frame hook: it replaces `cmp byte [fishActive],0` (7 bytes) in the frame update,
/// where no volatile register is live, so it only has to align the stack around the call.
///
/// With it goes a hook on the fishing case of the player's item action, where it asks which
/// fishing spot the player stands in: if the player was moved out of the spot anyway (the big
/// landing patch is missing, say), the game would refuse the next cast. While the mailbox's `SPOT` is set the hook
/// answers with it; otherwise it asks the game and remembers the answer in `LAST_SPOT`.
fn frame_mailbox(p: &Process, c: &mut Installed, s: &Sigs, frame: u64) -> Result<(), String> {
    let original = p.read_vec(frame, 7).ok_or("could not read the game's code")?;
    if original[..2] != [0x80, 0x3D] || original[6] != 0 {
        return Err("unexpected code at the frame hook".into());
    }
    let active = (frame + 7).wrapping_add_signed(i32::from_le_bytes(original[2..6].try_into().unwrap()) as i64);
    let mem = p
        .alloc_near(frame, 0x1000)
        .ok_or("could not allocate memory in the game")?;
    c.allocs.push(mem);
    let at = |off: u64| Target::Abs(mem + off);

    let hook = mem + 0x40;
    let mut a = Asm::new(hook);
    a.bytes(&[0x83, 0x3D]).rel32(at(mailbox::PENDING), 1).bytes(&[0x01]); //  cmp dword [pending],1
    a.bytes(&[0x75]).rel8("skip"); //                                          jne skip
    a.bytes(&[0xC7, 0x05]).rel32(at(mailbox::PENDING), 4).bytes(&[0; 4]); //  mov dword [pending],0
    a.bytes(&[0x55, 0x48, 0x89, 0xE5]); //                                     push rbp; mov rbp,rsp
    a.bytes(&[0x48, 0x83, 0xE4, 0xF0, 0x48, 0x83, 0xEC, 0x20]); //             and rsp,-16; sub rsp,20
    a.bytes(&[0x48, 0x8B, 0x0D]).rel32(at(mailbox::ARG1), 0); //               mov rcx,[arg1]
    a.bytes(&[0x48, 0x8B, 0x15]).rel32(at(mailbox::ARG2), 0); //               mov rdx,[arg2]
    a.bytes(&[0xFF, 0x15]).rel32(at(mailbox::FN), 0); //                       call [fn]
    a.bytes(&[0x48, 0x89, 0x05]).rel32(at(mailbox::RESULT), 0); //             mov [result],rax
    a.bytes(&[0xC7, 0x05]).rel32(at(mailbox::SPOT), 4).bytes(&[0xFF; 4]); //   mov dword [spot],-1
    a.bytes(&[0x48, 0x89, 0xEC, 0x5D]); //                                     mov rsp,rbp; pop rbp
    a.label("skip");
    a.bytes(&[0x80, 0x3D]).rel32(Target::Abs(active), 1).bytes(&[0x00]); //   cmp byte [active],0
    a.bytes(&[0xE9]).rel32(Target::Abs(frame + 7), 0); //                      jmp back
    let code = a.finish()?;
    if !p.write(mem + mailbox::SPOT, &[0xFF; 8]) || !p.write(hook, &code) {
        return Err("could not write the hooks".into());
    }

    // The spot hook (optional: without it a recast only works where the player stands).
    let spot_hook = mem + 0x100;
    let spot_code = match (s.spot_lookup_site, s.spot_lookup) {
        (Some(site), Some(lookup)) => {
            let mut a = Asm::new(spot_hook);
            a.bytes(&[0x8B, 0x05]).rel32(at(mailbox::SPOT), 0); //            mov eax,[spot]
            a.bytes(&[0x83, 0xF8, 0xFF]); //                                  cmp eax,-1
            a.bytes(&[0x0F, 0x85]).rel32(Target::Abs(site + 5), 0); //       jne back
            a.bytes(&[0xE8]).rel32(Target::Abs(lookup), 0); //               call spotAt
            a.bytes(&[0x89, 0x05]).rel32(at(mailbox::LAST_SPOT), 0); //      mov [last],eax
            a.bytes(&[0xE9]).rel32(Target::Abs(site + 5), 0); //            jmp back
            Some((site, a.finish()?))
        }
        _ => None,
    };
    if let Some((site, code)) = &spot_code {
        if !p.write(spot_hook, code) {
            return Err("could not write the hooks".into());
        }
        c.patch(p, *site, &jmp_patch(*site, spot_hook, 5)?)?;
    }
    c.patch(p, frame, &jmp_patch(frame, hook, 7)?)?;
    c.vars.mailbox = Some(mem);
    Ok(())
}
