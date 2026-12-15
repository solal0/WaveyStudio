//! Play (local)'s sound: `wavey_audio`'s mixer (shared with the Player)
//! at the player's Volume, on their Output Device.

use wavey_sim::audio::Voice;

/// The run's sound, alive as long as the run.
pub(crate) struct Mixer(wavey_audio::Mixer);

impl Mixer {
    /// At the player's Volume, on their Output Device.
    pub(crate) fn new() -> Mixer {
        let settings = crate::game_settings::get();
        Mixer(wavey_audio::Mixer::new(
            settings.master_volume,
            settings.output_device,
        ))
    }

    /// The Settings tab's Volume and Output Device.
    pub(crate) fn apply(&mut self, settings: &crate::game_settings::GameSettings) {
        self.0.set_volume(settings.master_volume);
        self.0.set_device(settings.output_device.clone());
    }

    /// What the viewed peer hears this frame; `playing` false mutes it.
    pub(crate) fn update(&self, voices: Vec<Voice>, graph: Vec<[f32; 2]>, playing: bool) {
        self.0.update(voices, graph, playing);
    }
}
