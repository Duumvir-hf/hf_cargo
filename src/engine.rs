//! The engine objects the mod touches: the player's fleet, its hold and the part library.
//!
//! All offsets are for Steam 1.163 (`Highfleet.exe.unpacked.exe`) and are pinned by the tests at the
//! bottom. The facts behind them are in `docs/DESIGN.md`.

use crate::mem;

pub(crate) const IMAGE_BASE: usize = 0x1_4000_0000;
const _: () = assert!(IMAGE_BASE == 0x140000000);

// Globals.
/// `PLAYER_ESCADRA_` - the selected fleet.
pub(crate) const PLAYER_ESCADRA: usize = 0x1_43a_13eb0;
/// `ALL_PARTS` - the object whose `+0xc8` slot looks a part prototype up by name.
pub(crate) const PART_LIBRARY: usize = 0x1_43a_139f0;
/// `DAT_143a2bf88` - the stock tree `PlayerFleet_UpdatePartStock` rebuilds for the cargo panel.
/// The panel hook receives the same pointer in `RCX`; this constant is the documented identity.
#[allow(dead_code)]
pub(crate) const STOCK_TREE: usize = 0x1_43a_2bf88;

// Escadra.
/// Ship list (`DLL<Node>` sentinel), documented for the detach split.
#[allow(dead_code)]
pub(crate) const ESCADRA_SHIPS: usize = 0x100;
/// Cruise speed writer, filled by `Escadra_RecalculateAggregateStats`.
pub(crate) const ESCADRA_SPEED: usize = 0x158;
/// Fuel per unit distance at the fleet's speed (double), and the altitude variant.
pub(crate) const ESCADRA_FUEL_RATE: usize = 0x4a8;
pub(crate) const ESCADRA_FUEL_RATE_ALT: usize = 0x4b0;
/// Fuel-per-distance ratio (float).
pub(crate) const ESCADRA_FUEL_RATIO: usize = 0x4b8;
/// `m_goods_capacity` (int): the cut cargo system's field, repurposed as cargo capacity.
pub(crate) const ESCADRA_CAPACITY: usize = 0x410;
/// `m_spare_parts` (float): repair parts, spent by the repair tick.
pub(crate) const ESCADRA_SPARE_PARTS: usize = 0x478;
/// The detachment flag: `Escadra_DetachShips` sets it on the fleet it creates.
pub(crate) const ESCADRA_DETACHMENT: usize = 0x461;
/// `m_inventory` (`Node*`): the hold.
pub(crate) const ESCADRA_INVENTORY: usize = 0x520;

// Node / Mark.
pub(crate) const NODE_CHILDREN: usize = 0x100;
/// The child count, documented for a future length check (the walk bounds itself).
#[allow(dead_code)]
pub(crate) const NODE_CHILDREN_COUNT: usize = 0x108;
/// `std::list` cell: `next`, `prev`, `data`.
pub(crate) const CELL_NEXT: usize = 0x00;
pub(crate) const CELL_DATA: usize = 0x10;

// Body.
pub(crate) const BODY_STATS_INDEX: usize = 0x188;
/// The state word: `0` once the body is killed (the engine's own liveness test).
pub(crate) const BODY_STATE: usize = 0x48;
/// `m_oid` (`std::string`): buffer, length at `+0x10`, capacity at `+0x18`.
pub(crate) const BODY_OID: usize = 0x190;
/// Stock/panel row flags and count (the recipe `PlayerFleet_UpdatePartStock` uses).
pub(crate) const BODY_STOCK_FLAG: usize = 0x7a4;
pub(crate) const BODY_COUNT: usize = 0x7a8;
pub(crate) const BODY_STOCK_FLAG2: usize = 0xa39;

// Creature.
pub(crate) const CREATURE_PARTS: usize = 0x1330;
/// `CVec<Link>` entry: `vfTable`, `node`, `id`.
pub(crate) const LINK_STRIDE: usize = 0x18;
pub(crate) const LINK_NODE: usize = 0x08;

/// Stats.
/// `Stats.m_icon_name` (`EscadraName`): the animation the shipworks draws for the part.
pub(crate) const STATS_ICON_NAME: usize = 0x68;

// Map selection.
/// Class code (`m_code`) at object `+0x28`; `Escadra` is `0x147`.
pub(crate) const NODE_CLASS_CODE: usize = 0x28;
/// The static `Link` holding the cargo panel instance, created lazily by `MapMode_BindCargoPanel`.
pub(crate) const CARGO_PANEL_LINK: usize = 0x1_43a_2bfa0;
/// `Link.node`, the field that says whether the panel exists.
pub(crate) const LINK_NODE_OFFSET: usize = 0x08;

// Profile.
/// `Get_Profile_` - the active campaign profile.
pub(crate) const GET_PROFILE: usize = 0x1_4029_2a90;
/// `Profile.escadras`: `CVec<ISerializable>`, begin/end/capacity.
pub(crate) const PROFILE_ESCADRAS: usize = 0x1f8;
/// The vector's end pointer (begin + 8).
pub(crate) const PROFILE_ESCADRAS_END: usize = 0x200;

// Functions.
pub(crate) const GET_STATS: usize = 0x1_4028_1e00;
/// `Media_res`: the media manager every `{animation=}` name is resolved through.
pub(crate) const MEDIA_RES: usize = 0x1_43a_119e8;
/// `ResManager_GetAnimation(media, name)` (`loadMediaByName_`): returns the animation or `0`.
pub(crate) const LOAD_MEDIA: usize = 0x1_4017_0230;
/// `Gui_LookupStringByKey(dst, key)`: the localized string for an `m_oid` key.
pub(crate) const LOOKUP_STRING: usize = 0x1_401a_e090;
/// The `EscadraName` tidy/free helper the engine calls on its own temporaries.
pub(crate) const STRING_TIDY: usize = 0x1_4000_6d70;
/// `Escadra_RecalculateAggregateStats(fleet, flag)` - the overload hook's own function.
pub(crate) const ESCADRA_RECALCULATE: usize = 0x1_4011_b450;
/// `Shop_ReturnItemToPlayer(destination inventory, item)`, the vanilla hold-to-hold move.
pub(crate) const SHOP_RETURN_ITEM_TO_PLAYER: usize = 0x1_4023_2600;
pub(crate) const NODE_GET_FIRST_CHILD_OWNER: usize = 0x1_4021_b070;
pub(crate) const COPY_OBJECT: usize = 0x1_401b_fd00;
pub(crate) const ASSIGN_RANDOM_ID: usize = 0x1_4028_0840;
/// `Escadra_TransferShopItems` - a thunk that returns an item into the fleet's hold.
pub(crate) const ESCADRA_TRANSFER_SHOP_ITEMS: usize = 0x1_400f_8d90;
/// `PlayerFleet_UpdatePartStock` - the game's own "selected fleet changed" refresh.
pub(crate) const PLAYER_FLEET_UPDATE_PART_STOCK: usize = 0x1_4027_0cd0;
/// `MapMode_BindCargoPanel(Node* tree)`.
pub(crate) const MAP_MODE_BIND_CARGO_PANEL: usize = 0x1_4026_fae0;

/// A part may not have more children than this; the walk stops instead of trusting a corrupt count.
const MAX_CHILDREN: usize = 512;
/// Bound on a single ship's part vector.
const MAX_PARTS: usize = 512;
/// Bound on an `m_oid`; real ids are far shorter.
const MAX_OID: usize = 64;

/// The selected fleet, or `0` when the map has none.
pub(crate) fn player_fleet() -> usize {
    mem::live_pointer(PLAYER_ESCADRA)
}

/// The active profile, or `0` when none is loaded.
fn profile() -> usize {
    let get_profile: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(GET_PROFILE) };
    // SAFETY: the game's own profile getter, on the game thread.
    let profile = unsafe { get_profile() };
    if profile == 0 || !mem::readable(profile + PROFILE_ESCADRAS, 16) {
        0
    } else {
        profile
    }
}

/// The number of fleets in the profile's list.
pub(crate) fn escadras_len() -> usize {
    let profile = profile();
    if profile == 0 {
        return 0;
    }

    // SAFETY: the profile and its vector header were just proved readable.
    let begin = unsafe { mem::read::<usize>(profile + PROFILE_ESCADRAS) };
    // SAFETY: same.
    let end = unsafe { mem::read::<usize>(profile + PROFILE_ESCADRAS_END) };
    if begin == 0 || end <= begin {
        return 0;
    }

    (end - begin) / std::mem::size_of::<usize>()
}

/// The last fleet in the profile's list, which is the fleet `Escadra_DetachShips` just appended.
pub(crate) fn last_escadra() -> usize {
    let profile = profile();
    if profile == 0 {
        return 0;
    }

    // SAFETY: the vector header was just proved readable.
    let end = unsafe { mem::read::<usize>(profile + PROFILE_ESCADRAS_END) };
    // SAFETY: same.
    let begin = unsafe { mem::read::<usize>(profile + PROFILE_ESCADRAS) };
    if end <= begin {
        return 0;
    }

    mem::live_pointer(end - std::mem::size_of::<usize>())
}

/// The fleet's hold node, or `0`.
pub(crate) fn inventory(fleet: usize) -> usize {
    if fleet == 0 {
        return 0;
    }
    mem::live_pointer(fleet + ESCADRA_INVENTORY)
}

/// The children of a `Node`, in list order.
///
/// Every cell is proved readable and the walk is bounded, so a half-torn-down tree yields fewer
/// entries instead of a fault.
pub(crate) fn children(node: usize) -> Vec<usize> {
    let mut found = Vec::new();
    if node == 0 {
        return found;
    }

    let sentinel = mem::pointer(node + NODE_CHILDREN);
    if sentinel == 0 || !mem::readable(sentinel, 16) {
        return found;
    }

    let mut cell = mem::pointer(sentinel + CELL_NEXT);
    while cell != 0 && cell != sentinel && found.len() < MAX_CHILDREN {
        if !mem::readable(cell, 24) {
            break;
        }
        let data = mem::pointer(cell + CELL_DATA);
        if data != 0 {
            found.push(data);
        }
        cell = mem::pointer(cell + CELL_NEXT);
    }

    found
}

/// The ships of a fleet, as creatures.
pub(crate) fn ships(fleet: usize) -> Vec<usize> {
    let get_owner: unsafe extern "C" fn(usize) -> usize =
        unsafe { std::mem::transmute(NODE_GET_FIRST_CHILD_OWNER) };

    children(fleet)
        .into_iter()
        // SAFETY: the entries came from the fleet's own live child list.
        .filter_map(|node| {
            let creature = unsafe { get_owner(node) };
            (creature != 0 && mem::readable(creature, 8)).then_some(creature)
        })
        .collect()
}

/// The parts of a ship, as bodies.
pub(crate) fn parts(creature: usize) -> Vec<usize> {
    let mut found = Vec::new();
    if creature == 0 || !mem::readable(creature + CREATURE_PARTS, 16) {
        return found;
    }

    // SAFETY: the vector header was just proved readable.
    let begin = unsafe { mem::read::<usize>(creature + CREATURE_PARTS) };
    // SAFETY: same.
    let end = unsafe { mem::read::<usize>(creature + CREATURE_PARTS + 8) };
    if begin == 0 || end <= begin {
        return found;
    }

    let count = ((end - begin) / LINK_STRIDE).min(MAX_PARTS);
    for index in 0..count {
        let link = begin + index * LINK_STRIDE;
        if !mem::readable(link, LINK_STRIDE) {
            break;
        }
        // SAFETY: the link was just proved readable.
        let part = unsafe { mem::read::<usize>(link + LINK_NODE) };
        if part != 0 && mem::readable(part, 16) {
            found.push(part);
        }
    }

    found
}

/// A part's `m_oid`, or `None` when it cannot be read.
pub(crate) fn oid(part: usize) -> Option<String> {
    if part == 0 {
        return None;
    }
    read_name(part + BODY_OID)
}

/// A part's `Stats.m_icon_name`, or `None` when it cannot be read or is empty.
///
/// The icon is the animation the shipworks draws for a part; the queue badges use the same art.
pub(crate) fn icon_name(part: usize) -> Option<String> {
    let stats = stats(part);
    if stats == 0 {
        return None;
    }
    read_name(stats + STATS_ICON_NAME).filter(|name| !name.is_empty())
}

/// Reads a `std::string`-layout name (`buffer`, length `+0x10`, capacity `+0x18`).
fn read_name(address: usize) -> Option<String> {
    let bytes = read_name_bytes(address)?;
    String::from_utf8(bytes).ok()
}

/// The raw bytes of a `std::string`-layout name.
///
/// The engine's localized strings are **single-byte font glyph indices** (CP1251 Cyrillic in the
/// 0xC0..0xFF range), not UTF-8: the rich label and `Text_DrawRotatedLabel` draw byte per byte. A
/// caption therefore has to be passed on as bytes, exactly as the tile renderer does.
fn read_name_bytes(address: usize) -> Option<Vec<u8>> {
    if !mem::readable(address, 32) {
        return None;
    }

    // SAFETY: the string header was just proved readable.
    let length = unsafe { mem::read::<u64>(address + 0x10) } as usize;
    // SAFETY: same.
    let capacity = unsafe { mem::read::<u64>(address + 0x18) } as usize;
    if length == 0 || length > MAX_OID {
        return None;
    }

    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return None;
    }

    // SAFETY: the bytes were just proved readable for `length`.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    Some(bytes.to_vec())
}

/// A part's stack count (`m_count`), floored at 1 like the engine's own transfers do.
pub(crate) fn part_count(part: usize) -> u32 {
    if part == 0 || !mem::readable(part + BODY_COUNT, 4) {
        return 1;
    }

    // SAFETY: the field was just proved readable.
    let count = unsafe { mem::read::<i32>(part + BODY_COUNT) };
    count.max(1) as u32
}

/// Sets a panel row's displayed count (`m_count`, `+0x7a8`).
///
/// The list draws the row's number from this field, and the vanilla 10x path increments it in
/// place, so a queue change can update the row without rebuilding the stock tree.
pub(crate) fn set_row_count(row: usize, count: u32) {
    if row != 0 && mem::readable(row + BODY_COUNT, 4) {
        // SAFETY: the field was just proved writable.
        unsafe { mem::write::<u32>(row + BODY_COUNT, count) };
    }
}

/// Sets a part's stack count. `TransferShopItemToPlayer` and `Part_InstantiateFromItem` copy it
/// through, so an item taken from the part library would otherwise keep the prototype's count.
///
/// # Safety
///
/// `part` must be a live, unmounted body.
pub(crate) unsafe fn set_count(part: usize, count: u32) {
    if part != 0 && mem::readable(part + BODY_COUNT, 4) {
        // SAFETY: the field was just proved writable.
        unsafe { mem::write::<i32>(part + BODY_COUNT, count.max(1) as i32) };
    }
}

/// A ship's `m_ship_name`, or `None`.
pub(crate) fn ship_name(creature: usize) -> Option<String> {
    const CREATURE_SHIP_NAME: usize = 0xa90;
    if creature == 0 {
        return None;
    }
    read_name(creature + CREATURE_SHIP_NAME)
}

/// The class code of any game object (`m_code` at `+0x28`), or `0` when it cannot be read.
pub(crate) fn class_code(object: usize) -> i32 {
    if object == 0 || !mem::readable(object + NODE_CLASS_CODE, 4) {
        return 0;
    }

    // SAFETY: the field was just proved readable.
    unsafe { mem::read::<i32>(object + NODE_CLASS_CODE) }
}

/// True when `MapMode_BindCargoPanel` has already created its panel.
pub(crate) fn cargo_panel_exists() -> bool {
    mem::pointer(CARGO_PANEL_LINK + LINK_NODE_OFFSET) != 0
}

/// The `Stats` record of a part, or `0`.
pub(crate) fn stats(part: usize) -> usize {
    if part == 0 || !mem::readable(part + BODY_STATS_INDEX, 4) {
        return 0;
    }

    // SAFETY: the stats index was just proved readable.
    let index = unsafe { mem::read::<i32>(part + BODY_STATS_INDEX) };
    let get_stats: unsafe extern "C" fn(i32) -> usize = unsafe { std::mem::transmute(GET_STATS) };
    // SAFETY: the game's own lookup, called with the part's own index.
    unsafe { get_stats(index) }
}

/// True when the media manager can resolve `name` to an animation.
///
/// The queue badges check this before they ask for an art cell: `{animation=}` with a name the
/// media manager does not know bails out of the directive silently, so the badge would lose its
/// icon and keep only the number.
pub(crate) fn animation_loaded(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_OID {
        return false;
    }
    let media = mem::pointer(MEDIA_RES);
    if media == 0 {
        return false;
    }

    let mut terminated = Vec::with_capacity(name.len() + 1);
    terminated.extend_from_slice(name.as_bytes());
    terminated.push(0);

    let load: unsafe extern "C" fn(usize, *const u8) -> usize =
        unsafe { std::mem::transmute(LOAD_MEDIA) };
    // SAFETY: `media` is the game's own manager and the name is a NUL-terminated ASCII string.
    unsafe { load(media, terminated.as_ptr()) != 0 }
}

/// The localized display name of a part, keyed by its `m_oid`, or `None` on a miss.
///
/// This is the lookup `Gui_RenderElementPass` makes for a stock row's caption, so the queue badges
/// can carry the same name as the tiles. The bytes are the engine's own glyph bytes (see
/// [`read_name_bytes`]); do not re-encode them as UTF-8.
pub(crate) fn localized_name(oid: &str) -> Option<Vec<u8>> {
    if oid.is_empty() || oid.len() > MAX_OID {
        return None;
    }

    let mut terminated = Vec::with_capacity(oid.len() + 1);
    terminated.extend_from_slice(oid.as_bytes());
    terminated.push(0);

    // An `EscadraName` the lookup fills and the engine's own tidy frees.
    #[repr(C, align(8))]
    struct NameBuffer([u8; 0x20]);
    let mut buffer = NameBuffer([0; 0x20]);

    let lookup: unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8 =
        unsafe { std::mem::transmute(LOOKUP_STRING) };
    // SAFETY: a fresh, empty name buffer and a NUL-terminated key.
    let destination = unsafe { lookup(buffer.0.as_mut_ptr(), terminated.as_ptr()) };
    if destination.is_null() {
        return None;
    }

    let name = read_name_bytes(destination as usize);
    let tidy: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(STRING_TIDY) };
    // SAFETY: the lookup filled this name and the engine's own tidy owns its buffer.
    unsafe { tidy(destination) };

    name.filter(|bytes| !bytes.is_empty())
}

/// A fresh part object built from the part library by name.
///
/// This is the same recipe `PlayerFleet_UpdatePartStock` uses for its stock rows: look the prototype
/// up, copy it, run the two editor "place" steps and give it an id. The caller decides what to do
/// with it (a hold item, or a panel row with a count).
pub(crate) fn new_part(name: &str) -> Option<usize> {
    if name.is_empty() || name.len() > MAX_OID {
        return None;
    }
    if !mem::readable(PART_LIBRARY, 8) {
        return None;
    }

    // SAFETY: the global slot was just proved readable.
    let library = unsafe { mem::read::<usize>(PART_LIBRARY) };
    if library == 0 || !mem::readable(library, 8) {
        return None;
    }

    // SAFETY: the library object was just proved readable.
    let vtable = unsafe { mem::read::<usize>(library) };
    let lookup = mem::pointer(vtable + 0xc8);
    if lookup == 0 {
        return None;
    }

    let mut terminated = Vec::with_capacity(name.len() + 1);
    terminated.extend_from_slice(name.as_bytes());
    terminated.push(0);

    let lookup: unsafe extern "C" fn(usize, *const u8, usize, usize) -> usize =
        unsafe { std::mem::transmute(lookup) };
    // SAFETY: `library` is `ALL_PARTS` and the name is a NUL-terminated ASCII string. The two
    // trailing zeros mirror the vanilla call site, which leaves R8/R9 clear.
    let prototype = unsafe { lookup(library, terminated.as_ptr(), 0, 0) };
    if prototype == 0 {
        return None;
    }

    let copy_object: unsafe extern "C" fn(usize) -> usize =
        unsafe { std::mem::transmute(COPY_OBJECT) };
    // SAFETY: the prototype is the game's own live object.
    let part = unsafe { copy_object(prototype) };
    if part == 0 || !mem::readable(part, 8) {
        return None;
    }

    // SAFETY: the copy is a live body.
    let vtable = unsafe { mem::read::<usize>(part) };
    let place_first = mem::pointer(vtable + 0x80);
    let place_second = mem::pointer(vtable + 0x88);
    if place_first == 0 || place_second == 0 {
        return None;
    }

    let place_first: unsafe extern "C" fn(usize, usize) =
        unsafe { std::mem::transmute(place_first) };
    let place_second: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(place_second) };
    let assign_id: unsafe extern "C" fn(usize, u8) =
        unsafe { std::mem::transmute(ASSIGN_RANDOM_ID) };
    // SAFETY: all three are the slots `PlayerFleet_UpdatePartStock` calls on its own fresh copies.
    unsafe {
        place_first(part, 0);
        assign_id(part, 1);
        place_second(part);
    }

    Some(part)
}

/// Puts an item into a fleet's hold through the game's own transfer path.
///
/// # Safety
///
/// `item` must be a live, unmounted body (a `new_part` copy is).
pub(crate) unsafe fn put_in_hold(fleet: usize, item: usize) -> bool {
    if fleet == 0 || item == 0 || inventory(fleet) == 0 {
        return false;
    }

    let transfer: unsafe extern "C" fn(usize, usize) =
        unsafe { std::mem::transmute(ESCADRA_TRANSFER_SHOP_ITEMS) };
    // SAFETY: the thunk forwards to `Shop_ReturnItemToPlayer(fleet->inventory, item)`.
    unsafe { transfer(fleet, item) };
    true
}

/// Turns a fresh part into a stock/panel row with `count` and inserts it into `tree`.
///
/// The three field writes are the ones `PlayerFleet_UpdatePartStock` makes on its own rows.
/// `count` may be `0`: a fully reserved hold stack keeps its row (so it can be released again) and
/// shows `0` next to the name.
pub(crate) fn add_row(tree: usize, name: &str, count: u32) -> Option<usize> {
    let row = new_part(name)?;

    // SAFETY: `row` is the live copy `new_part` built.
    let vtable = unsafe { mem::read::<usize>(row) };
    let add_child = mem::pointer(vtable + 0x50);
    if add_child == 0 || !mem::readable(tree, 8) {
        return None;
    }

    // SAFETY: the fields are inside the fresh copy and the tree is the live stock tree.
    unsafe {
        mem::write::<u32>(row + BODY_COUNT, count);
        mem::write::<u8>(row + BODY_STOCK_FLAG, 1);
        mem::write::<u8>(row + BODY_STOCK_FLAG2, 0);
    }

    let add_child: unsafe extern "C" fn(usize, usize, usize, usize) =
        unsafe { std::mem::transmute(add_child) };
    // SAFETY: same slot `PlayerFleet_UpdatePartStock` uses to append a row, with the same clear
    // R8/R9 the vanilla call site leaves behind.
    unsafe { add_child(tree, row, 0, 0) };

    Some(row)
}

/// Binds the cargo panel's object list to `tree`.
///
/// # Safety
///
/// `tree` must be the tree the game is about to bind (the stock tree in the vanilla call).
pub(crate) unsafe fn bind_panel(tree: usize) {
    let bind: unsafe extern "C" fn(usize) =
        unsafe { std::mem::transmute(MAP_MODE_BIND_CARGO_PANEL) };
    // SAFETY: the same call the patched site makes.
    unsafe { bind(tree) };
}

/// # Safety
///
/// The map must be live; the caller is the game's own refresh path.
pub(crate) unsafe fn set_capacity(fleet: usize, value: i32) {
    if fleet != 0 && mem::readable(fleet + ESCADRA_CAPACITY, 4) {
        // SAFETY: the field was just proved writable.
        unsafe { mem::write::<i32>(fleet + ESCADRA_CAPACITY, value) };
    }
}

pub(crate) fn spare_parts(fleet: usize) -> f32 {
    if fleet == 0 || !mem::readable(fleet + ESCADRA_SPARE_PARTS, 4) {
        return 0.0;
    }
    // SAFETY: the field was just proved readable.
    unsafe { mem::read::<f32>(fleet + ESCADRA_SPARE_PARTS) }
}

/// Writes a fleet's repair parts. Non-finite values are ignored.
///
/// # Safety
///
/// Called on the game thread with a live fleet.
pub(crate) unsafe fn set_spare_parts(fleet: usize, value: f32) {
    if fleet == 0 || !value.is_finite() || !mem::readable(fleet + ESCADRA_SPARE_PARTS, 4) {
        return;
    }
    // SAFETY: the field was just proved readable.
    unsafe { mem::write::<f32>(fleet + ESCADRA_SPARE_PARTS, value.max(0.0)) };
}

/// Re-runs the game's own aggregate-stat recalculation, so the overload law is applied to the new
/// composition.
///
/// # Safety
///
/// Called on the game thread with a live fleet.
pub(crate) unsafe fn recalculate(fleet: usize) {
    if fleet == 0 {
        return;
    }

    let recalculate: unsafe extern "C" fn(usize, usize) =
        unsafe { std::mem::transmute(ESCADRA_RECALCULATE) };
    // SAFETY: the game's own entry point and the same `0` detach passes as its second argument.
    unsafe { recalculate(fleet, 0) };
}

/// Detaches a body from whatever holds it (its `+0x88` master).
///
/// This is the vtable `+0x68` slot `Escadra_MergeAdjacentFleet` calls on every source hold item
/// before handing it to `Shop_ReturnItemToPlayer`; without it that function refuses the item
/// (`+0x88 != 0`) and does nothing.
///
/// # Safety
///
/// `item` must be a live body.
pub(crate) unsafe fn detach_from_master(item: usize) {
    if item == 0 || !mem::readable(item, 8) {
        return;
    }

    // SAFETY: the vtable pointer was just proved readable.
    let vtable = unsafe { mem::read::<usize>(item) };
    let detach = mem::pointer(vtable + 0x68);
    if detach == 0 {
        return;
    }

    let detach: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(detach) };
    // SAFETY: the body's own "remove me from my master" slot.
    unsafe { detach(item) };
}

/// True while a body has not been killed (`+0x48` is the state word the engine tests).
pub(crate) fn body_alive(item: usize) -> bool {
    if item == 0 || !mem::readable(item + BODY_STATE, 4) {
        return false;
    }

    // SAFETY: the state word was just proved readable.
    unsafe { mem::read::<u32>(item + BODY_STATE) != 0 }
}

/// Appends a detached item to a fleet's hold through the node's own add-child slot.
///
/// This is the rollback for a move that `Shop_ReturnItemToPlayer` refused after the pre-detach.
///
/// # Safety
///
/// `item` must be a live body with no master.
pub(crate) unsafe fn add_to_hold(fleet: usize, item: usize) -> bool {
    let inventory = inventory(fleet);
    if inventory == 0 || item == 0 || !mem::readable(item, 8) {
        return false;
    }

    // SAFETY: the inventory node was just proved readable.
    let vtable = unsafe { mem::read::<usize>(inventory) };
    let add_child = mem::pointer(vtable + 0x50);
    if add_child == 0 {
        return false;
    }

    let add_child: unsafe extern "C" fn(usize, usize, usize, usize) =
        unsafe { std::mem::transmute(add_child) };
    // SAFETY: the same slot the engine uses to append a hold child.
    unsafe { add_child(inventory, item, 0, 0) };
    true
}

/// Kills a body the mod built itself, so a failed split does not leak it.
///
/// # Safety
///
/// `item` must be a live, unmounted body the caller owns.
pub(crate) unsafe fn kill_item(item: usize) {
    if item == 0 || !mem::readable(item, 8) {
        return;
    }

    // SAFETY: the vtable pointer was just proved readable.
    let vtable = unsafe { mem::read::<usize>(item) };
    let kill = mem::pointer(vtable + 0x48);
    if kill == 0 {
        return;
    }

    let kill: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(kill) };
    // SAFETY: the body's own kill slot.
    unsafe { kill(item) };
}

/// Moves one held item into a fleet's hold through the game's own transfer path.
///
/// `Shop_ReturnItemToPlayer` builds the part from the item and appends it to the destination; the
/// item must be **detached first** (merge does the same), and the function returns its answer in
/// `AL` only, so the upper bits of `RAX` are not part of the result.
///
/// # Safety
///
/// `item` must be a live hold child.
pub(crate) unsafe fn return_item_to_hold(fleet: usize, item: usize) -> bool {
    let inventory = inventory(fleet);
    if inventory == 0 || item == 0 || !mem::readable(item, 8) {
        return false;
    }

    // SAFETY: a live hold item; the transfer path is the game's own.
    unsafe { detach_from_master(item) };

    let return_item: unsafe extern "C" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(SHOP_RETURN_ITEM_TO_PLAYER) };
    // SAFETY: the destination is the fleet's own hold node and the item is now detached.
    let handled = unsafe { return_item(inventory, item) };
    handled as u8 != 0
}

/// True when the fleet carries the detachment flag `Escadra_DetachShips` sets.
///
/// The class code is checked first so a stale or reused pointer cannot pass for a fleet.
pub(crate) fn is_detachment(fleet: usize) -> bool {
    if fleet == 0 || class_code(fleet) != 0x147 {
        return false;
    }
    if !mem::readable(fleet + ESCADRA_DETACHMENT, 1) {
        return false;
    }

    // SAFETY: the byte was just proved readable.
    unsafe { mem::read::<u8>(fleet + ESCADRA_DETACHMENT) != 0 }
}

/// The fleet's cruise speed, as `Escadra_RecalculateAggregateStats` last wrote it.
pub(crate) fn speed(fleet: usize) -> f32 {
    if fleet == 0 || !mem::readable(fleet + ESCADRA_SPEED, 4) {
        return 0.0;
    }
    // SAFETY: the field was just proved readable.
    unsafe { mem::read::<f32>(fleet + ESCADRA_SPEED) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_globals_are_the_1163_ones() {
        assert_eq!(PLAYER_ESCADRA, 0x143a13eb0);
        assert_eq!(PART_LIBRARY, 0x143a139f0);
        assert_eq!(STOCK_TREE, 0x143a2bf88);
    }

    #[test]
    fn the_esadra_fields_are_where_design_says() {
        assert_eq!(ESCADRA_SHIPS, 0x100);
        assert_eq!(ESCADRA_SPEED, 0x158);
        assert_eq!(ESCADRA_CAPACITY, 0x410);
        assert_eq!(ESCADRA_DETACHMENT, 0x461);
        assert_eq!(ESCADRA_SPARE_PARTS, 0x478);
        assert_eq!(ESCADRA_INVENTORY, 0x520);
    }

    #[test]
    fn the_profile_fleet_vector_is_the_1163_one() {
        assert_eq!(PROFILE_ESCADRAS, 0x1f8);
        assert_eq!(PROFILE_ESCADRAS_END, PROFILE_ESCADRAS + 8);
    }

    #[test]
    fn the_node_and_list_layout_is_the_one_the_engine_uses() {
        assert_eq!(NODE_CHILDREN, 0x100);
        assert_eq!(NODE_CHILDREN_COUNT, 0x108);
        assert_eq!(CELL_DATA, 0x10);
        assert_eq!(LINK_STRIDE, 0x18);
        assert_eq!(LINK_NODE, 0x08);
    }

    #[test]
    fn the_body_fields_are_the_stock_row_recipe() {
        assert_eq!(BODY_OID, 0x190);
        assert_eq!(BODY_COUNT, 0x7a8);
        assert_eq!(BODY_STOCK_FLAG, 0x7a4);
    }

    #[test]
    fn nothing_can_be_read_out_of_a_null_object() {
        assert_eq!(player_fleet(), 0);
        assert_eq!(inventory(0), 0);
        assert!(children(0).is_empty());
        assert!(ships(0).is_empty());
        assert!(parts(0).is_empty());
        assert_eq!(oid(0), None);
        assert_eq!(icon_name(0), None);
        assert_eq!(localized_name(""), None);
        assert!(!animation_loaded(""));
        assert_eq!(new_part(""), None);
    }
}
