//! Make sure `apps/web/dist` exists so `rust-embed` always compiles, even
//! before the web app has been built. A placeholder page explains what to do.

use std::path::PathBuf;

fn main() {
    let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(&dist).expect("create apps/web/dist");
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=utf-8><title>NEKOSTATUS</title>\
             <body style=\"font-family:system-ui;padding:2rem\">\
             <h1>NEKOSTATUS server is running</h1>\
             <p>The web UI has not been built. Run <code>npm run build</code> in \
             <code>apps/web</code> and rebuild the server.</p>",
        )
        .expect("write placeholder index.html");
    }
}
