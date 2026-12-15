//! `waveyplayer`: see the crate documentation.

use std::process::ExitCode;

use wavey_player::cli::{self, Command};
use wavey_player::{content, game::Game, smoke, window};

fn main() -> ExitCode {
    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(why) => {
            eprintln!("waveyplayer: {why}\n\n{}", cli::HELP);
            return ExitCode::from(2);
        }
    };
    match args.command {
        Command::Help => {
            print!("{}", cli::HELP);
            return ExitCode::SUCCESS;
        }
        Command::Version => {
            println!("Wavey Player {}", wavey_player::VERSION);
            return ExitCode::SUCCESS;
        }
        Command::Licenses => {
            println!("{}", LICENSES);
            return ExitCode::SUCCESS;
        }
        Command::Verify => return verify(args.scene.as_deref()),
        Command::Play | Command::Smoke => {}
    }
    let started = content::locate(args.scene.as_deref()).and_then(|located| match located {
        content::Located::Pack(path) => {
            let (dom, game) = content::pack_game(content::open_pack(&path)?)?;
            let (name, key) = (game.name.clone(), game.data_key.clone());
            let saves = content::saves(&key);
            Game::start_in(dom, &name, &args.name, Some(game), saves).map(|game| (game, key))
        }
        content::Located::Scene(scene) => {
            let project = content::project(&scene)?;
            let name = match &project {
                Some(project) => project.name.clone(),
                None => scene.file_stem().map_or("Wavey game".into(), |stem| {
                    stem.to_string_lossy().into_owned()
                }),
            };
            let key = project
                .as_ref()
                .map_or(name.clone(), |p| p.data_key.clone());
            let dom = Game::load(&scene)?;
            let saves = content::saves(&key);
            Game::start_in(dom, &name, &args.name, project, saves).map(|game| (game, key))
        }
    });
    let (mut game, key) = match started {
        Ok(started) => started,
        Err(why) => {
            eprintln!("waveyplayer: {why}");
            return ExitCode::FAILURE;
        }
    };
    game.open_log(content::log_dir(&key).as_deref());
    if args.command == Command::Smoke || args.headless {
        let report = smoke::run(&mut game, args.frames);
        println!("{}", report.json);
        return if report.ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    if args.audio {
        game.play_sound();
    }
    match window::run(game, &args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("waveyplayer: {why}");
            ExitCode::FAILURE
        }
    }
}

/// `--verify` (spec §9.7): every payload of the game's pack hashed.
fn verify(named: Option<&std::path::Path>) -> ExitCode {
    let checked = content::locate(named).and_then(|located| match located {
        content::Located::Pack(path) => {
            let pack = content::open_pack(&path)?;
            pack.verify_all().map_err(|err| err.to_string())?;
            Ok((path, pack.manifest().content.len()))
        }
        content::Located::Scene(scene) => Err(format!(
            "{} is a scene, not a pack: nothing to verify",
            scene.display()
        )),
    });
    match checked {
        Ok((path, files)) => {
            println!("{}: {files} files, all sound", path.display());
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("waveyplayer: {why}");
            ExitCode::FAILURE
        }
    }
}

const LICENSES: &str = "\
Wavey Player is MIT-licensed. It is built on rbx-native by chteau (MIT,
https://github.com/chteau/rbx-native). The full list of third-party notices
ships with each game build in licenses/.";
