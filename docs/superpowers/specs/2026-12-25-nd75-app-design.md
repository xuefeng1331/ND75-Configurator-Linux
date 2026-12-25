# ND75 app: design

Date: 2026-12-25. Status: draft, waiting for the user's approval.

## Why

The user owns a Chilkey ND75 keyboard (USB `36b5:2ba7`, "SONiX ND75"). Its only
configuration tool is the website https://nd75.chilkey.com/ (WebHID). The user is on
Linux (CachyOS, Hyprland with their own YukiShell) and wants a native Rust app that does
what the website does, so the keyboard can be set up from Linux. They have nothing to
change right now: the goal is having the tool, with everything the website offers.

## Goals

- A desktop app, written in Rust, that does what the website does for the ND75:
  - change what each key does, on the Main layer and the Fn layer
  - lighting: effect, colour (or multicolour), brightness, speed, direction
  - macros: record keystrokes with delays, assign a macro to a key
  - screen: upload a PNG, JPG or GIF (135×240, at most 60 frames) to the keyboard's screen
  - set the keyboard's clock to the PC's time
  - reset keys to factory defaults
  - saved setups ("Keyboard profile" on the website): up to a few named keymaps kept
    by the app, plus export and import to a file
- Layout A from the mockup (`2026-12-25-layout-mockup.html`, option A): pages listed
  down the left, the keyboard drawing in the middle, settings for the selected thing on
  the right, a status bar at the bottom with unsaved changes and Save to keyboard.
- Works on the user's machine as a normal user once a udev rule is installed.

## Non-goals

- Knob settings. The website's code has knob text left over from shared code, but its
  ND75 pages never show it and there is no knob command in its protocol. (The first
  message to the user listed a knob; this was wrong and is dropped. Mockup A's Knob page
  is removed.)
- Firmware updates. The website has none.
- The website's Korean firmware variant ("Korea"; the user's keyboard reports "Norm").
  Only the Norm key table is needed.
- Chinese/other languages. English only.
- Other keyboards, Windows, macOS.
- Reading the keyboard's clock (no such command is known), so the Screen page cannot say
  how far off the clock is; it only offers Sync clock.

## Anti-goals

- Bricking or scrambling the keyboard. Nothing may be written to the keyboard until reads
  are verified on the real device, and every write must be one the website itself sends.
- Silent writes. Key changes are written only on Save to keyboard. (Exception, same as
  the website: lighting changes apply live, because that is how you judge them.)
- Looking like the website (its logo, Chilkey branding) or like a generic dark template.
  Use the mockup's look: blue-graphite desk background, two-tone keycaps, teal for
  selection, amber for unsaved changes, Barlow / Barlow Semi Condensed (OFL, bundled).

## Constraints

- Rust, iced 0.14 (same as the user's Spindle and YukiFiles apps in `~/YukiApp/`).
- The keyboard's hidraw nodes are `root:root 0600` today. The app needs a udev rule, e.g.
  `/etc/udev/rules.d/70-nd75.rules`:
  `SUBSYSTEM=="hidraw", ATTRS{idVendor}=="36b5", ATTRS{idProduct}=="2ba7", TAG+="uaccess"`.
  When it cannot open the device it shows that one command to run; it does not run sudo
  or pkexec itself.
- The protocol is known only from the website's JavaScript (copy in
  `reference/website-index-B9pz2FVL.js`; do not commit it, it is the vendor's code).
  Timings (the website sleeps 5–50 ms between reports) should be copied, not guessed.
- The user's commit rules: Conventional Commits, one-line subjects, no Claude trailer;
  commit as the GitHub noreply identity of `xuefeng1331`. Local git repo only, no remote
  until the user asks.

## Approaches

**Layout** (picked by the user from the mockup):
- A, keyboard in the middle and settings on the right. **Picked.** The keyboard never
  moves, every page works the same way, fits a normal-height window.
- B, keyboard on top with tabs and a tile grid below. Closest to the website, but needs a
  tall window and the keyboard stays on pages where it is useless (Screen).

**Toolkit** (the user handed this to Claude; Claude's call):
- iced 0.14. **Chosen.** Matches the user's other apps; canvas drawing suits the keycap
  drawing; full control over the look.
- egui: faster to start, but fights the custom look.
- GTK4/libadwaita: native pickers, but a GNOME look that is not mockup A.

## What the user sees

Window title "ND75". Top bar: saved setup menu (e.g. "Setup: Everyday ▾"), Import,
Export. Left rail: Keys, Lighting, Macros, Screen; at its foot connection state and
firmware version. Bottom status bar: "● N changes not saved", Undo all, Save to keyboard.

- **No keyboard / no permission:** the middle shows what is wrong and what to do: "Plug
  in your ND75" or the udev command with a copy button. The app keeps watching and
  connects by itself when the keyboard appears (no "Click to connect").
- **Keys:** Main layer / Fn layer switch above the drawing. The drawing uses the ND75
  layout (measured positions are in the mockup's script). Click selects a key; shift-click
  adds more. Remapped keys show their new legend; changed-but-unsaved keys get an amber
  dot. Right panel: key name and layer, "Does now", Restore default, a search box, category
  chips (Letters & numbers, F-keys & navigation, Modifiers, Numpad, Media, Mouse, Macros;
the website has no lighting or other special key actions, so the mockup's Lighting and
Special chips are dropped) and a list
  with full names; an entry already used elsewhere says where ("on Insert"). Choosing an
  entry changes the selected key(s) in the app; Save to keyboard writes the layer.
  Reset keyboard to defaults (with a confirmation naming what is lost) lives here too.
  The Fn key itself cannot be changed on either layer, so the Fn layer can never be
  lost (Claude's call). The status bar's Save to keyboard writes every pending change:
  changed layers and, if edited, the macros (Claude's call).
- **Lighting:** the drawing shows a simple animated preview of the effect; the right
  panel lists the 20 effects (English names translated from the website's Chinese names,
  see the protocol notes), brightness, speed, colour picker with a Multicolour switch,
  direction (only for effects that have one, as the website decides). Changes are sent
  live.
- **Macros:** list of macros; Record captures key down/up with delays (the website caps a
  macro at 60 events, delays are 1–255 ms per event); events can be edited or deleted;
  run mode per macro: Play once, Play N times (1–255), Stop when pressed again, Release
  to stop, Click to play (stored values 0, 1, 2, 3, 4). Saved with Save to keyboard. Assign a
  macro to a key from the Keys page (Macros category).
- **Screen:** life-size 135×240 preview; Choose picture (PNG, JPG, GIF up to 5 MB, as the
  website). Pictures not 135×240 are scaled to cover and centre-cropped, with a way to
  move the crop. GIF frames show as a strip under the preview; more than 60 frames is
  refused with a clear message. Send to keyboard shows a progress bar. Uploading
  replaces the picture on the keyboard and it cannot be read back, so the page offers
  Original picture: the website's default 6-frame GIF, kept at
  `~/.local/share/nd75/original-screen.gif` (copied there at install from
  `reference/`, never committed). Sync clock sets the keyboard's clock to the PC's local
  time.
- **Saved setups:** the app keeps named setups in `~/.config/nd75/`. A setup holds both
  keymaps **and the macro list**, because keys point at macros only by number and the
  two must travel together (Claude's call). Lighting is not part of a setup; the app
  remembers the last lighting settings per effect, as the website does (Claude's call).
  Choosing a setup loads it into the editor (then Save to keyboard). Export and Import
  write and read a JSON file of the current setup in the app's own format; the website's
  export files are not supported (Claude's call).
- **Macros live in the app.** The keyboard has no command to read macros back (the
  website keeps them in browser storage), so the app's copy is the only copy. The first
  time macros are saved, the app warns that this replaces any macros already on the
  keyboard.
- **Cable only.** The website accepts only `36b5:2ba7` over USB, so the app does too. If
  the keyboard is not found, the message says to connect it with the cable (it may be
  on a wireless connection).

## How it talks to the keyboard (from the website's code)

Two HID interfaces of the same device:
- control: usage page `0xFF13`, 64-byte **feature** reports, report ID 0;
- screen: usage page `0xFF68`, 4096-byte **output** reports, each acknowledged by an
  input report before the next is sent.

Confirmed on the user's keyboard (report descriptors in sysfs): `hidraw3` is the `0xFF13`
interface (64-byte input, output and feature reports, no report IDs) and `hidraw2` is
the `0xFF68` interface (64-byte input, 4096-byte output). The numbers can change between
boots; find them by usage page.

Every exchange on the control interface: send `04 18` (start), read the reply; send the
command `04 <cmd> … [8]=<count>`, read the reply (byte 3 == 1 means OK); send or read
the data packets; send `04 02` (end), read the reply. All other bytes are zero.

| Command | What | Data |
|---|---|---|
| `04 05`, `[8]=2` | read device info | two data packets; version = "V" + r[9]*10 + r[8] as JS string joining (bytes `01 01` show as "V101"); then `04 02`, then `04 F0` (the app opens with `04 18` instead and drops `F0`, see below) |
| `04 10`, `[8]=9` | read Main layer keymap | 9 packets of 64 bytes |
| `04 26`, `[8]=9` | read Fn layer keymap | 9 packets |
| `04 11`, `[8]=9` | write Main layer | 9 packets |
| `04 27`, `[8]=9` | write Fn layer | 9 packets |
| `04 12`, `[8]=2` | read lighting | one data packet |
| `04 13`, `[8]=1` | write lighting | one packet: [0] effect, [1..3] r,g,b, [8] multicolour, [9] brightness, [10] speed, [11] direction |
| `04 19` then `04 15`, `[8]=n` | write macros | n packets (layout in the website's macro page) |
| `04 28`, `[8]=1` | set clock | `00 01 5A yy MM dd hh mm ss 00 wd …` with [62..63] = `AA 55` |
| `04 72 02`, `[8..9]` = chunk count (LE) | screen upload | chunks go to the screen interface |

**Measured on the real ND75 (firmware V101), 2026-12-25.** The keyboard has one reply slot, and each command replaces what is waiting in it. After a read command the status echo is usually gone already (replaced by the first data packet) by the time the host looks, so the app skips the echo only when it is still there. A session must take exactly the number of data packets it asked for. Then `04 02` answers status 1. If a packet is left unread, END answers 0 and the keyboard refuses everything (status 0xFF) until the next `04 02`. The website gets away with reading one of the two info packets only because it asks for info last. `04 05` without an open session is refused about half the time. So the app opens every exchange with `04 18`, closes and reopens once if that is refused, and treats END ≠ 1 after a read as an error.

Keymaps: 9 packets × 16 slots × 4 bytes. Each physical key maps to (packet, slot) through
the website's key table (`gk` for Main, `mk` for Fn, Norm variant), e.g. Esc = (0,1),
Delete = (7,7), Insert = (7,4). Slot bytes are `[type, b1, b2, b3]`: type 2 keyboard
(`b1` modifier bits 01 LCtrl 02 LShift 04 LAlt 08 LGui 10 RCtrl 20 RShift 40 RAlt 80 RGui,
`b2` HID usage); type 1 mouse (`b1` 1 = buttons with `b2` mask 01 left 02 right 04 middle
08 forward 10 back, `b1` 3 = wheel with `b2` FF up / 01 down); type 3 media (consumer
usage, little-endian in `b1 b2`); type 6 macro (`b1` index, `b2` run mode, `b3` count).
An all-zero slot means the keyboard's own default. The key table's `keycode` field is
unreliable; only `page`/`pageNumber` are used (extracted to `reference/key-tables.json`). Packet 8 ends with `AA 55` at bytes 62–63. Reset = write 9 all-zero
packets (with that trailer) to both layers.

Screen data: one 256-byte header (all `FF`; [0] = frame count; [1..count] = frame delay
in units of 2 ms), then each frame as 135×240 RGB565, little-endian, row by row; the
whole stream cut into 4096-byte chunks, the tail padded with `FF`. (The website shifts
the delays by one frame, an apparent bug: send each frame's own delay, and verify on the
device.)

Lighting effects in website order (index 0–19): Static, Light on press, Dark on press,
Starlight, Snowfall, Blossom, Breathing, Spectrum cycle, Fountain, Crossing, Wave,
Swirl, Reactive, Burst, Ripple, Stream, Peaks, Rain, Shuttle, Off. Effects 10 (Wave),
11 (Swirl), 15 (Stream) and 17 (Rain) offer Left/Right; 9 (Crossing) offers Up/Down
(direction byte: 0 left, 1 right, 2 up, 3 down); 5 (Blossom) and 7 (Spectrum cycle) have
no colour; 19 (Off) has neither. Brightness and speed are 0–5 (defaults 5 and 3). The website keeps one 64-byte packet per
effect (its `o` table) and sends the chosen one; byte 0 holding the effect number is
inferred, check it against the table.

Anything not in this table (key type codes, macro packet layout, default lighting values)
is read from the reference copy of the website code while building.

## Testing and safety

1. A protocol module that knows nothing about the GUI, with unit tests on packet
   building/parsing (keymap round-trip, RGB565 encoding, screen chunking, clock packet).
2. A read-only `nd75 --dump` mode, run on the real keyboard first: device info, both
   keymaps decoded to key names, lighting. Compare with what the keyboard actually does.
   No write code runs until the dump looks right to the user.
3. Writes are added one at a time, simplest first (clock sync, then lighting, then a
   single key change and change it back, then reset, macros, screen). The first run of
   each write happens with the user watching the keyboard (key writes are also checked
   by reading them back; lighting, clock and screen can only be checked by eye). Between
   those checks the GUI is built and tested against a fake keyboard, so the work never
   waits on, or writes to, the real one unattended.
   Before the first dump the user installs the udev rule (needs root, one command).
4. The GUI is checked in the nested-Hyprland sandbox the user already uses for UI tests.

## Left to the builder

- Project layout, crate choices (`hidapi` with the hidraw backend is the obvious one),
  how device I/O runs off the UI thread.
- The exact keymap/macro/lighting byte layouts, taken from the reference code.
- GIF decoding and scaling crates, colour picker widget, file dialogs (the user's other
  apps show what is already in use).
- The app's final name and icon (working name "ND75", folder `~/YukiApp/nd75`).
- Installing to `~/.local/bin` and a desktop entry, like Spindle, once it works.
