//! A read-only MCP server for a LiMa library. It speaks MCP over stdio and calls LiMa's HTTP API
//! with an API token, so it can do what that token's user can do, and only reads.

mod api;
mod rpc;
mod tools;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let token = std::env::var("LIMA_TOKEN").unwrap_or_default();
    if token.trim().is_empty() {
        eprintln!("lima-mcp: set LIMA_TOKEN to a LiMa API token (Profile page, New token)");
        std::process::exit(2);
    }
    let url = std::env::var("LIMA_URL").unwrap_or_else(|_| "http://localhost:6767".into());
    let server = rpc::Server::new(api::Api::new(&url, token.trim()));
    eprintln!(
        "lima-mcp {} reading {}",
        env!("CARGO_PKG_VERSION"),
        url.trim_end_matches('/')
    );

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    // One JSON message per line, as the stdio transport defines. Requests run one at a time.
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let Some(reply) = server.handle_line(&line).await else {
            continue;
        };
        if stdout
            .write_all(format!("{reply}\n").as_bytes())
            .await
            .is_err()
            || stdout.flush().await.is_err()
        {
            break;
        }
    }
}
