# ipixel

Drive an iPixel Color LED display (`LED_BLE_…`) from a Linux desktop over Bluetooth LE.

- `ipixel-desktop`: GTK4/libadwaita app (text, pictures and GIFs, clock, pixel drawing,
  brightness and programs), with an LED-accurate preview.
- `ipixel`: the same features on the command line (`ipixel --help`).

The protocol was read from the official Android app; it is documented in
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## Crates

| Crate | Role |
|---|---|
| `ipixel-protocol` | Frames, commands, uploads, text glyph encoding. No I/O. |
| `ipixel-bluetooth` | BlueZ over D-Bus (zbus): scan, GATT writes, notifications. |
| `ipixel-client` | Handshake, commands, uploads paced by the display's acknowledgements. |
| `ipixel-desktop` | Picture fitting, text rendering, sine scroller, CPU gauge, the app and the CLI. |

## Use

```sh
cargo run --release --bin ipixel-desktop
cargo run --release --bin ipixel -- text "Bonjour" --color FF8800
cargo run --release --bin ipixel -- sine "Rainbow wave :cool: with sprites :heart:"
cargo run --release --bin ipixel -- cpu
```

In scroller text, `:cool:`, `:heart:`, `:star:` and `:ghost:` are drawn as small pictures.

Close the phone app first: while it holds the connection the display does not advertise.

## Checks

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
