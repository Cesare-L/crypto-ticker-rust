# crypto-ticker

A live cryptocurrency price ticker for your terminal, written in Rust.

<!-- Replace with a GIF of the app running: ![demo](demo.gif) -->

## Features

- **Real-time prices** streamed over Binance WebSockets (no API key needed)
- **Color-coded 24h change**, green for up and red for down
- **Volume with thousands separators**, e.g. `1,234,567`
- **Live sparkline** of recent price history for the selected pair
- **Any trading pair**: `btc` for BTC/USDT, or `eth/btc` for ETH/BTC
- **Automatic reconnect** with exponential backoff if the connection drops

## Requirements

- Rust 1.85 or newer (`rustup update` if you're behind)
- A terminal at least ~20 rows tall

## Install and run

```bash
git clone https://github.com/YOUR_USERNAME/crypto-ticker.git
cd crypto-ticker
cargo run --release
```

Or install it as a command:

```bash
cargo install --git https://github.com/YOUR_USERNAME/crypto-ticker
crypto-ticker --coins btc,eth,sol
```

## Usage

```bash
# Default coins
cargo run --release

# Pick your own (plain names default to USDT)
cargo run --release -- --coins btc,eth,sol

# Mix in other quote currencies with base/quote
cargo run --release -- --coins btc,eth/btc,sol/usdc,bnb/eur
```

| Key | Action |
|-----|--------|
| `↑` / `k` | Select previous pair |
| `↓` / `j` | Select next pair |
| `q` / `Esc` | Quit |

## How it works

The app is split into two parts that talk through a channel:

1. **Network task**: a background `tokio` task owns the WebSocket connection,
   parses each message with `serde`, and forwards it over a
   `tokio::sync::mpsc` channel. If the connection drops, it reconnects with
   exponential backoff (1s, 2s, 4s... capped at 30s).
2. **UI loop**: a single-owner event loop built on `ratatui` uses
   `tokio::select!` to wait for either a new price or a keypress, updates
   state, and redraws. No polling and no sleeping.

Keeping all state in one place and passing data by message avoids shared
mutable state and locks entirely.

## Notes and limitations

- Data comes from Binance's public streams. Binance blocks some regions
  (e.g. the US); if prices never load, try switching the host to
  `stream.binance.us:9443`.
- Only pairs listed on Binance work. If a pair has been delisted (Monero/XMR,
  for example, may no longer be available), its row will stay on `...`.
- Stablecoin pairs like USDC/USDT hover around 1.0000, so their sparkline
  just jitters. That's expected.

## Built with

[ratatui](https://github.com/ratatui/ratatui) ·
[crossterm](https://github.com/crossterm-rs/crossterm) ·
[tokio](https://tokio.rs) ·
[tokio-tungstenite](https://github.com/snapview/tokio-tungstenite) ·
[serde](https://serde.rs) ·
[clap](https://github.com/clap-rs/clap)

## License

MIT
