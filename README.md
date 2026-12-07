# FM Studio (skeleton)

Librarian for Yamaha DX7-format synths, starting with the **TX7**. This is the first skeleton,
forked from the CZ-101 Studio code. It talks to the synth, captures dumps, and shows what's in them.
It does not decode or edit voices yet.

## What works now

- Ports, connect/disconnect, status line (same as the CZ app)
- **Request** a 32-voice bank or a single voice (`F0 43 2n 09 F7` / `F0 43 2n 00 F7`)
- Reassembles dumps that arrive in chunks, and ignores Active Sensing (DX-family synths send it constantly)
- Shows the message type, size, channel, **checksum OK/BAD**, and the **voice names**
- **Library:** press **Add to library** after a capture or **Open .syx**; every voice is kept as its original
  128 packed bytes, grouped by bank (collapsible, searchable) and auto-saved to disk
- **Voice view** (read-only): algorithm, feedback, LFO, transpose, pitch EG and a table of all six operators
- **Export** the selected voice (163-byte `.syx`) or a 32-voice group as a bank (4,104-byte `.syx`)
- **Send bank to synth:** sends a 32-voice group (4,104 bytes) after a confirmation, then reads the bank back and
  compares it with what was sent
- Re-adding an identical bank is detected; a different bank with the same name becomes `name (2)`

## What is verified, and what is not

Verified against a real TX7 bank and single-voice dump: header, checksum, voice names, the packed
layout (the single voice equals bank voice 9 after unpacking), pack/unpack is byte-identical for all 32
voices, and the exporters rebuild both original files byte for byte.

**Not verified:** what each parameter *means* in the voice view (check it against the synth's own
display), and the automatic **read-back check** after a send. A bank sent from the app has been confirmed by ear on a
TX7 (through a MIDI switch); the read-back comparison itself is not yet confirmed on hardware.

## Set it up

### Option A: copy the CZ project (easiest)

1. Copy the CZ-101 Studio project folder to a new folder.
2. Replace these files with the ones here:
   `index.html`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/Cargo.toml`,
   `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`.
3. In `package.json` (and `package-lock.json`), change the `name` to `fm-studio`.
4. Delete `src-tauri/target` so nothing stale is reused.
5. `npm install`, then `npm run tauri dev`.

### Option B: fresh scaffold

Follow the "Starting from scratch" steps in the CZ project's README, using the files here.

## Changing the name

The app name appears in `tauri.conf.json` (`productName`, `identifier`, window `title`),
`src-tauri/Cargo.toml` (`name`, lib `name`), `src-tauri/src/main.rs` (`fm_studio_lib`), and
`APP_NAME` in `lib.rs`.

## On the synth (TX7)

Set SYS INFO to AVAILABLE, and turn memory protect off if it doesn't answer. Check the manual for
the exact steps. The TX7 transmits on MIDI channel 1.

## Sending a bank

1. On the synth: memory protect **OFF**, SYS INFO **AVAILABLE**, and the receive channel equal to the
   "Device channel" box in the app. Check the manual for the exact steps.
2. Back up first: request the current bank and **Add to library** (or Save as .syx).
3. Select a voice in a 32-voice group, press **Send bank to synth…**, confirm.
4. With "verify by reading back" ticked, the app waits a few seconds, requests the bank (up to 3 times,
   because the synth can be busy storing) and compares. A synth may clear bits the format doesn't use,
   so differences there are reported separately.
5. **Verify bank on synth** does the same comparison at any time, read-only: use it if the automatic
   check timed out, or to see whether a library group matches what is in the synth.

If the read-back shows no change at all, memory protect or the receive channel is the likely cause.
The **● IN** light in the connection bar glows while anything arrives on the MIDI input. DX-family synths normally
send Active Sensing about three times a second, so a dark light with the synth switched on points at the cable
from the synth's MIDI OUT. To test the return path without a request, start a bulk transmit from the synth's
front panel and watch for the bank in the app.

If nothing arrives at all (no sound change, no read-back), work through this list: the position of any MIDI
switch between the Mac and the synth, SYS INFO available and memory protect off (check whether they survive
a power cycle), the channel, and the cables. **Play test note** is a harmless check that the Mac can reach
the synth. If it never answers but the sounds did arrive, try again a few seconds later, and check that
**Request 32-voice bank** works through whatever is between the Mac and the synth (e.g. a MIDI switch).

## Next milestones

1. Check the voice view against the synth's display (algorithm, operator levels, ratios, LFO)
2. Send a single voice to the synth's edit buffer
3. Voice editor (6 operators, 32 algorithms) and live parameter changes
