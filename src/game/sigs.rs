//! Every address the trainer needs, found by signature in the game's module (so ASLR and the
//! load address don't matter). See `docs/RESEARCH.md` for what each place does.

use super::process::Process;
use super::scan::{rip_target, Pattern};

/// The nibble state of the fishing manager, right after "all three nibbles are over":
/// `cmp byte [rbx+C4],3; ...; mov r9d,-1; lea rcx,[input]; mov edx,2000011; ...;
/// call isPressed; test al,al; jne pulled`. The hook goes on the `mov r9d,-1` at +0x15
/// (13 bytes with the `lea`); the `jne` to the "the player pulled" path sits at +0x32.
const FISH_BITE: &str = "80 BB C4 00 00 00 03 0F 28 F8 72 09 C6 43 51 01 E9 ?? ?? ?? ?? 41 B9 FF FF FF FF 48 8D 0D ?? ?? ?? ?? BA 11 00 00 02 45 8D 41 02 E8 ?? ?? ?? ?? 84 C0 75 ??";
/// The end of the "float settles" state: `movss xmm0,[rbx+BC]; comiss xmm0,[rbx+C0]; jb;
/// mov [rbx+B4],2; jmp; mov [rbx+B4],4`. The player's input checks (pull button, stick, left
/// mouse button: any of them reels the line in empty) start 0x9F bytes before it, with
/// `mov edx,1`.
const FLOAT_SETTLE: &str = "F3 0F 10 83 BC 00 00 00 0F 2F 83 C0 00 00 00 72 ?? C7 83 B4 00 00 00 02 00 00 00 EB ?? C7 83 B4 00 00 00 04 00 00 00";
/// The struggle state: `mov rcx,rdi; call fishIsWornOut; test al,al; je ...;
/// mov byte [rbx+52],1 (landed)`. The hook replaces the `mov` and the `call` (8 bytes).
const FISH_FIGHT: &str =
    "48 8B CF E8 ?? ?? ?? ?? 84 C0 74 06 C6 43 52 01 EB ?? 48 8B CF E8 ?? ?? ?? ?? 84 C0 75";
/// The fish comes out of the water: `cmp dword [rdi+150],1 (a big fish); movss xmm8,[...];
/// jne small; mov rax,[rdi+C8]`. A big fish plays the player's big landing motion, which walks
/// the player a few steps back; the `jne` at +0x10 picks the small one.
const BIG_LANDING: &str = "83 BF 50 01 00 00 01 F3 44 0F 10 05 ?? ?? ?? ?? 75 ?? 48 8B 87 C8 00 00 00";
/// The fishing manager's update (`rcx` = the manager, a global).
const FISH_UPDATE: &str =
    "40 53 48 83 EC 50 48 8B D9 0F 29 74 24 40 0F 28 F1 F3 0F 11 B1 ?? ?? 00 00 48 8D 0D";
/// `cmp byte [active],0; je; movaps xmm1,xmm6; lea rcx,[manager]; call update` — the frame
/// update calls a few managers this way; the one that calls `FISH_UPDATE` is ours.
const MANAGER_CALL: &str = "80 3D ?? ?? ?? ?? 00 74 0F 0F 28 CE 48 8D 0D ?? ?? ?? ?? E8";

/// UseItem(itemManager, itemId): what the bait menu calls; it spends the bait and casts. The
/// inventory's `lea` sits at +0x50.
const USE_ITEM: &str = "48 89 5C 24 08 48 89 6C 24 10 48 89 74 24 18 57 41 56 41 57 48 83 EC 70 0F 29 74 24 60 8B FA 0F 29 7C 24 50 4C 8B F1 E8 ?? ?? ?? ?? 84 C0 0F 84 ?? ?? ?? ?? 8B D7 48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B F0 48 85 C0 0F 84 ?? ?? ?? ?? 8B D7 48 8D 0D";
/// The end of a fishing session gives bait 0x67 back: `cmp [rbx+54],67; ...;
/// lea rcx,[itemManager]` (at +0x0E).
const END_BAIT: &str = "83 7B 54 67 75 14 BA 67 00 00 00 41 B0 01 48 8D 0D ?? ?? ?? ?? E8";
/// getItemCount(inventory, id): `cmp [rcx+E30],1; jne; cmp byte [altFlag],0; jne;
/// ...; movzx eax,byte [rcx+rax+E44]` — two count tables, picked by those two fields.
const ITEM_COUNT: &str = "83 B9 30 0E 00 00 01 75 1D 80 3D ?? ?? ?? ?? 00 75 14 81 FA FF 02 00 00 77 20 48 63 C2 0F B6 84 08 44 0E 00 00 C3";
/// The "fish landed" state waits for the results box to close before it adds the fish:
/// `lea rcx,[messageBox]; call isOpen; test al,al; jne; mov dword [rbp+B4],8`.
const RESULT_WAIT: &str = "48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 84 C0 75 1C C7 85 B4 00 00 00 08 00 00 00";
/// The fishing case of the player's item action: `mov rcx,rbx; call spotAt(player); mov edi,eax;
/// test eax,eax; js fail; ...` — the hook replaces the `call` at +3.
const SPOT_LOOKUP: &str =
    "48 8B CB E8 ?? ?? ?? ?? 8B F8 85 C0 0F 88 ?? ?? ?? ?? 4C 8D 45 ?? 8B D0 48 8D 0D";
/// CloseMessage(messageBox, immediately): with `immediately` = 0 it does what the confirm
/// button does (next page, or fade out on the last one).
const CLOSE_MESSAGE: &str =
    "48 89 5C 24 08 57 48 83 EC 20 8B 01 0F B6 FA 48 8B D9 85 C0 74 ?? 83 F8 04 75 04 84 D2 74";

#[derive(Clone, Copy, Debug, Default)]
pub struct Sigs {
    /// Where the per-frame hook goes: `cmp byte [fishActive],0` (7 bytes) in the frame
    /// update, right before it calls the fishing manager.
    pub frame_hook: Option<u64>,
    /// UseItem(itemManager, itemId).
    pub use_item: Option<u64>,
    pub item_manager: Option<u64>,
    pub inventory: Option<u64>,
    /// The flag that, with `inventory + 0xE30 == 1`, selects the second count table.
    pub inventory_alt_flag: Option<u64>,
    /// Where the bite hook goes (`mov r9d,-1`).
    pub fish_bite: Option<u64>,
    /// Where the nibble state continues after the hooked instructions.
    pub fish_bite_back: Option<u64>,
    /// The "the player pulled" path of the nibble state.
    pub fish_pull: Option<u64>,
    /// Where the nibble state goes when nobody pulled (its end).
    pub fish_no_pull: Option<u64>,
    /// The input checks of the "float settles" state (`mov edx,1`, 5 bytes) and the timer check
    /// after them.
    pub settle_input: Option<u64>,
    pub settle_timer: Option<u64>,
    /// The `jne` that skips the big landing motion when the fish isn't big.
    pub big_landing: Option<u64>,
    /// The input manager the hooked `lea` loads.
    pub input: Option<u64>,
    /// Where the struggle hook goes (`mov rcx,rdi; call fishIsWornOut`).
    pub fish_fight: Option<u64>,
    /// `fishIsWornOut`.
    pub fish_worn_out: Option<u64>,
    /// The fishing manager (a global object).
    pub fish_manager: Option<u64>,
    /// The game's message box (a global; its first dword is its state, 0 = closed).
    pub message_box: Option<u64>,
    /// CloseMessage(messageBox, immediately).
    pub close_message: Option<u64>,
    /// The `call spotAt(player)` in the fishing case of the player's item action.
    pub spot_lookup_site: Option<u64>,
    /// spotAt(player): the fishing spot the player stands in, or -1.
    pub spot_lookup: Option<u64>,
    /// getGame(): a static object (it must run on the game thread the first time).
    pub get_game: Option<u64>,
    /// Where the game object keeps the player (`getPlayer` is `mov rax,[rcx+X]; ret`).
    pub player_offset: Option<u64>,
}

impl Sigs {
    /// Scans a copy of the module. Returns `None` if it couldn't be read.
    pub fn resolve(p: &Process) -> Option<Self> {
        let image = read_image(p)?;
        let base = p.base;
        let at = |pat: &str| Pattern::parse(pat).find_unique(&image);
        let abs = |off: usize| base + off as u64;

        let bite = at(FISH_BITE);
        let fight = at(FISH_FIGHT);
        let update = at(FISH_UPDATE).map(abs);
        let call = update.and_then(|update| {
            Pattern::parse(MANAGER_CALL)
                .find_all(&image)
                .into_iter()
                .find(|&o| rip_target(&image, base, o + 19, 1, 5) == update)
        });
        let manager = call.map(|o| rip_target(&image, base, o + 12, 3, 7));
        let use_item = at(USE_ITEM);
        let count = at(ITEM_COUNT);
        let spot = at(SPOT_LOOKUP);
        let settle = at(FLOAT_SETTLE).filter(|&o| {
            o >= 0x9F && image.get(o - 0x9F..o - 0x9A) == Some(&[0xBA, 0x01, 0x00, 0x00, 0x00][..])
        });
        // UseItem goes on with `call getGame; mov rcx,rax; call getPlayer` at +0x64.
        let get_game = use_item.and_then(|o| {
            let code = image.get(o + 0x64..o + 0x71)?;
            if code[0] != 0xE8 || code[5..9] != [0x48, 0x8B, 0xC8, 0xE8] {
                return None;
            }
            let game = rip_target(&image, base, o + 0x64, 1, 5);
            let player = (rip_target(&image, base, o + 0x6C, 1, 5) - base) as usize;
            let get = image.get(player..player + 8)?;
            (get[..3] == [0x48, 0x8B, 0x81] && get[7] == 0xC3)
                .then(|| (game, u32::from_le_bytes(get[3..7].try_into().unwrap()) as u64))
        });
        Some(Self {
            frame_hook: call.map(abs),
            use_item: use_item.map(abs),
            item_manager: at(END_BAIT).map(|o| rip_target(&image, base, o + 0x0E, 3, 7)),
            inventory: use_item.map(|o| rip_target(&image, base, o + 0x50, 3, 7)),
            inventory_alt_flag: count.map(|o| rip_target(&image, base, o + 9, 2, 7)),
            fish_bite: bite.map(|o| abs(o + 0x15)),
            fish_bite_back: bite.map(|o| abs(o + 0x22)),
            fish_pull: bite.map(|o| abs(o + 0x34).wrapping_add_signed(image[o + 0x33] as i8 as i64)),
            input: bite.map(|o| rip_target(&image, base, o + 0x1B, 3, 7)),
            // `cmp byte [mouseMode],al; jne noPull` at +0x6A.
            fish_no_pull: bite
                .filter(|&o| image.get(o + 0x6A..o + 0x6C) == Some(&[0x38, 0x05][..]) && image[o + 0x70] == 0x75)
                .map(|o| abs(o + 0x72).wrapping_add_signed(image[o + 0x71] as i8 as i64)),
            settle_input: settle.map(|o| abs(o - 0x9F)),
            settle_timer: settle.map(abs),
            big_landing: at(BIG_LANDING).map(|o| abs(o + 0x10)),
            fish_fight: fight.map(abs),
            fish_worn_out: fight.map(|o| rip_target(&image, base, o + 3, 1, 5)),
            fish_manager: manager,
            message_box: at(RESULT_WAIT).map(|o| rip_target(&image, base, o, 3, 7)),
            close_message: at(CLOSE_MESSAGE).map(abs),
            spot_lookup_site: spot.map(|o| abs(o + 3)),
            spot_lookup: spot.map(|o| rip_target(&image, base, o + 3, 1, 5)),
            get_game: get_game.map(|(game, _)| game),
            player_offset: get_game.map(|(_, offset)| offset),
        })
    }

    pub fn auto_fish_ok(&self) -> bool {
        self.fish_bite.is_some()
            && self.fish_bite_back.is_some()
            && self.fish_pull.is_some()
            && self.input.is_some()
            && self.fish_fight.is_some()
            && self.fish_worn_out.is_some()
    }
}

/// The module image, read in chunks (unreadable pages stay zero).
fn read_image(p: &Process) -> Option<Vec<u8>> {
    const CHUNK: usize = 0x1_0000;
    let mut image = vec![0u8; p.size];
    let mut any = false;
    for (i, chunk) in image.chunks_mut(CHUNK).enumerate() {
        any |= p.read_into(p.base + (i * CHUNK) as u64, chunk);
    }
    any.then_some(image)
}
