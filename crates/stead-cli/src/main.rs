//! `stead`, the terminal client. It talks to Steady only over the protocol (ADR 0014).

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("stead {}", env!("CARGO_PKG_VERSION"));
    }
}
