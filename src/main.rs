use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use clap::Parser;
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use futures_util::StreamExt;
use ratatui::{
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Cell, Row, Sparkline, Table, TableState},
    DefaultTerminal, Frame,
};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio_tungstenite::connect_async;

#[derive(Parser)]
struct Args {
    /// Comma-separated coins, e.g. btc,eth,sol
    #[arg(long, default_value = "btc,eth,sol,bnb,xrp,usdc,xmr,etc")]
    coins: String,
}

// Binance combined-stream message: {"stream": "...", "data": {...}}
#[derive(Deserialize)]
struct Envelope {
    data: Ticker,
}

#[derive(Deserialize)]
struct Ticker {
    s: String, // symbol
    c: String, // current price
    o: String, // price 24h ago
    q: String, // 24h volume in USDT
}

struct Coin {
    price: f64,
    open: f64,
    volume: f64,
    history: VecDeque<f64>,
}

struct App {
    order: Vec<String>,
    coins: HashMap<String, Coin>,
    state: TableState,
}

impl App {
    fn apply(&mut self, t: Ticker) {
        let (Ok(price), Ok(open), Ok(volume)) =
            (t.c.parse::<f64>(), t.o.parse::<f64>(), t.q.parse::<f64>())
        else {
            return;
        };
        let coin = self.coins.entry(t.s).or_insert_with(|| Coin {
            price,
            open,
            volume,
            history: VecDeque::new(),
        });
        coin.price = price;
        coin.open = open;
        coin.volume = volume;
        coin.history.push_back(price);
        if coin.history.len() > 200 {
            coin.history.pop_front();
        }
    }

    fn select(&mut self, delta: isize) {
        let n = self.order.len() as isize;
        let cur = self.state.selected().unwrap_or(0) as isize;
        self.state.select(Some((cur + delta).rem_euclid(n) as usize));
    }
}
/// Formats a number with thousands separators: 1234567.0 -> "1,234,567"
fn with_commas(n: f64) -> String {
    let s = format!("{:.0}", n);
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
/// Background task: connect, forward messages, reconnect with backoff.
async fn feed(url: String, tx: mpsc::Sender<Ticker>) {
    let mut delay: u64 = 1;
    loop {
        if let Ok((ws, _)) = connect_async(url.as_str()).await {
            delay = 1;
            let (_, mut read) = ws.split();
            while let Some(Ok(msg)) = read.next().await {
                let Ok(text) = msg.to_text() else { continue };
                if let Ok(env) = serde_json::from_str::<Envelope>(text) {
                    if tx.send(env.data).await.is_err() {
                        return; // UI is gone
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(delay)).await;
        delay = (delay * 2).min(30);
    }
}

fn draw(f: &mut Frame, app: &mut App) {
    let [top, bottom] =
        Layout::vertical([Constraint::Min(6), Constraint::Length(8)]).areas(f.area());

    let rows: Vec<Row> = app
        .order
        .iter()
        .map(|sym| match app.coins.get(sym) {
            Some(c) => {
                let pct = (c.price - c.open) / c.open * 100.0;
                let color = if pct >= 0.0 { Color::Green } else { Color::Red };
                Row::new(vec![
                    Cell::from(sym.clone()),
                    Cell::from(format!("{:.4}", c.price)),
                    Cell::from(format!("{:+.2}%", pct)).style(Style::default().fg(color)),
                    Cell::from(with_commas(c.volume)),
                ])
            }
            None => Row::new(vec![
                Cell::from(sym.clone()),
                Cell::from("..."),
                Cell::from(""),
                Cell::from(""),
            ]),
        })
        .collect();

    let header_style = Style::default()
        .fg(Color::Yellow)
        .add_modifier(Modifier::BOLD);

    let table = Table::new(
        rows,
        [
            Constraint::Length(10),
            Constraint::Length(14),
            Constraint::Length(10),
            Constraint::Length(18),
        ],
    )
    .header(Row::new(vec!["Pair", "Price", "24h", "Volume (USDT)"]).style(header_style))
    .block(Block::bordered().title(" Crypto Ticker  (up/down select, q quit) "))
    .row_highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    f.render_stateful_widget(table, top, &mut app.state);

    // Sparkline for the selected coin
    let sym = app.order[app.state.selected().unwrap_or(0)].clone();
    let data: Vec<u64> = match app.coins.get(&sym) {
        Some(c) if !c.history.is_empty() => {
            let min = c.history.iter().cloned().fold(f64::MAX, f64::min);
            let max = c.history.iter().cloned().fold(f64::MIN, f64::max);
            let range = max - min;
            c.history
                .iter()
                .map(|p| {
                    if range > 0.0 {
                        ((p - min) / range * 100.0) as u64
                    } else {
                        0
                    }
                })
                .collect()
        }
        _ => Vec::new(),
    };

    let spark = Sparkline::default()
        .block(Block::bordered().title(format!(" {} ", sym)))
        .data(&data)
        .style(Style::default().fg(Color::Cyan));
    f.render_widget(spark, bottom);
}

async fn run(
    terminal: &mut DefaultTerminal,
    mut app: App,
    mut rx: mpsc::Receiver<Ticker>,
) -> std::io::Result<()> {
    let mut keys = EventStream::new();
    loop {
        terminal.draw(|f| draw(f, &mut app))?;
        tokio::select! {
            msg = rx.recv() => match msg {
                Some(t) => app.apply(t),
                None => return Ok(()),
            },
            ev = keys.next() => match ev {
                Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Down | KeyCode::Char('j') => app.select(1),
                    KeyCode::Up | KeyCode::Char('k') => app.select(-1),
                    _ => {}
                },
                Some(Ok(_)) => {} // resize, mouse, key release: just redraw
                _ => return Ok(()),
            },
        }
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();

    let order: Vec<String> = args
        .coins
        .split(',')
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .map(|c| format!("{}USDT", c.to_uppercase()))
        .collect();

    if order.is_empty() {
        eprintln!("Please provide at least one coin, e.g. --coins btc,eth");
        return Ok(());
    }

    let streams: Vec<String> = order
        .iter()
        .map(|s| format!("{}@miniTicker", s.to_lowercase()))
        .collect();
    let url = format!(
        "wss://stream.binance.com:9443/stream?streams={}",
        streams.join("/")
    );

    let (tx, rx) = mpsc::channel(256);
    tokio::spawn(feed(url, tx));

    let mut state = TableState::default();
    state.select(Some(0));
    let app = App {
        order,
        coins: HashMap::new(),
        state,
    };

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, app, rx).await;
    ratatui::restore();
    result
}