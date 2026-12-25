# ND75

A Linux app for the Chilkey ND75 keyboard. Chilkey only offers a web configurator (nd75.chilkey.com), so this app does the same job natively. It talks to the keyboard over its USB cable:

- **Keys:** change what any key sends, on the main layer and the Fn layer.
- **Lighting:** the 20 effects, with brightness, speed, colour and direction.
- **Macros:** record key sequences or build them by hand, set the delay between keys, and put them on keys.
- **Screen:** crop a picture or GIF to the pixel, send it to the little screen, and set its clock.
- **Saved setups:** keep several keymaps in the app, and import or export them as files.

Written in Rust with iced. Tested on firmware V101, over the cable only (not Bluetooth or 2.4 GHz).

## Permission to open the keyboard

Linux only lets root open the keyboard's settings channel. Run this once to let your own user account open the ND75 and nothing else, then replug the keyboard:

```sh
sudo cp assets/70-nd75.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

Without it, the app shows the same command with a button to copy it.

## Build and install

```sh
cargo build --release
install -Dm755 target/release/nd75 ~/.local/bin/nd75
install -Dm644 assets/nd75.desktop ~/.local/share/applications/nd75.desktop
```

`~/.local/bin` must be on your `PATH` for the launcher entry to find it.

The app keeps its settings, macros and saved setups in `~/.config/nd75/state.json`.

## The original screen animation

The **Original picture** button on the Screen page loads `~/.local/share/nd75/original-screen.gif`. That's the animation the keyboard came with, taken from Chilkey's website, so it isn't in this repository. Neither is the rest of the `reference/` folder used while writing the app. Without the file, every other part of the Screen page still works.

## Reading the keyboard without the window

```sh
nd75 --dump
```

prints the firmware version and what every key does on both layers. It only reads, and changes nothing.

## If Fn combinations stop working

The keyboard has a mode where the Fn key stops working: Fn combinations, macros on the Fn layer and the screen menus all stop responding. Press **Fn+Win** once to put it back. The app can't see or change this mode.
