//! `denial-panel-js`: the separate QuickJS helper process used by
//! `denial-panel` for JavaScript script providers.
//!
//! It reads one JSON request from stdin and writes one JSON response to
//! stdout. The panel launches it as its own process group with a timeout, so
//! the panel process never embeds a JavaScript engine or loads native code.
//! See `docs/decisions/0011-panel-quickjs-helper.md`.

mod engine;

use std::io::{Read, Write};

fn main() {
    let mut input = Vec::new();
    if let Err(error) = std::io::stdin()
        .take(engine::MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut input)
    {
        print_response(
            &serde_json::json!({ "error": format!("could not read request: {error}") }).to_string(),
        );
        return;
    }
    if input.len() > engine::MAX_REQUEST_BYTES {
        print_response(
            &serde_json::json!({
                "error": format!("request is larger than {} bytes", engine::MAX_REQUEST_BYTES)
            })
            .to_string(),
        );
        return;
    }
    let response = match std::str::from_utf8(&input) {
        Ok(text) => engine::execute(text),
        Err(_) => serde_json::json!({ "error": "request is not valid UTF-8" }).to_string(),
    };
    print_response(&response);
}

fn print_response(text: &str) {
    if let Err(error) = writeln!(std::io::stdout(), "{text}") {
        eprintln!("denial-panel-js: could not write response: {error}");
        std::process::exit(1);
    }
}
