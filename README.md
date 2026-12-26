# ND75 Configurator - Linux

I got bored of my keyboard's limited support. The Chilkey ND75 has no app, only a website, so I made my own app for Linux.

![Changing what a key does](docs/screenshots/keys.png)

## Install

Paste this into a terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/xuefeng1331/ND75-Configurator-Linux/main/install.sh | sh
```

Then open **ND75** from your app menu. That's all.

It asks for your password once, because Linux doesn't let normal apps change a keyboard's settings. Everything else goes into your home folder. Run the same line again to update.

Rather not paste it? Download `nd75-linux-x86_64.tar.gz` from [Releases](https://github.com/xuefeng1331/ND75-Configurator-Linux/releases/latest), unpack it and run `./install.sh`. You can read [what it does](install.sh) first.

To take it off again:

```sh
curl -fsSL https://raw.githubusercontent.com/xuefeng1331/ND75-Configurator-Linux/main/install.sh | sh -s -- --remove
```

## What it can do

- **Keys:** change what any key does, on the normal layer and the Fn layer. Hold Shift to pick several keys at once.
- **Lighting:** 19 light effects, with colour, brightness, speed and direction.
- **Macros:** record your typing or build it key by key, then put it on a key.
- **Screen:** put your own picture or GIF on the keyboard's little screen, and set its clock. The app remembers the last one it sent.
- **Saved setups:** save your keys and macros under a name, and load them again later.

![Lighting](docs/screenshots/lighting.png)
![Macros](docs/screenshots/macros.png)

While it reads your keyboard, it builds one:

![The loading screen](docs/screenshots/loading.png)

## Good to know

- It needs a PC with a normal 64-bit Intel or AMD processor and Linux from 2018 or later.
- It works over the USB cable only, not Bluetooth or 2.4 GHz.
- I only tested it on my own ND75, with firmware V101.
- **Fn keys stopped working?** Press **Fn+Win** once. The keyboard has a mode that turns them off, and the app can't see or change it.
- Pictures can be PNG, JPG, GIF, WebP, BMP or TIFF, up to 50 MB. The screen takes 60 frames, so longer GIFs are shortened to 60.
- The **Original picture** button only works if you have the keyboard's first animation saved as `~/.local/share/nd75/original-screen.gif`. It belongs to Chilkey, so it isn't included here.
- Your settings, macros and setups are in `~/.config/nd75/state.json`.
- `nd75 --dump` prints what every key does. It only reads and changes nothing.

## Build it yourself

You need a recent [Rust](https://rustup.rs), `pkg-config` and `libudev`. On Ubuntu or Debian, `libudev` is the package `libudev-dev`.

```sh
git clone https://github.com/xuefeng1331/ND75-Configurator-Linux
cd ND75-Configurator-Linux
cargo run --release
```

If the keyboard is locked, the app shows the command that lets it in.

This is a fan project. It is not made by Chilkey, so use it at your own risk.

## License

MIT. The Barlow fonts have their own licence, in `assets/fonts/OFL.txt`.
