//! Selects inputs and output paths for offscreen battle inspection.
//!
//! The example binary parses these options and passes them to the inspector.

use super::{
    camera::CameraOptions, commands::CommandOptions, effect_result::EffectResultOptions,
    indexed_effect::IndexedEffectOptions, menu::MenuOptions, message::MessageOptions,
    outcome::OutcomeOptions, scenario::ScenarioOptions, timers::TimerOptions,
};

use anyhow::{bail, Result};
use clap::Parser;
use lifestream_vfs::Language;
use std::path::PathBuf;

/// Selects a formation stage and output file for offscreen inspection.
#[derive(Parser)]
pub struct Options {
    /// Installation or extracted data root supplied by the caller.
    #[arg(long, default_value = "./ff7")]
    pub(super) data_path: String,
    /// Language of the game files and the text: `en`, `fr`, `de` or `es`.
    #[arg(long, default_value = "en", value_parser = parse_language)]
    pub(super) language: Language,
    /// Logical formation ID whose stage and idle camera are selected.
    #[arg(long, default_value_t = 100)]
    pub(super) formation: u16,
    /// Optional split actor package displayed at the battle origin.
    #[arg(long, conflicts_with = "actors")]
    pub(super) model: Option<u16>,
    /// Equipped weapon mesh index in the selected actor package, from zero through fifteen.
    #[arg(long, requires = "model", value_parser = clap::value_parser!(u8).range(0..=15))]
    pub(super) weapon: Option<u8>,
    /// Displays occupied enemy formation slots with their startup poses.
    #[arg(long)]
    pub(super) actors: bool,
    /// Runs Battle Square rounds (mode bit `0x40`) with initial camera `0x60`.
    #[arg(long, requires_all = ["party", "ai"])]
    pub(super) battle_square: bool,
    /// Battle stage id, from 0 through 89, that replaces the formation's stage,
    /// as a boss shuffle swap does; the formation's cameras and layout stay.
    #[arg(long, conflicts_with = "battle_square")]
    pub(super) stage: Option<u16>,
    /// Anchor level from 1 through 99 that the enemies move toward in both
    /// directions, as the randomizer level scaling does.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=99))]
    pub(super) level_anchor: Option<u8>,
    /// Share of the level gap that the enemies close with `--level-anchor`, in percent.
    #[arg(long, default_value_t = 75, requires = "level_anchor", value_parser = clap::value_parser!(u8).range(0..=100))]
    pub(super) level_gap: u8,
    /// Scales the EXP and AP of the moved enemies with `--level-anchor`.
    #[arg(long, requires = "level_anchor")]
    pub(super) level_rewards: bool,
    /// Requests a preemptive strike, which formations with flag `0x10` accept.
    #[arg(long)]
    pub(super) preemptive: bool,
    /// Enables actor setup and selected automatic turn scripts.
    #[arg(long, requires = "actors")]
    pub(super) ai: bool,
    /// Initial AI status write: actor identity, bit address, width zero through three and value.
    #[arg(long, requires = "ai", num_args = 4, value_delimiter = ',')]
    pub(super) ai_status_write: Vec<u32>,
    /// Logic tick, actor identity, bit address, width and value written before fixed timers.
    #[arg(long, requires = "ai", num_args = 5, value_delimiter = ',')]
    pub(super) ai_status_write_at: Vec<u32>,
    /// Initial AI requests in groups of actor identity, command, argument, target lane mask and class.
    #[arg(long, requires = "ai", num_args = 5, value_delimiter = ',')]
    pub(super) ai_action: Vec<u32>,
    /// Weapon materia installs in groups of character ID, socket zero through seven, materia ID and AP.
    ///
    /// Installs apply to the kernel initial records before party preparation.
    #[arg(long, num_args = 4, requires = "party")]
    pub(super) equip_materia: Vec<u32>,
    /// Armor materia installs in groups of character ID, socket zero through seven, materia ID and AP.
    ///
    /// Installs apply after the extended equipment, before party preparation.
    #[arg(long, num_args = 4, requires = "party")]
    pub(super) equip_armor_materia: Vec<u32>,
    /// Extended equipment equipped before party preparation, in pairs of
    /// character ID and data file key, such as `10 black_materia`.
    #[arg(long, num_args = 2, requires = "party")]
    pub(super) extended_equipment: Vec<String>,
    /// Limit attacks learned before party preparation, in groups of character ID, level 1 through 4 and position 0 through 2.
    #[arg(long, num_args = 3, requires = "party")]
    pub(super) learn_limit: Vec<u8>,
    /// Character IDs assigned to physical party slots using kernel initial loadouts.
    #[arg(long, value_delimiter = ',', num_args = 1..=3, requires = "actors")]
    pub(super) party: Vec<u8>,
    /// Makes character ID 10 the playable Sephiroth of a randomizer game,
    /// with his join record at Cloud's start level, instead of the flashback guest.
    #[arg(long, requires = "party")]
    pub(super) playable_sephiroth: bool,
    /// Uses a development camera near the battle origin for model inspection.
    #[arg(long, conflicts_with = "camera_view")]
    pub(super) close_up: bool,
    /// Camera eye and focus XYZ in Bevy battle world units, replacing the formation's idle view.
    ///
    /// The view stays in place; opening and action camera programs do not run.
    #[arg(
        long,
        num_args = 6,
        value_delimiter = ',',
        allow_negative_numbers = true
    )]
    pub(super) camera_view: Vec<f32>,
    /// Prints fixed and interpolated model-point positions after capture.
    #[arg(long)]
    pub(super) points: bool,
    /// Base motion slot for model inspection, in package slot units.
    #[arg(long, default_value_t = 0)]
    pub(super) motion: u16,
    /// Selects an actor instruction stream for the model preview.
    #[arg(long, requires = "model", conflicts_with = "motion_once")]
    pub(super) actor_stream: Option<u8>,
    /// Plays the selected motion through its last frame and holds its final pose.
    #[arg(long)]
    pub(super) motion_once: bool,
    /// Number of 30 Hz stage and actor updates applied before capture.
    #[arg(long, default_value_t = 0)]
    pub(super) tick: u32,
    /// Ticks after which an extra capture is written beside the output, as `<stem>_<tick>.png`.
    ///
    /// Each capture uses the interpolation fraction of the final capture.
    #[arg(long, value_delimiter = ',')]
    pub(super) capture_ticks: Vec<u32>,
    /// Gameplay random seed used for starting gauges and command resolution.
    #[arg(long, default_value_t = 1)]
    pub(super) seed: u64,
    /// Speed, selection mode and fixed inspection hold conditions.
    #[command(flatten)]
    pub(super) timers: TimerOptions,
    /// Camera program override and saved Fixed camera setting.
    #[command(flatten)]
    pub(super) camera: CameraOptions,
    /// Fixed command selection and status injection for mechanics inspection.
    #[command(flatten)]
    pub(super) commands: CommandOptions,
    /// Semantic menu requests supplied at fixed inspection ticks.
    #[command(flatten)]
    pub(super) menu: MenuOptions,
    /// Combat ending execution and initial end/setup flags.
    #[command(flatten)]
    pub(super) outcome: OutcomeOptions,
    /// HP shortcuts and prepared ending scenarios.
    #[command(flatten)]
    pub(super) scenario: ScenarioOptions,
    /// Timed message injection for offscreen inspection.
    #[command(flatten)]
    pub(super) message: MessageOptions,
    /// Action-bound effect result cues and cancellation for inspection.
    #[command(flatten)]
    pub(super) effect_result: EffectResultOptions,
    /// Indexed script key override using the selected command's action bindings.
    #[command(flatten)]
    pub(super) indexed_effect: IndexedEffectOptions,
    /// Fraction between the previous and current tick, from zero through one.
    #[arg(long, default_value_t = 1.0)]
    pub(super) fraction: f32,
    /// Exports the composed stage history image before battle UI cameras.
    #[arg(long)]
    pub(super) history_image: bool,
    /// Presents the stage before the first tick so that action effects capture the opening stage image.
    ///
    /// Without it, the first history capture presents the stage at its birth tick.
    #[arg(long)]
    pub(super) history_warmup: bool,
    /// Lists the first formation using each stage without rendering.
    #[arg(long)]
    pub(super) list_stages: bool,
    /// Destination PNG path supplied by the caller.
    #[arg(long, required_unless_present = "list_stages")]
    pub(super) output: Option<PathBuf>,
    /// Output image width and height in pixels.
    #[arg(long, num_args = 2, default_values_t = [640, 480], value_parser = clap::value_parser!(u32).range(1..=8192))]
    pub(super) image_size: Vec<u32>,
}

/// Parses a `--language` value.
fn parse_language(value: &str) -> Result<Language> {
    Ok(match value {
        "en" => Language::En,
        "fr" => Language::Fr,
        "de" => Language::De,
        "es" => Language::Es,
        "ja" => Language::Ja,
        _ => bail!("language must be en, fr, de or es"),
    })
}
