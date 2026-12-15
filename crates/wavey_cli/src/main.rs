//! `wavey`: Wavey's command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
wavey: Wavey's command line

usage:
  wavey convert <file>... [-o <out.wavey>] [--force]
      Roblox places and models (.rbxl .rbxlx .rbxm .rbxmx) to .wavey scenes,
      written beside each input unless -o names the output (one input only).
  wavey export <in.wavey> <out.rbxl|.rbxlx|.rbxm|.rbxmx> [--force]
      A scene back to a Roblox file.
  wavey new <folder> [--name <name>] [--template <template>]
      A new project: manifest, scenes/Main.wavey, assets/ and data/.
      Templates: baseplate (default), sandbox, obby, ui, save-load, raw-data.
  wavey import <project> <file or folder>... [--to <folder>] [--replace | --skip] [--keep-zip]
      Copies files into the project (default folder: assets) and imports
      them. Any file is accepted; unknown kinds are kept as raw data. A .zip
      comes in as the folder it holds, unless --keep-zip.
  wavey assets <project>
      Brings the asset database up to date and lists every asset.
  wavey build [<project>] [--profile <name>] [--player <waveyplayer.exe>] [--fetch] [--json]
      A standalone Game Build in build/<profile>/ (default profile:
      release): the game's program, data/game.wavepack and licences, checked
      and smoke-tested. Offline, carrying the Roblox content already kept on
      this machine; --fetch downloads what the game uses first. Exit codes:
      1 build error, 2 usage, 3 verification failed, 4 smoke test failed.
  wavey pack list|info|verify <file.wavepack>
      What a pack holds, its manifest, or a check of every file in it.
  wavey --help | --version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("build") {
        return wavey_cli::build::run(&args[1..]);
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("wavey: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let force = args.iter().any(|a| a == "--force");
    let mut output: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut template = wavey_project::templates::Template::Baseplate;
    let mut keep_archives = false;
    let mut to = "assets".to_string();
    let mut collision = wavey_project::import::Collision::KeepBoth;
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--force" => {}
            "-o" | "--output" => {
                output = Some(iter.next().ok_or("-o needs a path")?.into());
            }
            "--name" => name = Some(iter.next().ok_or("--name needs a name")?.clone()),
            "--template" => {
                let id = iter.next().ok_or("--template needs a name")?;
                template = wavey_project::templates::Template::from_id(id)
                    .ok_or_else(|| format!("no template {id:?}; see `wavey --help`"))?;
            }
            "--to" => to = iter.next().ok_or("--to needs a folder")?.clone(),
            "--replace" => collision = wavey_project::import::Collision::Replace,
            "--skip" => collision = wavey_project::import::Collision::Skip,
            "--keep-zip" => keep_archives = true,
            _ => rest.push(arg.as_str()),
        }
    }
    match rest.as_slice() {
        [] | ["--help" | "-h" | "help"] => {
            print!("{HELP}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("wavey {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["convert", inputs @ ..] if !inputs.is_empty() => {
            if output.is_some() && inputs.len() > 1 {
                return Err("-o takes one input".into());
            }
            let mut failed = 0;
            for input in inputs {
                match wavey_cli::convert(Path::new(input), output.as_deref(), force) {
                    Ok(done) => println!(
                        "{} -> {} ({} instances, {} URIs, {} scripts respelled)",
                        input,
                        done.output.display(),
                        done.instances,
                        done.values,
                        done.scripts
                    ),
                    Err(message) => {
                        eprintln!("wavey: {message}");
                        failed += 1;
                    }
                }
            }
            if failed == 0 {
                Ok(())
            } else {
                Err(format!("{failed} of {} files failed", inputs.len()))
            }
        }
        ["export", input, out] => {
            let done = wavey_cli::export(Path::new(input), Path::new(out), force)?;
            println!(
                "{} -> {} ({} instances, {} URIs, {} scripts respelled)",
                input,
                done.output.display(),
                done.instances,
                done.values,
                done.scripts
            );
            Ok(())
        }
        ["new", folder] => {
            let scene = wavey_cli::project::create(Path::new(folder), name.as_deref(), template)?;
            println!("created {}", scene.display());
            Ok(())
        }
        ["import", project, inputs @ ..] if !inputs.is_empty() => {
            let inputs: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
            let lines = wavey_cli::project::import(
                Path::new(project),
                &inputs,
                &to,
                collision,
                keep_archives,
            )?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(())
        }
        ["pack", action, file] => {
            let lines = wavey_cli::pack::run(action, Path::new(file))?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(())
        }
        ["assets", project] => {
            let lines = wavey_cli::project::assets(Path::new(project))?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(())
        }
        _ => Err(format!("unknown command; see `wavey --help`\n\n{HELP}")),
    }
}
