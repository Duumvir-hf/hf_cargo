# hf_cargo v0.1.0

Steam 1.163. Drop `Modloader/` into the game folder.

Restores the scrapped strategic-map cargo bay as a per-fleet hold of real ship parts, with a real capacity and the overload law.
Adds manifest rows to the cargo panel, click-to-queue quantities, queue badges next to a reset button, and moves the queued quantities and a ship-count share of repair parts when detaching a fleet.
Cargo planes in the hold cannot open the launch menu; armed flight-deck planes keep it.

## Artifacts

| file | sha256 |
|---|---|
| `hf_cargo.dll` | `D3DA45F6DF7880BA71375F1CE26591DB6873D62BC4D9FA321CD96692E03D64AD` |
| `cargo.json` | `CBC9FD4BAE43F8364496EE348C26705600B80E585387E5FDDCBD881135471123` |
| `hf_cargo-v0.1.0.zip` | `8179C840088674DED40834CDB43A0FDF3A7C101A0540D26A84A43AF7376783DD` |

The shipped `cargo.json` includes custom `part_cells` for `MDL_COMBRIDGE_01`, `MDL_FERMA2X2_01`, `MDL_FERMA2X1_01`, `MDL_HARD2X2_01` and `MDL_HARD2X1_01`.
`verbose_logging: false` keeps normal logs to startup, capacity changes, detach results, warnings and errors.

- 64 tests.
- Steam 1.163 only.
