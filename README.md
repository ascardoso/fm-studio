# FM Studio

A librarian for Yamaha DX7-format synths, starting with the **TX7**. It is a small desktop app built with
[Tauri 2](https://tauri.app) (Rust backend, single-file HTML/JS frontend). It talks to the synth over MIDI,
captures SysEx dumps, keeps a voice library on disk, lets you build new 32-voice banks from single voices,
and sends banks back to the synth.

It does not edit individual voice parameters yet.

## Features

- **MIDI connection:** choose output and input ports, connect and disconnect, live status, and an input activity light.
- **Capture:** request a 32-voice bank or a single voice from the synth. Chunked dumps are reassembled, and Active Sensing is ignored.
- **Dump analysis:** message type, size, channel, checksum OK/BAD, and voice names.
- **Library:** every voice is stored as its original 128 packed bytes, grouped by bank, searchable, and auto-saved.
- **Voice view (read-only):** algorithm, feedback, LFO, transpose, pitch EG, and a table of all six operators.
- **Bank builder:** assemble a 32-voice bank from single voices (see below).
- **Export:** a single voice as a 163-byte `.syx`, or a 32-voice group as a 4,104-byte bank `.syx`.
- **Send bank to synth:** sends a 32-voice group after a confirmation, then optionally reads the bank back and compares it.
- **Verify bank on synth:** read-only comparison of a library group against what is in the synth.

## Bank builder

The builder is a card with 32 numbered slots.

1. Select a slot, select a voice in the library, press **Put voice in slot**. The selection then moves to the next slot.
2. **Add voice** puts the library voice into the first empty slot instead.
3. **Move up / Move down** swap the selected slot with its neighbour. **Clear slot** empties it.
4. **Fill empty with INIT VOICE** fills unused slots with a standard init voice.
5. **Load selected group** copies an existing library group into the builder so you can edit or reorder it.
6. **Save as bank in library** needs all 32 slots filled. It creates a normal library group, so Export bank, Send bank to synth, and Verify bank work on it.

Slots hold copies of the voices, so deleting a library group does not change a bank you are building. The builder is
saved together with the library. Saving an identical bank twice is detected; a changed bank with the same name becomes `name (2)`.

Single voices captured with **Request single voice** and added to the library appear as 1-voice groups, ready to use as slot sources.

## Verification status

Checked against a real TX7 bank and single-voice dump: header, checksum, voice names, the packed layout, and byte-identical
pack/unpack of all 32 voices. The exporters rebuild both original files byte for byte. A bank sent from the app has been
confirmed by ear on a TX7 (through a MIDI switch).

Not verified on hardware:
- What each parameter **means** in the voice view. Compare it with the synth's own display.
- The automatic **read-back check** after a send.
- The **INIT VOICE** used by the bank builder. It is built from the usual init values and passes pack/unpack and checksum tests in software.
- The bank builder itself has been tested in a simulated browser, not yet in the Tauri app.

## Requirements

- Node.js and npm
- Rust 1.85 or newer (the crate uses edition 2024)
- Tauri's platform prerequisites (on macOS, the Xcode command line tools). See <https://tauri.app/start/prerequisites/>
- A DX7-format synth with MIDI in and out, or just the app to work on `.syx` files

## Set up

### Option A: fresh scaffold

1. Create a project: `npm create tauri-app@latest fm-studio` (choose the **Vanilla** template with **JavaScript**).
2. Replace these files with the ones from this project:
   `index.html`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/Cargo.toml`,
   `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`.
3. Make sure `package.json` has the name `fm-studio`. The scaffold's own `src/` folder is not used, because `index.html` is self-contained.
4. `npm install`, then `npm run tauri dev`.

### Option B: copy an existing Tauri project

Copy the folder, replace the files listed above, change the `name` in `package.json` and `package-lock.json`,
delete `src-tauri/target`, then `npm install` and `npm run tauri dev`.

### Build

`npm run tauri build` produces an installable app.

## On the synth (TX7)

- Set **SYS INFO** to **AVAILABLE**.
- Turn **memory protect** off before sending a bank, or if the synth does not answer requests.
- The receive channel must equal the **Device channel** box in the app. The TX7 transmits on channel 1.
- Check the synth's manual for the exact button sequences.

## Sending a bank

1. Back up first: request the current bank and **Add to library**.
2. Select a voice in a 32-voice group and press **Send bank to synth…**, then confirm. This overwrites all 32 voices in the synth.
3. With "verify by reading back" ticked, the app waits a few seconds, requests the bank (up to 3 times, since the synth can be busy storing), and compares. A synth may clear bits the format does not use, so differences there are reported separately.
4. **Verify bank on synth** repeats the comparison at any time without sending anything.

## Troubleshooting

- **No change at all after a send:** memory protect or the receive channel is the likely cause.
- **The ● IN light stays dark** with the synth on: check the cable from the synth's MIDI OUT. DX-family synths normally send Active Sensing about three times a second.
- **Nothing arrives:** check any MIDI switch between the computer and the synth, SYS INFO and memory protect (and whether they survive a power cycle), the channel, and the cables. **Play test note** checks that the computer can reach the synth.
- To test the return path, start a bulk transmit from the synth's front panel and watch for the bank in the app.

## Where data is stored

The library is saved automatically as `library.json` (with one `library.json.bak` backup) in the app's data folder, for example
`~/Library/Application Support/com.local.fm-studio/` on macOS. It is not inside the project folder.

## Project layout

```
index.html                    UI and all frontend logic (DX7 codec, library, bank builder, send/verify)
src-tauri/
  Cargo.toml                  Rust dependencies (tauri, midir, serde, dialog and opener plugins)
  tauri.conf.json             App name, identifier, window settings
  capabilities/default.json   Permissions for the main window
  src/lib.rs                  MIDI ports and I/O, library save/load, .syx file read/write commands
  src/main.rs                 Entry point
```

## Git

Use the standard Tauri ignore files: a root `.gitignore` covering `node_modules`, `dist`, logs and editor files, and
`src-tauri/.gitignore` covering `/target/` and `/gen/schemas`. Commit `package-lock.json`, `Cargo.lock` and `src-tauri/icons/`.

## Changing the name

The app name appears in `tauri.conf.json` (`productName`, `identifier`, window `title`), `src-tauri/Cargo.toml`
(`name`, lib `name`), `src-tauri/src/main.rs` (`fm_studio_lib`), and `APP_NAME` in `lib.rs`.

## Next milestones

1. Check the voice view against the synth's display (algorithm, operator levels, ratios, LFO).
2. Edit voice names.
3. Send a single voice to the synth's edit buffer.
4. Voice editor (6 operators, 32 algorithms) and live parameter changes.
