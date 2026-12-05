//! Watches the fishing manager's state machine to report catches and escapes and, while the
//! auto-fish module is on, closes the results box and casts the same bait again.
//!
//! The manager (a global, see `sigs.rs`) runs one handler per state from a table at its
//! start; the state is the dword at `+0xB4`:
//! 0 cast, 1 the float settles, 2 nibbles, 3 the struggle, 4 reeling in,
//! 5 → 7 → 8 the fish is landed, 6 the line comes back empty, 9 done.
//! State 7 shows the "Fishing Results" box (and a "New Record!" page when one is set) and waits
//! for it to close before state 8 adds the fish to the bag.

use std::time::{Duration, Instant};

use super::cheats::mailbox;
use super::process::Process;
use super::sigs::Sigs;

const ACTIVE: u64 = 0x50;
const BAIT: u64 = 0x54;
const STATE: u64 = 0xB4;
/// The message box's state: 0 closed, 5 waiting for the confirm button.
const BOX_WAITING: u32 = 5;

/// The game gives this bait back when the session ends (`END_BAIT` in `sigs.rs`), so it is
/// never used up.
const KEPT_BAIT: u32 = 0x67;

/// How long the results box stays up before it's closed, so it can still be read.
const BOX_READ_TIME: Duration = Duration::from_millis(1500);
/// The first recast waits a moment after the session ends (the player is still putting the
/// rod away); a failed one (the game is paused, a menu is open) is retried this often...
const RECAST_DELAY: Duration = Duration::from_millis(800);
const RECAST_RETRY: Duration = Duration::from_millis(1500);
/// A recast still uses the last fishing spot if the player is this close to where they stood
/// when the session ended (a big fish pulls them out of the spot; walking away doesn't count).
const STILL_THERE: f32 = 1.0;
/// The player's position: the translation column of their matrix.
const PLAYER_POS: [u64; 3] = [0x9C, 0xAC, 0xBC];
/// ...until this long after the session ended. Using bait away from a fishing spot fails
/// without spending it, so a late try is harmless, but the player who walked away from the
/// water shouldn't find the line cast when they come back.
const RECAST_WINDOW: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub enum Event {
    Caught,
    Escaped,
    /// The same bait was cast again; `left` of it remain (`None`: a bait the game gives back).
    Recast { left: Option<u32> },
    /// The bait ran out, so there's nothing to cast again.
    OutOfBait,
    /// Casting again kept failing (the player left the fishing spot, or the game is paused).
    RecastStopped,
}

/// The addresses the assist needs (all from the signatures).
#[derive(Clone, Copy)]
struct Assist {
    message_box: u64,
    close_message: u64,
    use_item: u64,
    item_manager: u64,
    inventory: u64,
    inventory_alt_flag: u64,
    /// getGame and where the game object keeps the player.
    player: Option<(u64, u64)>,
}

/// The game object comes from a function call, made once on the game thread.
#[derive(Clone, Copy)]
enum GameObject {
    Unknown,
    Asked,
    Known(u64),
}

struct Recast {
    bait: u32,
    ended: Instant,
    /// Where the player stood when the session ended.
    at: Option<[f32; 3]>,
    next_try: Instant,
    tried: bool,
}

pub struct Monitor {
    manager: u64,
    assist: Option<Assist>,
    /// A line is out and its outcome hasn't been reported yet.
    armed: bool,
    was_active: bool,
    /// The bait of the session in progress.
    bait: Option<u32>,
    /// Since when the results box has been waiting.
    box_since: Option<Instant>,
    recast: Option<Recast>,
    game: GameObject,
}

impl Monitor {
    pub fn new(s: &Sigs) -> Option<Self> {
        let assist = (|| {
            Some(Assist {
                message_box: s.message_box?,
                close_message: s.close_message?,
                use_item: s.use_item?,
                item_manager: s.item_manager?,
                inventory: s.inventory?,
                inventory_alt_flag: s.inventory_alt_flag?,
                player: s.get_game.zip(s.player_offset),
            })
        })();
        Some(Self {
            manager: s.fish_manager?,
            assist,
            armed: false,
            was_active: false,
            bait: None,
            box_since: None,
            recast: None,
            game: GameObject::Unknown,
        })
    }

    fn player_pos(&self, p: &Process) -> Option<[f32; 3]> {
        let (GameObject::Known(game), Some((_, offset))) = (self.game, self.assist?.player) else {
            return None;
        };
        let player = p.u64(game + offset).filter(|&a| a != 0)?;
        let mut pos = [0f32; 3];
        for (v, off) in pos.iter_mut().zip(PLAYER_POS) {
            *v = f32::from_le_bytes(p.read::<4>(player + off)?);
        }
        Some(pos)
    }

    /// Polled about ten times a second: the landed states last a while, so none is missed.
    /// `mailbox` is the auto-fish module's per-frame hook, when the module is on; `recast`
    /// is the user's "cast the same bait again" option.
    pub fn tick(&mut self, p: &Process, mailbox: Option<u64>, recast: bool) -> Vec<Event> {
        let mut events = Vec::new();
        let (Some(state), Some([active])) = (p.i32(self.manager + STATE), p.read::<1>(self.manager + ACTIVE))
        else {
            return events;
        };
        let active = active != 0;

        match state {
            0..=3 => self.armed = true,
            5 | 7 | 8 if self.armed => {
                self.armed = false;
                events.push(Event::Caught);
            }
            6 if self.armed => {
                self.armed = false;
                events.push(Event::Escaped);
            }
            _ => {}
        }

        let now = Instant::now();
        if active {
            self.bait = p.u32(self.manager + BAIT);
            if let Some(r) = self.recast.take() {
                if r.tried {
                    let left = match r.bait {
                        KEPT_BAIT => None,
                        bait => Some(self.assist.and_then(|a| a.count(p, bait)).unwrap_or(0)),
                    };
                    events.push(Event::Recast { left });
                }
            }
        } else if self.was_active && recast {
            // The session just ended.
            if let Some(bait) = self.bait.take() {
                self.recast = Some(Recast {
                    bait,
                    ended: now,
                    at: self.player_pos(p),
                    next_try: now + RECAST_DELAY,
                    tried: false,
                });
            }
        }
        self.was_active = active;

        let (Some(a), Some(mb), true) = (self.assist, mailbox, recast) else {
            self.box_since = None;
            self.recast = None;
            return events;
        };
        // One call at a time: wait until the hook has taken the last one.
        if p.u32(mb + mailbox::PENDING) != Some(0) {
            return events;
        }
        // The game object (to find the player), once.
        match (self.game, a.player) {
            (GameObject::Unknown, Some((get_game, _))) => {
                post(p, mb, get_game, 0, 0, -1);
                self.game = GameObject::Asked;
                return events;
            }
            (GameObject::Asked, _) => {
                self.game = match p.u64(mb + mailbox::RESULT) {
                    Some(g) if g != 0 => GameObject::Known(g),
                    _ => GameObject::Unknown,
                };
            }
            _ => {}
        }
        let box_state = p.u32(a.message_box).unwrap_or(0);

        // The results box: press "confirm" for the player (once per page).
        if active && (5..=9).contains(&state) && box_state == BOX_WAITING {
            let since = *self.box_since.get_or_insert(now);
            if now.duration_since(since) >= BOX_READ_TIME {
                post(p, mb, a.close_message, a.message_box, 0, -1);
                self.box_since = None;
            }
            return events;
        }
        self.box_since = None;

        // Cast the same bait again.
        let pos = self.player_pos(p);
        if let Some(r) = &mut self.recast {
            if active {
                return events;
            }
            // Still where the session ended: cast at the same spot even if a big fish pulled
            // the player out of it.
            let stayed = match (r.at, pos) {
                (Some(a), Some(b)) => {
                    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt() <= STILL_THERE
                }
                _ => false,
            };
            let spot = match stayed {
                true => p.i32(mb + mailbox::LAST_SPOT).unwrap_or(-1),
                false => -1,
            };
            if now.duration_since(r.ended) > RECAST_WINDOW {
                if r.tried {
                    events.push(Event::RecastStopped);
                }
                self.recast = None;
            } else if now >= r.next_try && box_state == 0 {
                match a.count(p, r.bait) {
                    Some(0) => {
                        self.recast = None;
                        events.push(Event::OutOfBait);
                    }
                    Some(_) => {
                        post(p, mb, a.use_item, a.item_manager, r.bait as u64, spot);
                        r.tried = true;
                        r.next_try = now + RECAST_RETRY;
                    }
                    None => {}
                }
            }
        }
        events
    }
}

impl Assist {
    /// What getItemCount reads: one byte per item id, in one of two tables.
    fn count(&self, p: &Process, id: u32) -> Option<u32> {
        if id > 0x2FF {
            return Some(0);
        }
        let alt = p.u32(self.inventory + 0xE30)? == 1 && p.read::<1>(self.inventory_alt_flag)?[0] == 0;
        let table = if alt { 0xE44 } else { 0xC0 };
        p.read::<1>(self.inventory + table + id as u64).map(|[n]| n as u32)
    }
}

/// Asks the per-frame hook to call `func(arg1, arg2)` on the game thread; a cast during the call
/// uses fishing spot `spot` (-1: the one the player stands in).
fn post(p: &Process, mb: u64, func: u64, arg1: u64, arg2: u64, spot: i32) {
    p.write_u64(mb + mailbox::FN, func);
    p.write_u64(mb + mailbox::ARG1, arg1);
    p.write_u64(mb + mailbox::ARG2, arg2);
    p.write_u64(mb + mailbox::RESULT, 0);
    p.write_u32(mb + mailbox::SPOT, spot as u32);
    // Last, so the hook never sees a half-written call.
    p.write_u32(mb + mailbox::PENDING, 1);
}
