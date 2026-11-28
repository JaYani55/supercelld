//! Headless SupercellD server binary. Configuration via environment
//! variables; the desktop shell embeds the same server as a library.

fn main() -> anyhow::Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(supercelld::serve_from_env())
}
