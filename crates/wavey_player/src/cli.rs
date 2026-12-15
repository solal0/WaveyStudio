//! The command line (spec §9.7), the subset this build implements.

use std::path::PathBuf;

pub const HELP: &str = "\
Wavey Player: runs a Wavey game.

usage: waveyplayer [GAME] [options]

  GAME                  a .wavepack, a .wavey scene (or a Roblox
                        .rbxl/.rbxlx), or a project folder (runs its entry
                        scene). A Game Build always plays its own
                        data/game.wavepack and ignores this.
  --windowed | --fullscreen | --borderless
  --resolution WxH      window size in pixels (default 1280x720)
  --no-audio            no sound device
  --no-network          refuse every network connection, content downloads
                        too (what's already kept still plays)
  --headless            no window, no GPU
  --smoke-test          run headless, print a JSON result, exit 0 if healthy
  --verify              check every file in the game's pack, exit 0 if sound
  --frames N            smoke-test length in frames (default 300, at 60 Hz)
  --seconds S           smoke-test length in seconds
  --name NAME           the local player's display name (default Player1)
  --help | --version | --licenses
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    #[default]
    Windowed,
    Fullscreen,
    Borderless,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play,
    Smoke,
    Verify,
    Help,
    Version,
    Licenses,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub command: Command,
    pub scene: Option<PathBuf>,
    pub display: Display,
    pub resolution: (u32, u32),
    pub audio: bool,
    pub headless: bool,
    pub frames: u64,
    pub name: String,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            command: Command::Play,
            scene: None,
            display: Display::Windowed,
            resolution: (1280, 720),
            audio: true,
            headless: false,
            frames: 300,
            name: "Player1".into(),
        }
    }
}

/// Parses the arguments after the program name.
pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| args.next().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--help" | "-h" => out.command = Command::Help,
            "--version" | "-V" => out.command = Command::Version,
            "--licenses" => out.command = Command::Licenses,
            "--smoke-test" => {
                out.command = Command::Smoke;
                out.headless = true;
            }
            "--verify" => out.command = Command::Verify,
            "--headless" => out.headless = true,
            "--no-audio" => out.audio = false,
            // The gate already refuses everything in the Wavey profile.
            "--no-network" => wavey_net::set_forced(true),
            "--windowed" => out.display = Display::Windowed,
            "--fullscreen" => out.display = Display::Fullscreen,
            "--borderless" => out.display = Display::Borderless,
            "--resolution" => {
                let text = value("--resolution")?;
                let (w, h) = text
                    .split_once(['x', 'X'])
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0)
                    .ok_or_else(|| format!("--resolution wants WxH, got {text:?}"))?;
                out.resolution = (w, h);
            }
            "--frames" => {
                out.frames = value("--frames")?
                    .parse()
                    .map_err(|_| "--frames wants a whole number".to_string())?;
            }
            "--seconds" => {
                let seconds: f64 = value("--seconds")?
                    .parse()
                    .map_err(|_| "--seconds wants a number".to_string())?;
                out.frames = (seconds * wavey_sim::FRAME_HZ).round().max(1.0) as u64;
            }
            "--name" => out.name = value("--name")?,
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            path => {
                if out.scene.is_some() {
                    return Err(format!("one game at a time; {path:?} is a second"));
                }
                out.scene = Some(PathBuf::from(path));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Args, String> {
        parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn flags_and_the_scene_parse() {
        let args = parsed(&[
            "level.wavey",
            "--resolution",
            "800x600",
            "--no-audio",
            "--fullscreen",
        ])
        .unwrap();
        assert_eq!(args.scene, Some(PathBuf::from("level.wavey")));
        assert_eq!(args.resolution, (800, 600));
        assert!(!args.audio);
        assert_eq!(args.display, Display::Fullscreen);
        let smoke = parsed(&["--smoke-test", "--seconds", "2"]).unwrap();
        assert_eq!(
            (smoke.command, smoke.headless, smoke.frames),
            (Command::Smoke, true, 120)
        );
    }

    #[test]
    fn bad_input_says_why() {
        assert!(parsed(&["--resolution", "big"])
            .unwrap_err()
            .contains("WxH"));
        assert!(parsed(&["--frobnicate"])
            .unwrap_err()
            .contains("unknown option"));
        assert!(parsed(&["a.wavey", "b.wavey"])
            .unwrap_err()
            .contains("one game"));
    }
}
