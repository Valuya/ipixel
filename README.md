# ipixel

Drive an iPixel Color LED display (`LED_BLE_…`) from a Linux desktop over Bluetooth LE.

- `ipixel-desktop`: GTK4/libadwaita app with an LED-accurate preview. Text (with a rainbow
  sine scroller and little pictures), pictures and GIFs, clock, pixel drawing, a music
  visualiser, brightness and programs. Changes go to the display as you make them; storing
  in a slot stays a button. English, or French when the system language is French.
- `ipixel`: the same on the command line, plus a live CPU gauge (`ipixel --help`).

The protocol was read from the official Android app; it is documented in
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## Crates

| Crate | Role |
|---|---|
| `ipixel-protocol` | Frames, commands, uploads, text glyph encoding. No I/O. |
| `ipixel-bluetooth` | BlueZ over D-Bus (zbus): scan, GATT writes, notifications. |
| `ipixel-client` | Handshake, commands, uploads paced by the display's acknowledgements. |
| `ipixel-desktop` | Picture fitting, text rendering, sine scroller, demo animations, CPU gauge, music analysis, the app and the CLI. |

## Install

```sh
cargo install --path crates/desktop --locked
install -Dm644 data/be.valuya.IPixel.svg ~/.local/share/icons/hicolor/scalable/apps/be.valuya.IPixel.svg
sed "s|^Exec=ipixel-desktop|Exec=$HOME/.cargo/bin/ipixel-desktop|" data/be.valuya.IPixel.desktop \
  > ~/.local/share/applications/be.valuya.IPixel.desktop
```

This puts `ipixel` and `ipixel-desktop` in `~/.cargo/bin` and adds iPixel to the desktop
applications menu.

## Use

```sh
cargo run --release --bin ipixel-desktop
cargo run --release --bin ipixel -- text "Hello" --color FF8800
cargo run --release --bin ipixel -- sine "Rainbow wave :cool: with sprites :heart:"
cargo run --release --bin ipixel -- sine "Hot :star:" --colors fire
cargo run --release --bin ipixel -- sine "Mine" --colors FF0000,FFFFFF,0000FF
cargo run --release --bin ipixel -- sine "Round and round" --path cylinder
cargo run --release --bin ipixel -- cpu
cargo run --release --bin ipixel -- music --style 2
```

The sine wave can follow a 3D path (`--path`, or "Path" in the app's Text page): `flat`,
`cylinder` (the wave curls around a vertical drum, spins on it, then unrolls), `twister` (a
ribbon turning around the horizontal axis) or `depth-wave` (letters swell as a wave runs
towards the viewer). `sine --save file.gif --no-send` only writes the GIF.

Any emoji in a text is drawn as a small colour picture, taken from the system's colour emoji
font (Noto Color Emoji); 😎 ❤️ ⭐ 👻 🦌 (also typed as `:cool:`, `:heart:`, `:star:`, `:ghost:`, `:doe:`) use
hand-drawn pictures that read better at 16 pixels. Pictures go to the display as the
protocol's emoji blocks, and `text --colors` paints the letters with a palette:

```sh
cargo run --release --bin ipixel -- text "Hi :cool: :heart:" --colors rainbow
```

The app's Demos page shows them too, with the words and palette to choose, the size and
the time to send. Ready-made demo animations: three lit cubes tumbling over stars, a game of falling blocks
played by a small built-in player (the well lies on its side, pieces fall to the left), fire,
words on a sign that turns in 3D, one word per face, and words revealed by a blaze that
burns down and leaves them glowing, one word per blaze (a text too long for the panel burns
in several parts):

```sh
cargo run --release --bin ipixel -- demo cubes --slot 1
cargo run --release --bin ipixel -- demo blocks --slot 2
cargo run --release --bin ipixel -- demo fire --slot 3
cargo run --release --bin ipixel -- demo spinning-text --text "Bonjour !|Bonne|journée ❤️" --slot 4
cargo run --release --bin ipixel -- demo burning-text --text "Bonjour !|Lucie ❤️" --slot 5
cargo run --release --bin ipixel -- demo fire --save fire.gif --no-send
```

The music visualiser listens to what the computer plays through PipeWire (`pw-record`)
and feeds 11 bands to the display's built-in equaliser.

`stopwatch`, `countdown`, `score` and `schedule` send the app's commands for those modes.
The 64×16 panel tested here (firmware 1402) ignores them; other models may not.

Close the phone app first: while it holds the connection the display does not advertise.

## Checks

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
