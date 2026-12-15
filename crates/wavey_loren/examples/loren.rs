//! The Loren CLI on its own, without building the editor: `cargo run -p
//! wavey_loren --example loren -- init my-game`. The editor exposes the same
//! entry point as `waveystudio loren ...`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(wavey_loren::cli::main(
        &args,
        wavey_loren::cli::Overrides::default(),
    ));
}
