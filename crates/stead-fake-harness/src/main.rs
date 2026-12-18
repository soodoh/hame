//! A scriptable fake harness for Steady's tests. It is never shipped.

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("stead-fake-harness {}", env!("CARGO_PKG_VERSION"));
    }
}
