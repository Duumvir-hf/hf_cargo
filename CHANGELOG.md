# Changelog

## v0.1.0 - 2026-12-14

- First public release of `hf_cargo`.
- Restores the scrapped strategic-map cargo bay as a per-fleet hold of real ship parts.
- Computes fleet capacity from configured cargo blocks and caches it in `Escadra+0x410`.
- Applies the overload law to fleet speed and fuel burn.
- Adds manifest rows to `MAPMODE_CARGO_PANEL`, with click-to-queue quantities and a fully queued row kept at `0`.
- Adds queue badges next to the reset button; clicking a badge un-queues that part type.
- Adds a `RESET` button that clears the queue.
- Moves queued quantities and a ship-count share of repair parts when detaching a fleet.
- Blocks cargo-plane manifest rows from opening the aircraft launch menu while armed flight-deck planes keep it.
- Moves interaction/diagnostic logging behind `verbose_logging`.
- Plays the stock `button_01` sound on manifest-row and queue-badge interactions.
- 64 tests.
- DLL `D3DA45F6DF7880BA71375F1CE26591DB6873D62BC4D9FA321CD96692E03D64AD` (521 216 B).
- Config `cargo.json` `CBC9FD4BAE43F8364496EE348C26705600B80E585387E5FDDCBD881135471123` (349 B).
