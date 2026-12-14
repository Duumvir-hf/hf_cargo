# hf_cargo

Restores the scrapped strategic-map cargo bay of HighFleet as a per-fleet hold of real ship parts.

## What works in this build

- The selected fleet's capacity is computed from its cargo blocks and cached in the field the cut system already serialized, so it saves and loads without a migration.
- `MAPMODE_CARGO_PANEL` lists the hold: one row per part id with its count, next to the vanilla aircraft stock rows.
- The overload law is applied: a fleet over its capacity moves at `capacity/cargo` speed and burns proportionally more fuel per km, with `overload_floor` as the lowest factor.
- Click a manifest row with the left button to queue one more of that part type for the next detach, `Ctrl`+left for ten, right for half of what is still free, `Ctrl`+right for the whole stack.
  A queued type's number counts down (`held - queued`) and its icon appears as a badge next to the reset button.
  A fully queued stack shows `0` but keeps its row.
- The queue badges are the way back: left click un-queues one, `Ctrl`+left ten, right half of what is queued, `Ctrl`+right the whole type.
- A `RESET` button on the panel clears the whole queue and rebuilds the list.
- Detaching moves the queued quantities and a ship-count share of the repair parts into the new fleet.
  The new fleet may end up over its capacity; it is not blocked, the overload law applies.
- `apply_overload: false` disables the law without touching the rest.
- `split_repair_parts: false` leaves all repair parts on the parent.

## What is not in this build

- A row menu (hover `+1/+10/+100`), capacity gauges and sorting.
- More than ten queued types on screen: the rest stay queued but get no badge.
- Trade convoys carrying part presets, and the prize capture transfer.

## Install

Copy `hf_cargo.dll` into `Modloader/mods` and `cargo.json` into `Modloader/config`.

Steam 1.163 only.
One sentence per line in this file, per house style.

## Capacity

Capacity is measured in cells, where one cell is one 3.5 m block length.
A part with a `part_cells` entry takes that many cells; every other part takes `default_part_cells`.
Which blocks *give* capacity is its own table, `capacity_parts`: a key that is present makes that part id carry, and its value is the cells it adds.
Size and carrying are separate, so a block can take little hold room and still be a hold.
The defaults give `MDL_DECK_01` and `MDL_LCARGO_01` 8 cells each; add a part id to give another block cargo space.
The shipped config also sets `part_cells` for `MDL_COMBRIDGE_01`, `MDL_FERMA2X2_01`, `MDL_FERMA2X1_01`, `MDL_HARD2X2_01` and `MDL_HARD2X1_01`.
`capacity_base` is added to every fleet.
Until the mesh-footprint reader exists, `part_cells` is the only way to size a part.

## The probe

Set `insert_test_part` in `Modloader/config/cargo.json` to a part id such as `MDL_ARMOR2X1_01` and load a campaign.
The mod puts one such part into the selected fleet's hold once, then logs the manifest.
Clear the key afterwards.

`verbose_logging` enables diagnostic logs: the capacity, manifest and overload factor on every panel refresh, queue/badge/reset interactions, and reset-button diagnostics.
Normal logging keeps only startup, warnings and errors.
