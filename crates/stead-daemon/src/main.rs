//! `steady`, Stead's headless daemon. It owns Threads, Terminals, Projects, workflows and settings.

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("steady {}", env!("CARGO_PKG_VERSION"));
    }
}
