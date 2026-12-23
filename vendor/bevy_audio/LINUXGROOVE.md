# bevy_audio 0.20.1, with one local change

`src/audio_output.rs` plays everything the game makes through a mixer of its own, which the
device's mixer plays through a `Tap`, and `tap_start()` / `tap_stop()` (exported in `lib.rs`)
copy that mix to a receiver while a recording is running. Nothing else differs from
crates.io's bevy_audio 0.20.1 (MIT OR Apache-2.0, see the license files). Used by
`record.rs` so a film carries the game's sound. Drop this copy when Bevy offers a tap.
