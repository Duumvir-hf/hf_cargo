# hf_cargo design notes

Engine facts read from the 1.163 program (`Highfleet.exe.unpacked.exe`, base `0x140000000`) on
2026-12-13, plus the state of this build.
Everything marked **[code]** comes from the decompiler or the listing; **[game]** needs a play check.

## Status

`v0.1.21` (2026-12-14) moves routine interaction/diagnostic logging behind `verbose_logging` and
plays the stock `button_01` sound on manifest row and queue badge clicks (`reset::play_button_click`,
volume 30.0 through `playSFXSound` channel 0xb).

`v0.1.20` (2026-12-14) fixed the click-rebuild voodoo and blocks launching planes from cargo
stowage: manifest row clicks are queued at `Map_HandleMouseInput`'s entry (before the click's panel
rebuild clears the row's linked part), and the `Gui_BuildBottomMenu` call in `mainMap` is skipped
for hold plane rows so only flight-deck planes open the loadout/launch menu. Verified in play.

`v0.1.19` (2026-12-14) fixed the two deferred queue bugs: manifest rows whose part id is a resource
item (`ITEM_HULL`, `ITEM_LEG`, ...) or a plane (`CRAFT_LA29`, `CRAFT_T7`) could not be queued
because the original click dispatcher drops those rows before the list's buy virtual is reached
(see "Resource and plane rows").

`v0.1.18` (2026-12-14) is the badge build's second pass: the queue badges look like the stock cargo
tiles (name above, 98 px icon, amount in the bottom-left corner), and a queue click no longer
rebuilds the stock tree, which is what used to strand the part overview card on screen.

`v0.1.17` replaced the category-bit capacity with the per-`m_oid` `capacity_parts` table and stopped
moving queued rows to the top of the panel.

`v0.1.6` was the first build with a player-facing loop: capacity, the manifest panel, the overload
law, the reserve click and the detach split are in.
Still missing: the row menu, trade convoys, prize capture.

v0.1.14 draws the `RESET` button's art as an `{animation=}` cell in the element's rich label - the one
`Gui_Draw` path that reaches this late panel subtree - and keeps the engine's hover/press resolve as
the state event. **Verified in play 2026-12-14:** idle and focus land on the 80 x 54 box; the pressed
state was 10x too large and skewed only because one `Animation` block carried `rect = ...,800,540` /
`hotspot = 400,270` (fixed in the test install, awaiting the re-check). `docs/RICHLABEL_ANIMATION_CELL.md`
has the full cell contract.

- recomputes the selected fleet's capacity and caches it in `Escadra+0x410`;
- appends the hold's manifest (one row per `m_oid` with its count) to the game's own cargo panel;
- applies the overload law at `Escadra_RecalculateAggregateStats`'s single `RET`;
- a click on a manifest row reserves that part type (`reserve.rs`), and `Escadra_DetachShips`'s
  `RET` moves the reserved stacks and a ship-count share of the RP into the new fleet (`detach.rs`);
- with `insert_test_part` set, writes one part into the player's hold through the game's own
  transfer path, so the save round-trip can be checked.

### Probe result (2026-12-13, build `55E1579C`, `MDL_CANNON_100_2` inserted)

- **Rows render.** The manifest row appeared on the slide-in cargo panel with the vanilla stock, so
  the "every row is a part" recipe works. **Open question 2 is answered.**
- **The hold writes, saves and reloads.** Slot 1 (`Profile_1`) reloaded in a new session logged
  `the hold already contains MDL_CANNON_100_2; the probe adds nothing`, so `m_inventory` survives the
  round-trip and `PlayerFleet_UpdatePartStock` reads it back.
- **The shipworks accepts the item.** The held cannon shows in the shipworks hold with its stack
  count, so a mod-created `Body` is a real usable part there.
- **The part walk works.** The selected fleet logged `ships 1, parts 490` (Sevastopol) and one line
  per ship.
- **Capacity 0 was correct, not a bug.** That fleet has no cargo-category parts at all
  (`MDL_LCARGO_01` is `m_category=4096` in `Libraries/OL.seria`, so the bit is right; the save
  contains no `MDL_LCARGO`). The capacity formula is still unexercised - it needs a fleet with a
  cargo block.
- **A row is a display copy, and clicks prove it.** Left/right-clicking the row decrements the
  row's own `m_count` down to 0; the hold is untouched (shipworks still reads 999), and the next
  panel rebuild restores 999 from the hold. The click path is vanilla "take from stock"
  (`Shop_RemoveStockItem` `0x140269690` -> `Shop_GiveItemToPlayerIfMissing` `0x1402521f0`), which
  operates on the tree row, not on `m_inventory`. `Body_OnClick`'s editor pick-up stays disabled
  because the stock-row recipe leaves `dragable` (`+0xa39`) at 0.
- **The item's count came from the library prototype.** The saved item has `m_count=999`, because
  `CopyObject` keeps the prototype's placeholder count and `Part_InstantiateFromItem` multiplies it
  by the item's resource count. Fixed: the probe now sets `m_count=1` before the transfer, and the
  manifest reports the sum of the stacks' `m_count` rather than the number of list children.
- **New: the row is missing for a moment after a load.** Reloading slot 1 in the same session logged
  `hold: empty` at 12:39:55 and `hold: MDL_CANNON_100_2 x999` again at 12:40:04 (after a town
  enter/exit). The panel refreshes before the profile's `m_inventory` is deserialized, so the manifest
  is stale until the next refresh. v1 needs a refresh on the load path, not only on fleet select.

  **Corrected 2026-12-13 by the player:** the two empty-hold lines are the *accidental slot-2 load*
  that happened between the two slot-1 loads, not a load-ordering race. Slot 2 is a different profile
  with an empty hold, so its `hold: empty` is the expected answer. **There is no refresh-ordering bug
  in this log**; stale-manifest-after-load remains unproven. Attribution of the 12:37 log:
  `12:37:22` slot 1 (persisted item), `12:37:44` slot 1, `12:39:55`/`12:40:00` slot 2 (empty),
  `12:40:04` slot 1 again. Any save-based analysis of this log must keep that in mind.

### Probe result 2 (2026-12-13, build `9063F9E5`, restarted campaign)

- **Detach keeps the hold on the remainder.** `Escadra_DetachShips` does not touch `+0x520`, as read;
  the new fleet starts with an empty hold and the parent keeps everything. Baseline confirmed, not a
  bug in this build.
- **Salvage did not refresh the panel.** Recovered items entered the hold but the panel only showed
  them after selecting another fleet and back. `PlayerFleet_UpdatePartStock` is not called by the
  salvage path, so this build now hooks the `addSalvageToPlayerInv` call in
  `recoverWreckageCircle?` (`0x14027da16`) and re-runs the stock refresh after each item
  (`salvage.rs`). `stock::refresh_panel` is the reusable entry for the future reset button.
- **Merge refreshes correctly** (vanilla calls the refresh; nothing to add).
- **Row clicks still only touch the display copy**: the salvaged `D-80 MOLOT` row disappeared on
  left-click and came back on re-selection, while the hold kept it. The row menu will take that click.
- **`CHASSIS PARTS` (the `ITEM_HULL`/`ITEM_LEG` rows) behaved differently**: a left click did not
  remove the row, and clicking its sub-parts did nothing. The earlier reading was the vanilla
  take-from-stock path (`Shop_RemoveStockItem` -> `Shop_GiveItemToPlayerIfMissing`); corrected
  2026-12-14: `GUI_ClickFunc` drops clicks on resource/plane rows before the list buy call (see
  "Resource and plane rows"). Not a cargo-bay bug, but the mod's row hook now owns the click.
- **Overload at zero capacity was wrong in this build.** `overload_factor` returned 1.0 when
  `capacity <= 0`, which contradicts the locked design (a fleet with no cargo parts is overloaded to
  the floor as soon as it carries anything). Fixed, with the test renamed to match.
- **`pump_off` playing constantly**: not from our hooks (they run only on stock refresh and salvage,
  and neither plays a sound). Still needs an A/B with the DLL removed to call it vanilla.

## Objects

### Escadra (class 0x147, size 0x618)

| off | field | note |
|---|---|---|
| +0x100 | `children` (`DLL<Node>`) | the ship list |
| +0x158 | speed (float) | written by `Escadra_RecalculateAggregateStats` |
| +0x248 | `mapShips` | separate map-ship list, not the hold |
| +0x410 | `m_goods_capacity` (int) | repurposed as cargo capacity |
| +0x414 | `m_goods` (int) | cut commodity system |
| +0x418 | `m_goods_amount` (int) | free |
| +0x41c | `m_goods_price` (float) | cut |
| +0x478 | `m_spare_parts` (float) | repair parts, **consumed by repairs** |
| +0x498 | fuel (double) | fleet total |
| +0x4a0 | fuel capacity (double) | |
| +0x4a8 | fuel per distance at the fleet's speed (double) | summed over ships |
| +0x4b0 | same with speed clamped to >= 25 (double) | |
| +0x4b8 | fuel-per-distance ratio (float) | written last by the recalc |
| +0x520 | `m_inventory` (`Node*`) | the hold; children are real part bodies |

### Node (0x128 as a `std::list` container)

- children sentinel at `+0x100` (pointer to the sentinel cell), count at `+0x108`.
- list cell: `next +0x0`, `prev +0x8`, `data +0x10`.

### Link (`CVec<Link>` entries, stride 0x18)

- `vfTable +0x0`, `node +0x8`, `id +0x10`.
- The object is at **`+0x8`**; this is the pointer a part vector yields.

### Body / Creature

| off | field |
|---|---|
| +0x188 | stats index (`GetStats(index)`) |
| +0x190 / +0x1a0 / +0x1a8 | `m_oid` (`std::string`: buffer, length, capacity) |
| +0x7a4 | stock-row flag (set to 1 by the panel recipe) |
| +0x7a8 | `m_count` - the number a panel row shows |
| +0xa39 | stock-row flag (set to 0 by the panel recipe) |
| +0xb60 | creature `m_repair_bonus` (float) |
| +0xc19 | creature `m_prize` (byte) |
| +0x1330 / +0x1338 | creature part vector (`CVec<Link>`) |
| +0x1558 | creature `listRepairQueue` |

Stats: `GetStats` `0x140281e00`, `m_category` at `+0xb0` (no longer read by this mod),
`m_icon_name` (`EscadraName`) at `+0x68` - the animation the shipworks draws for the part, and the
queue badges' art source. The values at `+0xb0` are category bits and are added together when a
part is several things; the cut cargo system used exactly one bit, `4096`, and this mod used to
require it. **v0.1.17 replaced that** (`### Capacity per m_oid` below): which blocks carry cargo is
the config's own `capacity_parts` table, keyed by `m_oid`, with the cells each block adds as the
value. The 1.163 test install no longer needs the old data hack on `MDL_DECK_01` and has been
reverted to `m_category=67108864`.

## Map selection

`Map_SetSelectedObject` `0x1402521c0` is the only selection setter, called from `GUI_ClickFunc`:

```text
0x1402521c0  48 83 EC 28                  SUB RSP,0x28
0x1402521c4  48 8B D1                     MOV RDX,RCX            ; the selected object
0x1402521c7  48 8D 0D 7A 37 7C 03         LEA RCX,[0x143a15948]  ; the selection link
0x1402521ce  E8 0D 2C F4 FF               CALL SetLink
```

The class code is `object+0x28` (`Escadra` = `0x147`). The cargo panel is a *fleet* panel and the game
does not re-run `PlayerFleet_UpdatePartStock` for a non-fleet selection, so selecting a plane squadron
left the previous fleet's hold displayed as the squadron's (play check 2026-12-13). The mod's fourth
hook reads the class code here and clears the list (`MapMode_BindCargoPanel(0)`, only if the static
panel `Link` at `0x143a2bfa0` already exists) for anything that is not a fleet; the panel hook also
refuses to append manifest rows while the last selection is a non-fleet, so a refresh racing the
selection cannot resurrect the stale tree.

The bind hook's check reads the **live** selection link (`0x143a15948`, node at `+0x8`) rather than a
remembered class. A returning plane squadron makes the game refresh the fleet stock without a fresh
`Map_SetSelectedObject`, so the remembered class kept the panel empty (play report 2026-12-13: launch
a plane, click the squadron, order it back, the cargo bay stays empty). The live link shows the fleet
again and the hold returns.

## The bottom panel is already a part list

`PlayerFleet_UpdatePartStock` `0x140270cd0` is the game's "selected fleet changed" event
(`MapUi_SelectFleet`, merge, detach, aircraft merge, reinforcements, map GUI start).
It rebuilds the global stock tree `DAT_143a2bf88` and ends with

```text
0x14027118e  48 8B 0D F3 AD 7B 03   MOV RCX,[0x143a2bf88]
0x140271195  E8 46 E9 FF FF         CALL MapMode_BindCargoPanel
```

`MapMode_BindCargoPanel` `0x14026fae0` builds `MAPMODE_CARGO_PANEL`/`_LIST`/`_SLIDER`/`_CLOSE`/
`_FUEL`/`_GOLD`/`MAPMODE_RP` on first call (two static `Link`s, one instance), and on every call runs
`ObjectList vtable+0x360(list, tree)` and `DefineEditorParts()`.

A row is a **real part object** with a count, built by this exact recipe (the one vanilla uses):

```text
proto = ALL_PARTS->vtable[0xc8](name)      ; ALL_PARTS at 0x143a139f0, name is char*
part  = CopyObject(proto)                  ; 0x1401bfd00
part->vtable[0x80](part, 0)                ; editor place step 1
AssignRandomId(part, 1)                    ; 0x140280840
part->vtable[0x88](part)                   ; editor place step 2
*(u32*)(part+0x7a8) = count
*(u8*)(part+0x7a4)  = 1
*(u8*)(part+0xa39)  = 0
tree->vtable[0x50](tree, part)             ; add child
```

Consequence for the design: **there is no "name + count" row type to mix with parts**. Every row is a
part, so a manifest of held parts needs no second widget, and the "mixed list" risk in the old
handoff does not exist for parts.
The repair-parts row is the only non-part row the design wants, and it has to be a part prototype
whose name reads `PARTS` (not implemented yet).

## A row click, and the reserve

Clicking a row goes through the list widget, not through the part:

```text
ObjectList vtable 0x140361d08 + 0x378 = ObjectList_BuyPart 0x140163000
0x140163010  4C 8B 41 18      MOV R8,[RCX+0xE90]   ; the list's linked node
0x14016301C  49 8B C9         MOV RCX,R9           ; the clicked part
0x14016301F  E8 DC E3 0B 00   CALL Shop_BuyPart
0x140163024  48 8B 17         MOV RDX,[RDI]        ; continuation
```

`GUI_ClickFunc` calls the list's slot `+0x378` with the clicked `Body` and a count (1, or the whole
stack with the modifier) and drops the click when the call returns null.
The mod hooks the single `CALL Shop_BuyPart` (`click.rs`), which every part list uses, and replaces it
with a callback that either consumes the click or forwards the original arguments.

`Shop_RemoveStockItem` is **not** hookable in practice: its only references are `.pdata` unwind
entries (`0x148085080`, `0x14039df80`, `0x14039df90`, `0x140369330`), so it is reached indirectly.

Row identity is a per-bind registry in `panel.rs`: pointer plus `m_oid`, because
`PlayerFleet_UpdatePartStock` frees the previous tree and may reuse the address.
The registry is cleared and refilled on every panel bind.

The reserve (`reserve.rs`) is a `m_oid -> count` map, capped at the held stack. Since v0.1.17 the
interaction is split in two, and it is deliberately one-directional:

- a **manifest row** only adds: left click one, Ctrl+left ten, right click half of what is still
  free (rounded up, so a one-item stack still gets one), Ctrl+right the whole stack;
- a **queue badge** (`badges.rs`) only removes: left one, Ctrl+left ten, right half of what is
  queued, Ctrl+right the whole type.

**Correction 2026-12-14 [code]:** the "whole-stack modifier" does **not** exist for our rows. Both
`CALL [list+0x378]` sites in `GUI_ClickFunc` pass `R8D = 1`; the only branch that passes `m_count`
requires the clicked element to be named `...ED_LIBRARY_INV` with `[0x1439e92c9]` set
(`0x14012ffc6`). So `count != 1` never fires on a cargo manifest row. The engine's "10x straight
into the hold" is a separate branch (`0x14013013c`-`0x140130168`: `INC [part+0x7a8]` up to ten times,
then `Escadra_TransferShopItems`) gated by `R13D == 2` (the mouse button is `R8D = R13D` in the
entry), `[0x1403ef36a] == 0` and `[0x1439e92c9] != 0`; the last is the editor/library flag the
same branch checks for its element name, so it is not the map panel. That is also why the mod
reads Ctrl itself (`GetAsyncKeyState(VK_CONTROL)`, event-time only) instead of inferring a modifier
from `count`.

The button comes from a `GUI_ClickFunc` entry hook
(`0x14012f120`, five stolen bytes `40 55 53 56 57`, resume `0x14012f125`): `GUI_HandleClick` forwards
its mouse button to that function in `R8D` (`1` = left, `2` = right).
It belongs to the selected fleet (`reserve::sync` drops it when the fleet pointer moves, which also
covers a campaign load) and a detach empties it.
A click updates the row's count and the badge grid in place (`panel::refresh_counts`), so the row
shows `held - reserved` without the stock tree being rebuilt (see "The stuck overview tab"). Rows
no longer move: `hold::manifest` is `m_oid`-sorted and stays that way. A fully reserved stack keeps
its row with `0`, so the badge is the only way back off it.

### Resource and plane rows (v0.1.19)

A stock-list row is drawn as a GUI element named `INV_SLOT` (`+0xa40`) whose linked part body is at
`+0xbc0`; the same element is passed to `GUI_ClickFunc` as its `element` argument. In the map-mode
branch, the dispatcher compares the linked part's `m_oid` (`part+0x190`) against the resource ids
`ITEM_HULL`, `ITEM_ARMOR`, `ITEM_FUEL`, `ITEM_AMMO`, `ITEM_LEG`, `ITEM_ENGINES`, `ITEM_GUNS`,
`ITEM_SENSORS`, `ITEM_EXPENDABLES`, `ITEM_CRAFTS`, `ITEM_DEFENCE`, `ITEM_GENERATORS`,
`ITEM_QUARTERS`, `ITEM_EMERGENCY` and the plane ids `CRAFT_LA29`, `CRAFT_T7` (`0x14012f4bc`-
`0x14012f765`, gated on the map-mode byte `0x1403ef368 == 0`) and jumps straight to the function's
`RET` when one matches. This is vanilla behaviour: those rows are the cargo bay's resource bars and
its unready aircraft display (the bay is labelled "aircraft group" in vanilla); clicking a
loadout-less plane must not select it for launch, so vanilla drops the click.

The consequence for the mod was that a manifest row for any of those ids never reached the
`CALL Shop_BuyPart` in `ObjectList_BuyPart` (`0x14016301f`), which was the only row-click hook.
`click.rs::on_click` now checks `INV_SLOT` elements at the `GUI_ClickFunc` entry, reads the linked
part at `+0xbc0`, looks it up in `panel::ROWS`, applies the same reserve arithmetic as `on_buy`, and
swallows the click. Vanilla rows (not in `panel::ROWS`) are still passed to the dispatcher unchanged,
so the vanilla ignore rule remains in force for them.

### Click rebuild and cargo-plane launch menu (v0.1.20)

Hovering a `CRAFT_*` row in the stock list makes `mainMap` call `Gui_BuildBottomMenu(parent, part)`
at `0x14014074a`. For an `INV_SLOT` whose linked part `m_oid` starts with `CRAFT_`, that call builds
the aircraft loadout bottom menu and creates the `LOADOUT_LIST` element. While `LOADOUT_LIST` exists,
the click event itself calls `PlayerFleet_UpdatePartStock` (through `Map_HandleMouseInput`'s
loadout-list branch and `Sound_UpdateMapInstruments`'s `Profile_IsVersionWordSet() && LOADOUT_LIST`
branch at `0x14013ff9e`), which frees the stock tree, rebuilds the panel and destroys `LOADOUT_LIST`.
The ObjectList cell keeps its address, but its linked part `+0xbc0` is cleared or rebound to a new
row by that rebuild before `GUI_ClickFunc` runs, so reading `+0xbc0` there sees `0` or a different
row for the first click after hovering a plane ("the voodoo").

The fix has two parts:

- **Queue at the map mouse entry.** `click.rs` hooks `Map_HandleMouseInput`'s entry (`0x140186ad0`,
  five stolen bytes `48 89 5c 24 10`) and reads `g_pHighlightedGuiElement` (`0x1403c0d58`) *before*
  the map handler can rebuild the panel. If it is an `INV_SLOT` element whose master `+0x88` is
  `MAPMODE_CARGO_LIST` and its linked part is in `panel::ROWS`, the click is queued there (button 1
  left, 2 right) and `(element, button)` is stored in `HANDLED_CLICK`; the following
  `GUI_ClickFunc` call for the same click is swallowed instead of queueing twice.
- **Block the launch menu for hold planes.** The `Gui_BuildBottomMenu` call at `0x14014074a`
  (`e8 d1 d0 0c 00`) is replaced by a detour that returns `1` without calling the original when
  the passed part is in `panel::ROWS` and its `m_oid` starts with `CRAFT_`. Vanilla `CRAFT_*` rows
  (armed flight-deck planes, not in `panel::ROWS`) still open the loadout/launch menu, so planes
  launch only from flight decks.

Probe evidence (2026-12-14): `Map_HandleMouseInput` entry logged the linked part before the rebuild
(`ours=true`), `PlayerFleet_UpdatePartStock` ran between that log and `GUI_ClickFunc`, and
`GUI_ClickFunc` then saw `part 0`; the next click queued normally. Vanilla armed `CRAFT_LA29` rows
logged `ours=false` and correctly did not queue.

## Capacity per `m_oid` (v0.1.17)

The whole chain is event-driven (`PlayerFleet_UpdatePartStock` runs on fleet select, merge, detach,
salvage and map start), so none of it is a per-frame cost:

```text
stock.rs::run
  hold::scan(fleet, settings) walks every ship -> every part -> engine::oid(part)
  settings.carries(oid) decides; scan.cargo_oids collects the carrying oids
  hold::capacity(scan) = settings.capacity(oids)   sums capacity_parts[oid]
  engine::set_capacity(fleet, n)                   writes Escadra+0x410
  overload::remember(fleet, n)                     feeds the speed law
```

- `capacity_parts` in `cargo.json`: a key that is **present** makes that `m_oid` carry cargo, and the
  value is the cells of capacity it adds. The defaults name `MDL_DECK_01` and `MDL_LCARGO_01` at 8
  cells each, which is what the old category bit gave those two blocks.
- Size (`part_cells`) and carrying (`capacity_parts`) are separate questions, so a block can take
  little hold room and still be a hold, and a gun can have a size without carrying anything.
- The old `m_category & 4096` test (`cargo.rs::provides_capacity`) is gone, and with it the test
  install's data hack (`MDL_DECK_01` was `67112960`); that file is back to `67108864`.
- Cost: one `m_oid` read (a `String`) per part instead of a `Stats+0xb0` read. ~490 parts on a
  Sevastopol, at the refresh rate, and the probe already allocated one string per hold part.

## Queue badges (v0.1.18)

A badge is **one** fresh native `Gui` child of the cargo panel per queued type
(`reset::build_element`, i.e. the reset button's recipe): a 110 x 110 plate with the part's 98 x 98
icon art centred in it, all drawn on that single element:

- **The element**: `HF_CARGO_Q0`..`Q9`, rich label `{animation=<Stats.m_icon_name>}`, no text.
- **The plate**: a rounded plate the element already draws; it is **not** the body mesh - setting
  `meshRender (+0x8ec) = 1` with the slot colour replaced the rounded plate with a flat grey square,
  so that field stays off. The badge box is 110 x 110, 12 px larger than the 98 px art, and the rich
  label's origin is the hit box half, so `textShift (+0xdbc/+0xdc0) = +6` puts the art back where it
  was. Whether the rounded plate itself stretches with the box is a play question (it does: the
  user's screenshot showed the larger rounded plate after this build). `Body.ambient` stays 1.0: the
  `{animation=}` cell ignores `Body.scale` but *is* scaled by ambient, which is what an earlier build
  used to grow the art (the user wanted the plate larger, not the art).
- **The caption and amount**: a draw wrapper replaces the element's `Gui_Draw` slot (`+0x238`, via a
  one-time copy of the GUI vtable) and, after the real draw, paints the caption and the queued
  amount with `Font_SetupByName 0x1401a8710` + `Text_DrawRotatedLabel 0x14016eb40` - the calls
  `Gui_RenderElementPass` makes for a stock tile. Screen position comes from `+0x95c/+0x960`
  (written by the transform pass before the draw), alpha from `+0x98c`.
- **Why a wrapper**: one element is one click target, one hover state, one hit box. A rich label is
  a single line and cannot put a caption above and a count in a corner, and separate label elements
  would each be their own clickable child.
- **Geometry**: a part icon's 98 px frame is not the whole tile - its top 28 px are transparent (the
  caption strip) and ~5 px on the sides, so the visible art is the lower part. The art is nudged
  5 px left of the box centre (`ART_NUDGE_X`). The caption block is **centred** in the strip
  (`-35` is the strip centre, `-1` is a deliberate 1 px upward nudge) and flows down with the
  font's own line advance (`@` in the string breaks the line), so a one-row caption sits lower than
  a two-row one. The amount's line top is `+31`, its left edge `-38`, on the art's bottom-left
  corner.
- **Text**: `flash_large_shadow` at scale 1.0 (the stock tile's 8 x 13 glyphs; the first attempt
  scaled it to 0.62 and read as tiny). The caption is `Gui_LookupStringByKey 0x1401ae090` with the
  `m_oid` - the exact lookup the tile pass makes - and its result is the engine's **single-byte font
  glyphs (CP1251 Cyrillic in `0xC0..0xFF`), not UTF-8**; the bytes are passed through raw. A long
  caption breaks at the space nearest its middle with `@`, which `Text_DrawRotatedLabel` treats as a
  line break. A lookup miss falls back to the `m_oid`.
- **The icon**: `Stats.m_icon_name` (`GetStats(part)+0x68`, confirmed at `populateObjects
  0x140282448`, which registers that member), resolved with `ResManager_GetAnimation 0x140170230`
  (`Media_res`) *before* it is used: `{animation=}` with an unknown name bails out silently. A block
  with no icon gets caption + amount on the plate (one log line).
- Ten slots, five per row. Row 0 sits at the reset button's `y`, later rows above it. Types beyond
  ten stay queued and are simply not drawn (one log line); the detach still takes them.
- The grid is rebuilt on every `panel::on_bind`, so every stock refresh follows the queue. A badge is
  reused by identifier while it is a clean child of the panel; a slot that is no longer needed is
  hidden (`+0x48 = 0`), never freed. The pointer registry is rebuilt per bind.
- A click anywhere on the plate is swallowed at the `GUI_ClickFunc` entry hook.
- The overview tab is **not** wired to the badges. It would need the hover path's tooltip source
  (`+0x7c8`) and a part's stats/oid on the element; that is a separate experiment.
- The stock tile itself is drawn by `Gui_RenderElementPass 0x14014f370`'s `INV_SLOT` branch
  (identifier compared literally at `+0xa40`, linked part at `+0xbc0`); a badge could in principle be
  such a slot, but that branch draws its own name/count and needs a linked part body, which is a
  larger change than the wrapper above.

## The stuck overview tab (v0.1.18)

A queue click used to end with `stock::refresh_panel()`, i.e. `PlayerFleet_UpdatePartStock`, which
frees and rebuilds the stock tree. The clicked row is the engine's **hovered body**, and a part's
overview card is closed by that body's own hover-leave (`Body_OnHoverLeave`, vtable slot 37, closes
the panel cached at `+0x9d0`). Freeing the row mid-click leaves the card with no body that can close
it, so it stays until another element's card replaces it.

The fix is to never rebuild the tree for a queue change: `panel::refresh_counts` re-writes each
row's displayed `m_count` (`+0x7a8`, the field the list draws and the vanilla 10x path increments)
from the manifest and the queue, then refreshes the badges in place. A queue change never adds or
removes a row, so nothing else is needed.

## Repair parts: spent by repairs, and they double the speed

The old handoff could not find the consumer because it is passed **by pointer**, not by displacement:

```text
0x14011afb0  LEA R8,[R14+0x478]           ; &escadra->spare_parts
0x14011afbf  MOV RCX,RSI                  ; the part
0x14011afc2  CALL Body_RepairHealthStep   ; 0x14004e4c0
```

Read from `Squadron_UpdateFuelAndAmmo` `0x14011ae30`, the per-fleet map tick, in the repair-queue
loop. `R14` is the fleet (proved by the `CMP [0x143a13eb0],R14` two instructions later, which asks
"is this the player's fleet").

`Body_RepairHealthStep(this, work, spareParts, repairBonus)` - the code and the player's observation
now agree exactly:

```text
step      = min(work, 10.0 * RP)                  ; 0x1403c1284 = 10.0, work = elapsed strategic time
with RP: health += (healthMax/(repair_cost*60)) * 2.0 * bonus * step   ; 0x1403c1288 = 2.0
RP -= step / 10                                   ; spent continuously while repairing
RP == 0: step is 0, that branch adds nothing, and the leftover-work fallback runs
         health += (healthMax/(repair_cost*60)) * bonus * work          ; no 2.0
```

The `2.0` sits only in the RP-limited branch, and the fallback is the same expression without it, so a
fleet with no RP repairs at exactly half the rate - the player-verified 2x (2026-12-13: the same repair
order on the same design takes about twice as long with 0 RP). A partly-filled RP budget throttles the
step and lands between the two rates.

`bonus = m_repair_bonus(+0xb60) * 10.0 * (hardmode ? 1 : 2)` from
`Creature_GetEffectiveRepairBonus 0x14006eeb0` (`0x140352818 = 10.0`; the `Profile+0x165` byte is the
difficulty flag, written by `difficultyToggleCode? 0x1402568eb` and read by `Body_AccumulateRepairCost`
for its 2-or-1 price, **not** an RP flag). `m_repair_bonus` itself is the landing-placement bonus the
tutorial calls `TUTORIAL_REPAIR_BONUS`, reset to 1.0 by `Escadra_ApplyMapModeFields`.

RP comes from two places only: the Petr intercom request (`#INTERCOM_PETR*` ends in
`SCR=...|ASK_REPAIR|PETR=-1`) and salvage (`addSalvageToPlayerInv` `0x1402262c0` adds items and writes
`+0x478`). So a real fleet is often at 0 - which is why the half-rate case matters and why a
detachment must receive its share.

Repairs are also gated on `*(squadron+0x340) != 0` (the surrounding `if`); the same tick calls
`Shipworks_ReturnPendingPurchases` when it is 0. The exact meaning of `+0x340` is unresolved.

## Detach

`Escadra_DetachShips` `0x1402017a0` (callers: `GUI_ClickFunc` at `0x140132371`, `0x140132a38`,
`0x140132e7d`, and `Dialog_ExecuteChoiceActions` at `0x1400b8691`).

- the ships come from GUI elements named `MAPMODE_MISSION_SHIP` (`Gui_FindElements`, `0x1401a9210`):
  - `element+0xc7d` byte = selected
  - `element+0xbc0` = creature pointer
- the fuel share comes from `MAPMODE_MISSION_FUEL` (slider value / 100).
- a new `Escadra` is constructed, named `DETACHMENT`, the selected ships are moved into it, the
  parent's map-mode presentation is copied field by field, then fuel is distributed through
  `Escadra_BurnFuelAcrossMissiles` / `Creature_DistributeFuel`.
- **the new fleet is appended to `Profile.escadras`** and the last entry is the new fleet.
- `Escadra_ClearMapModeFields` is used when the parent is on the ground; otherwise the altitude
  fields are copied directly.
- the hold and `m_spare_parts` are **not** touched: a detachment always leaves with an empty hold and
  zero RP, which is the behaviour the mod fixes.

`Escadra_ClearMapModeFields` `0x1400f9170` / `Escadra_ApplyMapModeFields` `0x1400f92b0` only touch
presentation (sprite scales, altitude, engine flag, thrust slider, per-ship `m_repair_bonus = 1.0`).

`Escadra_MergeAdjacentFleet` `0x1400f8eb0` already moves the hold (each child is `Deserealize`d and
passed to `Shop_ReturnItemToPlayer(this->inventory, item)`) and adds `spareParts`, zeroing the
source's. Merge is the model for the detach split.

### The split this build implements (`detach.rs`)

Two hooks on `Escadra_DetachShips` `0x1402017a0`:

- entry (`48 8B C4 48 89 58 10`, resume `0x1402017a7`, 8 mod 16 so the trampoline pads by 8):
  records `Profile.escadras`'s length;
- its only `RET` (`0x140202005`, `C3 CC CC CC CC`, stack 8 mod 16): if the list grew and the last
  entry carries the detachment flag (`Escadra+0x461`, set by the detach at `0x140201c..`), that
  entry is the new fleet.

The split then:

1. moves the reserved **quantity** of each part type: a whole stack goes through the item's vtable
   `+0x68` (`0x140281080`, "remove me from my master") then `Shop_ReturnItemToPlayer(new->inventory,
   item)` - the pre-detach is **required**, the function refuses an item whose `+0x88` master is still
   set, and a hold child is mastered by its inventory node. A partial quantity is split off with
   `new_part(oid)` + `m_count = take`, pushed through the same transfer, and the source stack is
   shrunk only after the transfer succeeded. The transfer's answer is a bool in **`AL` only**; the
   upper bits of `RAX` are leftovers and must not be tested. Each move is verified against the
   destination's manifest (`hold::count_oid`); a refused whole-stack move is re-added to the parent
   with the node's `vtable+0x50` add-child (a successful move kills the source item via
   `Part_InstantiateFromItem`'s `+0x48`, which is why the rollback checks `+0x48` first);
2. moves `parent_rp * detached_ships / (detached + remaining)` repair parts to the new fleet;
3. re-runs `stock::refresh_panel` for the parent, recomputes both fleets' capacity caches
   (`+0x410` + `overload::remember`) and re-runs `Escadra_RecalculateAggregateStats` on both, so the
   overload law sees the new loads.

Capacity is deliberately **not** checked: the user's rule is "move anyway, overload applies".
`Profile.escadras` is `+0x1f8`/`+0x200` (a 24-byte `CVec`), the last element is `*(end-8)`;
`Get_Profile_` is `0x140292a90`.
The parent is `PLAYER_ESCADRA` (`0x143a13eb0`), because that is the fleet the detach splits.

### Probe result 3 (2026-12-13, build `6E034113`, selection + category source)

- **Plane squadron selection froze the cargo bay** on the previous fleet's hold (see "Map selection").
  Fixed with a fourth hook; the panel is cleared for any non-fleet selection and the player confirmed
  the reset works.
- **Capacity is category bit `4096` only.** A brief per-`m_oid` capacity list was removed at the
  player's request, and a `cargo_categories` mask list was tried and also removed: the data is the
  right place. `MDL_DECK_01` is `67108864` by itself, so decks carry only after the data adds the cargo
  bit. The 1.163 test install now has `m_category=67112960` on the deck.

  **Superseded 2026-12-14 (v0.1.17):** capacity is a config table again (`capacity_parts`), now
  per `m_oid` with the cells as the value, so no game data has to be edited. The deck's
  `m_category` is back to `67108864` in the test install.
- **Bought parts fill the same hold.** The city shop's part purchases go into `m_inventory`, which is
  exactly the hold this panel shows (578 cells of ITEM_*/engines/quarters in the log). Not a bug, but
  it confirms that the shipworks hold and the cargo hold are one container: overload will make
  stockpiling expensive, which is the intended loop.
- **The `UNREADY@AIRCRAFT` row is vanilla.** `PlayerFleet_UpdatePartStock` appends a `CRAFT_UNREADY`
  row for the unready craft count, and the stock list is the game's own take-from-stock list, so it
  can be "bought" like any stock row. Nothing to do with this mod, but it is the row directly above
  the manifest.
- **Detach, merge, salvage and row clicks** behave as recorded above; nothing regressed.

## Native panel children: the failed clone attempt

v0.1.9 added a `RESET` button and eight queued-cargo icons by **cloning** the panel's `MAPMODE_RP`
label (`CopyObject`), attaching the clones to the panel (`panel->vtable+0x50`), renaming them with
`CopyString` on the guid (`+0xa40`), moving them with `setXposYpos` `0x1400520b0` (writes the draw
origin at `+0x128/+0x12c`), setting `clickable` (`+0xca0 = 1`) and their text (`+0xca8`). The click
was taken in the `GUI_ClickFunc` entry hook and the trampoline returned early (`TEST AL,AL` +
conditional `RET`, the hf_engine_blocking pattern).

**This crashed the game on entering or leaving a town.** Two independent faults:

- `FindGuiElement` never found the clones by their new guid, so every panel bind built another button
  (the v0.1.9 log has a `reset button built` line per bind/refresh). The clones are not in the name
  registry the game searches, even though they are children of the panel.
- The clones share their source label's media handle (the copy constructor clears it, then the field
  copy leaves the same pointer), so the map teardown on a town transition frees one handle several
  times.

Reverted in v0.1.10. The correct path is to create a **new** element with the vanilla recipe
(`New(0xe70)`, `GUI_DefaultConstructor 0x14012a910`, parent `vtable+0x50`, then
`Body_ConfigureGuiShell 0x14016a350`), which registers it and owns its media. That call's caller
layout is unusual: width/height and the strings go on the stack (`[rsp+0x20]` width, `[0x28]` height,
`[0x30]` text, `[0x38]` backname, `[0x40]` focus, `[0x48]` use, `[0x50]` font, `[0x58]` scale) while
x/y are `XMM2`/`XMM3`, and the callee reads those stack slots. A Rust call cannot produce that layout
without inline assembly. The strat-map GUI notes promised in `hf_notes` are the intended reference.

The icon source, once an element can be built, is `Stats.m_icon_name` (`GetStats(part)+0x68`), either
through `backname` + `GUI_Load 0x140163110` (unverified for part art) or `SetBackground_`
(`(element, 0, media_name, -1.0f, false, -1)`, writes `Sprite+0x114`; its address is still unknown).

### The fresh-element recipe this build uses (v0.1.11)

Read in Ghidra on 2026-12-13. The missing piece the v0.1.9 attempt did not know:

- **The registration step is `Gui_LoadAndInitElements`.** `Node::add 0x14027f970` and `Body::Add` do
  not register anything. `Body_ConfigureGuiShell 0x14016a350` does, but only indirectly: it ends in
  `CreateShell 0x14004edd0`, whose tail is `CALL [gui->vtable+0x30]` = `Gui_LoadAndInitElements
  0x1401636b0`. That calls `LoadAllGuiElementsIntoGlobal 0x140224ae0`, the only inserter: it accepts
  an element when the class word at `+0x28` is `0x4000f`, the identifier length `+0xa50` is non-zero
  and the registry cell `+0xba8` is zero, then inserts it into `GUI_ELEMENTS` sorted by name and
  stores the list cell at `+0xba8`. The v0.1.9 clones never reached any of that (`CopyObject` +
  `Node::add` only), which is why `FindGuiElement 0x1401a9170` never saw them.
- **`Gui_LoadAndInitElements` also rebuilds the hit box from the mesh.** It runs `Body::calc_angle_cache`
  -> vtable `+0x1f8` = `Body_ComputeMeshBounds 0x140054720`, which writes `+0x218/+0x21c` and the
  centre from `Body.mesh` (`+0x1b8`). A control without a mesh gets a **0 x 0** box and `Gui_Draw`
  reads `size.x`, so the control is invisible. The mesh is a side effect of `CreateShell`:
  `New(0x58)` + `Mesh 0x14027e9e0` stored at `+0x1b8`, then `handleBodyMesh? 0x14001c300` fills a
  polygon and calls `Body_ComputeMeshBounds`. `CreateShell`'s extent/density/vertex-count arguments
  are on the stack, so this build calls the two register-only pieces directly. A 4-gon with the
  native `-1` shortcut uses half-extents `size/sqrt(2)`, so the bounding box equals the requested
  size. **Win64 ABI trap:** a float argument's register is chosen by its **position** (3rd -> XMM2,
  4th -> XMM3), not by a separate float counter; `handleBodyMesh?` is `(body, sides, xDir, yDir)`,
  and adding dummy floats pushes the real extents to the stack (this produced a 0 x 0 box once).
  `Body_UpdateHudMarkers(gui, 1)` sets `+0x910` and the draw markers; `computedOpacity` (`+0x98c`)
  must also be non-zero because `Gui_Draw` builds the text alpha from it.
- `Body::Add` **subtracts the parent's inherited stage** from the child's `+0x8d8` at attach time
  (`param_2->stage -= Body_GetInheritedStage(parent, parent->stage)`), so the desired stage must be
  written **after** the attach. Copying it from a live sibling child of the same panel (`MAPMODE_RP`)
  gives the correct relative value for that panel.
- `Gui_LayoutText 0x1401636d0` takes `(gui, EscadraName* text)` and **owns the string it is given**
  (it frees a heap buffer). The native callers copy `gui->text` with `CopyEscadraName 0x140004d90`
  into a temporary and pass that; passing `&gui->text` directly would free the control's own text.
- `Body_UpdateHudMarkers(gui, 1)` is the marker step (`+0xb0` on a plain `Gui`): it sets the ready
  byte `+0x910` and registers the type-4/type-1 draw markers, using the element's final stage. Native
  GUI builders call `+0xb0(..., 0)` afterwards and depend on the per-frame pass; calling it with
  `1` once at build time makes the new element draw immediately and gives the log a `hudReady` value.

The button (`reset.rs`) is built as:

```text
New(0xe70); GUI_DefaultConstructor 0x14012a910(mem, 0)
EscadraName_AssignFromCStr 0x140015390: identifier, backname/focus/use, font
Body flags: meta 0x8000000000000, gui 1, scalable 0, shakeEnabled 0, renderlines 0, shadow 0,
            ambient 1.0, helpIndex 1, focusable 1, dragable 0, selectable 0, opacity 1.0
mesh: New(0x58); Mesh 0x14027e9e0; gui->mesh(+0x1b8) = mesh
      handleBodyMesh? 0x14001c300(gui, 4, _, _, 80/sqrt2, 54/sqrt2)  ; sets +0x218/+0x21c
setXposYpos 0x1400520b0(gui, [-330, -184])
Gui_LoadAndInitElements 0x1401636b0(gui)        ; registers by name + recomputes the box
panel->vtable[+0x50](panel, gui, 0, 0)          ; Body::Add
stage +0x8d8 / layer +0x1f0 = MAPMODE_RP's values (after the attach); state +0x48 = 2
clickable +0xca0 = 1, textable +0xca2 = 0, focusable +0xa38 = 1
Body_UpdateHudMarkers 0x14002d7b0(gui, 1)       ; +0x910 and draw markers
gui->vtable[+0x88](gui)                         ; GUI::Load
font +0xd88 = "flash_large", fontscale +0xda8 = 1.0, align +0xdb4 = 0, text_shift +0xdbc/+0xdc0 = 0
Gui_LayoutText 0x1401636d0(gui, temporary "{animation=<art>}")   ; the art cell
```

### Where the art is drawn (v0.1.14)

A body sprite of this child is **never drawn**: the sprite pass is the map scene's HUD marker
machinery, and this panel subtree was created after it. `Gui_Draw` is the pass that does paint the
element, and it paints three things: the state mesh (`+0xb78`), the plain text, and the rich label
`Gui.str` (`+0xd08`, length `+0xd18`). The plain text is drawn only while `textable (+0xca2) == 0`
and is empty; the rich label is drawn whenever `+0xd18 != 0` (0x140166833 -> 0x1401671ef, call at
0x14016727f).

**The rich label is scaled by `Body.scale.x (+0x920)` for a non-scalable element.** `Text_DrawRichLabel`
takes `XMM6 = scalable ? +0x988*+0x980 : +0x920` (`0x140169483`) and multiplies every glyph and cell
by `XMM6 * fontScale (+0xda8)`, so `+0x920 == 0` would make the whole label zero-sized. The plain text
path does not read `+0x920`. Measured on the live element it is `1.0/1.0` (the constructor and
`CreateShell` leave it to the `m_scale` property, so this is not guaranteed - the build writes
`1.0/1.0` to keep a fresh element deterministic), and the art is still invisible, so the scale is
**not** this bug.

`Gui.str` is not a string of characters: `Gui_LayoutText` turns markup into cell records. Its
`{animation=NAME}` form is the one that matters here - `Text_ProcessAtDirectives`'s `animation`
branch (inside `Gui_LayoutText`'s directive virtual, GUI vtable `+0x2e0` = `0x140164180`) loads
`NAME` through `loadMediaByName_ 0x140170230`, appends the media object to the element's vector at
`+0xd28`, and emits an inline cell whose width is the animation's own extent (80) and whose
ascent/descent split is `(height - hotspotY) + fontHalf` over `height - that`, i.e. an 80 x 54 cell
with its hotspot at the vertical centre. `Text_DrawRichLabel 0x140169420` then paints the cell.

The cell contract is now read end to end on both sides: the record is `~ 09 <index>>8> <index&0xff>`
(10-byte header then 4 bytes per cell, 14 for one cell), the reader is
`Text_ProcessTildeDirectives 0x140161ae0` **case 9**, and it submits the quad itself with
`Gfx_QuadRenderEx` (alpha from `+0x98c`, scale `g_textBaseScale * ambient (+0xa14)`, centred by
forcing `originX = extentX/2`). Two consequences: **`ambient == 0` makes the rich label invisible
while the plain text stays**, and the glyph loop's budget is `+0xd7c + 1` where `+0xd7c` counts
*glyphs* — cells are submitted inside the directive and do not consume it, so a label may carry
several cells (`+0xd7c == 0` only limits a *glyph* walk to one glyph).
Full page: `docs/RICHLABEL_ANIMATION_CELL.md`.

`Gui_Draw` itself is reached through the HUD marker tables, not by the panel walking its children:
`Hud_MarkerType1Render 0x1402e1140` calls the body's vtable `+0x238` (a type-1 whole-body record),
while a type-4 record only needs `mediaHandle (+0xb78) != 0` and tail-calls `TextGrid_LayoutProjected`
(the state mesh, never text). `Body_UpdateHudMarkers 0x14002d7b0` registers the type-1 record for
every body it visits and recurses through `Node_ChildCallB0` while the parent's state is >= 2, so a
late-built panel subtree is only drawn if that per-frame rebuild reaches the panel. `hudReady
(+0x910)` gates the body's own registration in the per-frame pass (`0x14002d915`), and this build sets
it on the panel and on the button. The diagnostic build also logs `+0x958`, but it is **not a frame
counter**: it prints different garbage on every read while our element and the GOLD sibling print the
*same* value in the same report, so it is written once per frame for both - read it as "was written
this frame", never as a number.

Placement follows from that and is why the box is 80 x 54:

- horizontal: `align (+0xdb4) == 0` means `x = centre - measuredWidth/2`; an 80-wide label in an
  80-wide box starts at the box's left edge;
- vertical: with `gui == 1` and `scalable == 0`, the label's origin is `screen.y - height/2`, i.e.
  the box's top edge, and the single line is exactly one cell tall;
- the cell is drawn at `body scale * font scale`; both are 1.0, so the art is not resized.

The hover and press art come from the same engine event as before: `Gui_ResolveMediaName
0x14016bc70` is called by `Gui_OnHoverEnter` (`backnameFocus`), `Gui_StartElementDrag`
(`backnameUse`) and the restore paths (`backname`). The detour (13 stolen bytes, continuation
`0x14016bc7d`) does not swap a sprite any more: for our element it re-runs `Gui_LayoutText` with
`{animation=<requested name>}` and returns `1`, so the original media lookup is skipped and the
animation never becomes the state mesh. There is no per-frame hook.

`Gui_LayoutText` takes ownership of the name it is passed and tidies it, which is why the markup is
built in the `MARKUP` static (a 32-byte `EscadraName`) and re-assigned before each layout rather than
borrowed from a field.

The state names are therefore the three animations' names, with the English suffix
(`cargo_refresh_reset`, `_hover`, `_click`; `_eng` appended for each). They live in
`Media/Tex/Static9.res` (80 x 54, hotspot 40,27, one frame each) — **an atlas the game already
ships**, which matters: a `Texture` block in a newly added `Media/Tex` file does not yield a usable
animation (the cell draws nothing, silently); see `docs/RICHLABEL_ANIMATION_CELL.md` §0.

**The animation's `rect` size is a layout input, not just art.** `Gui_LayoutText` adds the cell's
`extentX` to the label width (`+0xd70`) and derives the cell's ascent from `extentY - hotspotY`, and
`Text_DrawRichLabel` lays the whole label out from that width (align 0 centres it). A block whose rect
is 10x too big therefore moves the art by hundreds of pixels and makes it 10x too large; the build's
`measured WxH` log line shows it before anything else. That was the whole "pressed button jumps" bug
(2026-12-14): one block had `rect = ...,800,540` / `hotspot = 400,270`. Background and frame art
(v0.1.12/v0.1.13) copied from `setMissionBackground? 0x1402743b0`:

- `SetBackground_` appends the visual sprite (the card used `detachment_button` then
  `button_03_on`). The second argument is the sprite marker id added to the body layer; the float
  `-1.0` is the native default-scale sentinel, and the last two arguments are `asFileName = 0` and
  `insert = -1`. The card canvas hit box is 75x50; sprites draw at their own size.
- The three state names are the element's `backname` (`+0xab8`), `backnameFocus` (`+0xad8`) and
  `backnameUse` (`+0xaf8`). On the vanilla cards these are the `gui_std` / `gui_std_focus` /
  `gui_std_click` **Distortion** meshes; the engine resolves them through `Gui_ResolveMediaName
  0x14016bc70` on its own events: `Gui_OnHoverEnter 0x14012da30` resolves `backnameFocus` on hover
  enter, `Gui_StartElementDrag 0x14012cf20` resolves `backnameUse` on press, and the restore path
  resolves `backname`. Vanilla's sprite family swap (`button_03_on` -> `button_03_check`) is an
  explicit `Gui_SetSpriteAnimation` in the click handler.
- A full **animation** per state is not a native backname type, and a sprite is not drawn here. The
  detour claims the resolve for our element and re-lays the rich label instead (above); the
  element's sprite 0 keeps the base art as a fallback and is not relied on.
- Localized names: the full name gets `_eng` when `coreLanguage (+0x1403c0e1c) != 1` (English;
  `CORE_LANGUAGE` missing or 0 in `Config.ini`), matching `String_AppendEngSuffix 0x1401b20f0`.
- Text is baked into the animation, so the element's text and value strings stay empty and
  `textable` stays 0; the rich label carries only the animation cell.


`HF_CARGO_RESET` is 14 characters, so its identifier stays in the inline SSO buffer; keep invented
names at 15 characters or fewer. The control is attached to the **panel**, not the global root,
so the panel owns it and the town-transition teardown frees it; every panel bind re-scans
`GUI_ELEMENTS` and reuses it only while `+0xba8 != 0`, `+0x48` is 0 or 2, and its master `+0x88`
is that panel. A hidden live instance is shown with `+0x48 = 2`; a dying (`+0x48 == 1`) or
foreign-parented one is abandoned, never re-added.

The click travels through the existing `GUI_ClickFunc` entry hook, which now uses the 26-byte
`hf_ally` trampoline (the stolen bytes are position independent) and a `bool` callback: a left click
on the identifier clears the reserve through `reserve::clear` and re-runs
`stock::refresh_panel`, then returns `1` so the original is skipped and the map does not also act on
it. `GUI_HandleClick` ignores the return value, so swallowing is safe.

### Switch sounds (v0.1.16, awaiting play check)

The three state resolves are also the button's sound events, so no extra hook is needed: the
`Gui_ResolveMediaName` detour plays the same sounds the fleet-selection cards play, through
`playSFXSound 0x1402e30e0` on channel `0xb` with the global owner `[0x147fc6f88]`: `switch_on` at
volume 10.0 on hover enter, `switch_off` at 10.0 on leave, `switch_press` at 80.0 on a press. Those
are the native call sites' own values (`mainMap 0x140141076`, `miscLabelsIntelBadges 0x140143a91`,
`GUI_ClickFunc 0x140133cd8`; the volumes are the constants `0x140352818` = 10.0 and `0x140354854` =
80.0, the pitch `0x1403524d8` = 1.0).

A one-word state machine (`0` none / `1` hover / `2` pressed) keeps it to one sound per transition:
`pressed -> hover` (the release, which re-resolves the hover art while the cursor is still on the
button) is silent, and repeated resolves of the same state are silent. The state is reset on build
and on every panel bind so re-showing the button cannot fire a stray `switch_off`.

`playSFXSound` takes 13 arguments with `volume` in `XMM3` (4th position) and `pitch` on the stack
(5th), which is why the Rust declaration lists them in that order; everything after `pitch` is zero
(the natives pass `0` pointers, `false` flags and a `0.0` pan). Calling it from ordinary Rust is
safe - the stack-argument trap only applies to replaying a stolen prologue from a trampoline.

## The hold's plumbing

- `Escadra_TransferShopItems` `0x1400f8d90` is a thunk:
  `MOV RCX,[RCX+0x520]; JMP Shop_ReturnItemToPlayer`.
- `Shop_ReturnItemToPlayer(dest, item)` `0x140232600` requires the item to be **detached**
  (`+0x88 == 0`), otherwise it returns false and does nothing. It destroys a mounted/dropped part
  (state word `+0x48` non-zero with logic `+0x3c4 == 0x38e`), destroys a part whose
  `m_category & 0x40` is set, and otherwise sets health to max and calls
  `TransferShopItemToPlayer(Part_InstantiateFromItem(item), dest, 0, 1.0)`. The return value is a
  **bool in `AL` only** - 0x14023263a is `XOR AL,AL` - so the upper bits of `RAX` are leftovers.
- The detach is `item->vtable+0x68` (`0x140281080`): load `[item+0x88]`, tail-call
  `master->vtable+0x60`, which is `Node::Node_remove 0x140280dc0` (unlink the cell, clear the child's
  master link). `Escadra_MergeAdjacentFleet` does this before every transfer, which is the proof that
  `Shop_ReturnItemToPlayer` alone is not enough.
- `Part_InstantiateFromItem(item)` `0x14024c740` rebuilds a part from the item's Stats resource name
  and sets its `m_count` to `resources(item) * item->count`. If the item's Stats has no resource
  entries it hands the item itself back untouched. The `ALL_PARTS` prototype carries a placeholder
  count (999 for the AK100), which is why an item copied from the library must have `m_count` set
  explicitly.
- `TransferShopItemToPlayer(part, dest, ctx, price_scale)` `0x1402219a0` walks `dest`'s children for
  the same `(m_oid, isBlueprint, contamination)` and **adds to that stack's count**, otherwise it
  detaches the part and appends it. When `dest` is the world-trade node it also pays the player
  `value * count * price_scale` and plays `sold_01`. The hold path always takes the merge/append
  branch, never the payment branch.
- `TransferShopItemToPlayer` `0x1402219a0`, `Part_InstantiateFromItem` `0x14024c740`.
- `Escadra_DestroyAndSelectNextFleet` `0x1400f9090` NULLs `+0x520`: every hold access is null-checked.

This is the path this build's probe uses, and the path the detach split and the capture transfer
should use.

## Overload

`Escadra_RecalculateAggregateStats` `0x14011b450` is the single writer of fleet speed:

```text
+0x494 = min member airspeed                       (slowest ship)
speed  = +0x494 * +0x464                          ; +0x464 is a speed multiplier
speed *= powf(clamp(+0x168/9000, 0, 1), 1/3)      ; altitude factor
+0x4a8 = sum (speed    / ship airspeed) * ship fuel_need_cr
+0x4b0 = sum (max(speed,25) / ship airspeed) * ship fuel_need_cr
+0x4b8 = (fuel_total / fuel_need) * min airspeed
```

The law is applied at the function's **only** `RET` (`0x14011b9f4`): speed `+0x158` `*= factor`, and
`+0x4a8` / `+0x4b0` (doubles) and `+0x4b8` (float) `/= factor`, so a loaded fleet is slower *and*
thirstier per km. `factor = clamp(capacity / cargo, overload_floor, 1)`.

Two hooks, because the `RET` has no live register holding the fleet:

- entry `0x14011b450` (8 stolen bytes, resume `0x14011b458`) stores `RCX` (the fleet) in a static;
- `RET` `0x14011b9f4` (5 stolen bytes `C3 CC CC CC CC` - the `RET` plus padding) runs the callback
  and returns. At the `RET` the stack is **8 mod 16** (the function's `ADD RSP,0x70; POP RSI` are
  already done), so the trampoline pads by 8 for the call, exactly like a function entry.

Capacity is expensive (every part of every ship) and the recalc also runs for AI fleets, so the hook
does not compute it: `PlayerFleet_UpdatePartStock` already does, and records it in
`overload::remember`. A fleet with no recorded capacity is left vanilla. `apply_overload` turns the
whole law off.

`+0x410` has **no reader at all** in 1.163: the only writers are `Escadra_InitBaseFields` (0),
`Escadra_CopyFrom`, `Escadra_RegisterProperties` and `Prologue_SpawnTradeConvoys` (sets 5). Repurposing
it as the capacity cache is safe. The spawned trade convoys are the 30 fleets with
`m_goods_capacity=5` in the save.

## Prizes and trade convoys

- `m_prize` = `Creature+0xc19`, set by name for `Pollux`/`Kadesh Mk1` in
  `Ship_LoadSeriaAndMarkPrize` `0x1401b08a0`, or by the spawn argument of
  `Ship_CloneDesignAndInit` `0x140209b00`.
- The auto-sell is `UpdateStrategicFleet`: when a fleet is at a location (`R15 != 0`) and
  `[0x147fc6fca] == 0`, it calls `Gui_ShowSellPrizeDialog` `0x1401bb920` (`CALL` at `0x140115e1e`),
  which walks `fleet+0x100`, sells every ship whose `+0xc19` is set, and shows `SELL_PRIZE`.
- Clearing the byte on capture removes the ship from that dialog, from the pre-combat prize lists
  (`Precombat_SplitFleetIntoReserveLists`), and from the AI's "do not shoot" checks - a real decision,
  not just a UI tweak.
- `Prologue_SpawnTradeConvoys` `0x14028fec0`, `Fleet_SpawnTradeConvoy` `0x140208660`,
  `Fleet_CreateEscadraFromShips` `0x1401c7060`.

## Open questions

1. **Hold reload** (the probe exists for this): load the slot whose save already contains the part
   with `insert_test_part` still set - the log must say `the hold already contains`, not
   `probe inserted`. Then check the shipworks hold list accepts the item (ordering, counts).
2. **Panel rows**: answered - a prototype-copy row renders next to the vanilla stock rows.
3. **Mesh footprint** (capacity unit): read the part prototype's Mesh child extents and map them to
   3.5 m cells; spot-check `MDL_ARMOR2X1_01`, `MDL_LCARGO_01`, a gun and an engine. Until then,
   `part_cells` in the config is the only size source.
4. **The repair-parts 2x is resolved** (see above): step cap + the `2.0` constant in the RP branch.
   The split is proportional to the ship count (`detach.rs`); round-up was not chosen because a
   float needs no rounding and the parent keeps the exact remainder.
5. **Which fuel field the map tick decrements**: `+0x4a8`, `+0x4b0` or `+0x4b8`. Only one needs the
   overload division.
6. **Capture**: where a captured prize actually joins the fleet (the script path in
   `SomethingWithLevelSerias` `0x1402ac970` is 117 KB; two `Gui_ShowSellPrizeDialog` calls sit at
   `0x1402befb9` and `0x1402c137c`). Needed before the "hold moves to the capturing fleet" rule.
7. **`squadron+0x340`**: what gates the repair tick and `Shipworks_ReturnPendingPurchases`.
8. **Part menu**: reuse `highfleet-qol/src/part_menus.rs` for the `+1/+10/+100` hover popup. The row's
   `dragable` flag (`+0xa39`) is what decides whether the vanilla editor pick-up reacts, so the menu
   can leave it clear and interpret the click itself.
9. **Reserve marker**: answered in v0.1.17 - the queue is drawn as icon badges next to the reset
   button (`badges.rs`), built the same way as the reset button, with the count as rich-label
   glyphs. A fully queued type still keeps its row with `0`, so the badge is the only release path.

## Traps kept from the design

- `Escadra+0x100` is the ship list, `+0x520` the hold; `+0x248` is a third, separate list.
- A `CVec<Link>` yields the object at **link+0x8**, not at link+0.
- `MapMode_BindCargoPanel` has static `Link`s: rebind the list, never re-create the panel, and do not
  leak the tree (`PlayerFleet_UpdatePartStock` frees the previous one).
- Row objects are the *prototype copy*; never insert a generic `Node` into the hold, because
  `Shipworks_RebuildSortedParts` and `Escadra_MergeAdjacentFleet` call part vtable slots on children.
- The trampoline alignment rule: a function entry is 8 mod 16 (pad by 8 for the callback), a
  mid-function call site is 0 mod 16 (do not pad).
- Repair parts are per fleet, and they are a *speed* budget: a detachment with 0 RP still repairs, at
  half rate, and pays for nothing. Do not "fix" that in the detach split by leaving RP behind.

## Address table

| name | address |
|---|---|
| `PLAYER_ESCADRA` | `0x143a13eb0` |
| `ALL_PARTS` | `0x143a139f0` |
| `Get_Profile_` | `0x140292a90` |
| stock tree | `0x143a2bf88` |
| `PlayerFleet_UpdatePartStock` | `0x140270cd0` |
| `MapMode_BindCargoPanel` | `0x14026fae0` |
| `ObjectList` vtable | `0x140361d08` |
| `ObjectList_BuyPart` | `0x140163000` |
| `Shop_BuyPart` | `0x140221400` |
| `Escadra_RecalculateAggregateStats` | `0x14011b450` |
| `Squadron_UpdateFuelAndAmmo` | `0x14011ae30` |
| `Body_RepairHealthStep` | `0x14004e4c0` |
| `Creature_GetEffectiveRepairBonus` | `0x14006eeb0` |
| `Escadra_DetachShips` | `0x1402017a0` |
| `Escadra_MergeAdjacentFleet` | `0x1400f8eb0` |
| `Escadra_TransferShopItems` | `0x1400f8d90` |
| `Shop_ReturnItemToPlayer` | `0x140232600` |
| `Body` vtable `+0x68` (`detach from master`) | `0x140281080` |
| `Node::Node_remove` | `0x140280dc0` |
| `TransferShopItemToPlayer` | `0x1402219a0` |
| `Part_InstantiateFromItem` | `0x14024c740` |
| `CopyObject` | `0x1401bfd00` |
| `AssignRandomId` | `0x140280840` |
| `GetStats` | `0x140281e00` |
| `Gui_ShowSellPrizeDialog` | `0x1401bb920` |
| `Prologue_SpawnTradeConvoys` | `0x14028fec0` |
| `Fleet_SpawnTradeConvoy` | `0x140208660` |
| `Gui_Draw` (vtable `+0x238`) | `0x140166420` |
| `Gui_LayoutText` (vtable `+0x2d8`) | `0x1401636d0` |
| rich-label directive handler (vtable `+0x2e0`) | `0x140164180` |
| `Text_DrawRichLabel` | `0x140169420` |
| `loadMediaByName_` | `0x140170230` |
| `Media_res` | `0x143a119e8` |
| `Gui_ResolveMediaName` | `0x14016bc70` |
| `EscadraName_AssignFromCStr` | `0x140015390` |
| `CopyEscadraName` | `0x140004d90` |
| `EscadraName` tidy/free helper | `0x140006d70` |
| `Gui_LookupStringByKey` (localized caption by `m_oid`) | `0x1401ae090` |
| `Font_SetupByName(name, scale, blend, colour)` | `0x1401a8710` |
| `Text_DrawRotatedLabel(font, x, y, align, text, outW, outH, shadow, angle)` | `0x14016eb40` |
| `Body_ClosePartInfoPanel` (vtable slot 37 calls it) | `0x14004bba0` |
| `Gui_RenderElementPass` (draws the stock tile) | `0x14014f370` |
| `Hud_MarkerType1Render` (calls `Gui_Draw`) | `0x1402e1140` |
| `Body_UpdateHudMarkers` | `0x14002d7b0` |
| `Node_ChildCallB0` | `0x140280010` |
| HUD marker table / counts | `0x143faa680` / `0x143a51160` |

