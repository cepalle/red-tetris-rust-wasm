use std::env;
use std::path::PathBuf;

use red_tetris_server::server::{serve, Config};

#[tokio::main]
async fn main() {
    let port: u16 = match env::var("PORT") {
        Ok(val) => val.parse().expect("PORT must be a valid port number"),
        Err(_) => 4433,
    };
    let client_dir = env::var("CLIENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("client/dist"));

    if let Err(err) = serve(Config { port, client_dir }).await {
        eprintln!("Server error: {err}");
        std::process::exit(1);
    }
}
