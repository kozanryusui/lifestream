//! Plays the sounds that Super Nova's main callback starts on main counters 481..=961.
//!
//! Dispatch mode `0x20` is the default effect sound; modes `0x28`, `0x29`
//! and `0x2a` address sound channels 1, 2 and 3. Every cue uses the center
//! pan `0x40`.
//!
//! | Main counter | Mode | Sound |
//! | ---: | --- | --- |
//! | 481 | `0x20` | `0x2e5` |
//! | 511 | `0x28` | `0x1b5` |
//! | 531 | `0x28` | `0x291` |
//! | 566 | `0x28` | `0x6f` |
//! | 656 | `0x28` | `0x1b5` |
//! | 686, 691, 696 | `0x28` | `0xfa` |
//! | 711 | `0x28`, `0x29` | `0x117`, `0x73` |
//! | 781 | `0x2a` | `0xa3` |
//! | 811 | `0x28` | `0x82` |
//! | 871 | `0x28` | `0x23c` |
//! | 961 | `0x28` | `0x189` |

use lifestream_battle::authoring::recipe::{EffectOperation, SoundRecipe, SoundVoice};

use lifestream_types::SoundChannel;

const DEFAULT_CUE_SOUND: u16 = 0x2e5;

/// Defines the main counter of the default effect sound `0x2e5`.
const DEFAULT_COUNTER: u32 = 481;

/// Lists the channel cues as main counter, channel and sound identifier.
const CUES: [(u32, SoundChannel, u16); 13] = [
    (511, SoundChannel::Channel1, 0x1b5),
    (531, SoundChannel::Channel1, 0x291),
    (566, SoundChannel::Channel1, 0x6f),
    (656, SoundChannel::Channel1, 0x1b5),
    (686, SoundChannel::Channel1, 0xfa),
    (691, SoundChannel::Channel1, 0xfa),
    (696, SoundChannel::Channel1, 0xfa),
    (711, SoundChannel::Channel1, 0x117),
    (711, SoundChannel::Channel2, 0x73),
    (781, SoundChannel::Channel3, 0xa3),
    (811, SoundChannel::Channel1, 0x82),
    (871, SoundChannel::Channel1, 0x23c),
    (961, SoundChannel::Channel1, 0x189),
];

/// Returns the sound operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    let mut operations = Vec::new();
    if counter == DEFAULT_COUNTER {
        operations.push(EffectOperation::sound(SoundRecipe::center(
            DEFAULT_CUE_SOUND,
        )));
    }
    for (_, channel, sound) in CUES.into_iter().filter(|(cue, ..)| *cue == counter) {
        operations.push(EffectOperation::Sound {
            voice: SoundVoice::Channel(channel),
            recipe: SoundRecipe::center(sound),
        });
    }
    operations
}
