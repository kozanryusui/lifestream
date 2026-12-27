//! Battle-specific compatibility quirks live here.
//!
//! The battle implementation keeps behavior that the data does not express in
//! this module instead of scattering checks through the actor and effect
//! loaders. Call sites import [`crate::quirks`] and use explicit paths such as
//! [`soul_fire::draws_additive`] so exceptions stay visible where they affect
//! normal data flow.

/// Soul Fire (enemy `0x8a`, model `fi`) compatibility behavior.
pub(crate) mod soul_fire {
    /// Returns whether a textured group of the polygon member `path` draws additively.
    ///
    /// The flame group of `battle/fiam` stores blend mode 0 with replacement
    /// alpha `0x80`, which draws it as a dull half blend. Original screenshots
    /// of formation 555 show saturated yellow flames, about `(254, 255, 8)`
    /// where the palette holds `(197, 123, 0)`, while the near-black texels
    /// around the flame tips vanish. Additive blending of full texel colors
    /// with the front and back faces of the flame diamond matches both, so the
    /// group draws additively, without culling or depth writes.
    pub(crate) fn draws_additive(path: &str) -> bool {
        path.ends_with("/fiam")
    }
}

/// Sephiroth's party model (package 468, `saaa`) compatibility behavior.
///
/// His model has no low-HP pose and no dead pose: streams 1 and 2 play motion
/// 0, his idle stance. Vincent's model (package 473) has the same torso, leg
/// and arm joints, so his poses drive those joints. Hair and coat keep
/// Sephiroth's own motion data.
pub(crate) mod sephiroth {
    use crate::actor::motion::{ActorMotion, ActorPose};

    use anyhow::{bail, ensure, Context, Result};
    use bevy::prelude::{Mat3, Quat, Transform, Vec3};
    use lifestream_formats::battle::{ActorScripts, StreamSlot};
    use lifestream_formats::CharacterId;
    use lifestream_render::model::skeleton::Skeleton;
    use std::sync::Arc;

    /// Party package number of Sephiroth's battle model.
    pub(crate) const PACKAGE: u16 = 468;

    /// Returns the stream that `character` plays for a command stream.
    ///
    /// Several command streams of his model strike with motion 0, his idle
    /// stance, where other party models play an attack motion. Sephiroth
    /// plays his attack stream `0x14` for them instead:
    ///
    /// | Streams | Command |
    /// | --- | --- |
    /// | `0x15` | Slash-All, and Attack or Mug on several targets or with Long Range |
    /// | `0x22`, `0x23` | Steal |
    /// | `0x25` | Mug on several targets |
    /// | `0x28`, `0x29` | Morph |
    /// | `0x2a`, `0x2b` | Deathblow |
    ///
    /// Sense (`0x26`, `0x27`) and Manipulate (`0x2c`, `0x2d`) strike nobody;
    /// they keep their streams. The 2x-Cut and 4x-Cut passes keep their
    /// streams, which [`rewrite_streams`] changes. Other characters keep
    /// every stream.
    pub(crate) fn command_stream(character: &CharacterId, stream: u8) -> u8 {
        match stream {
            0x15 | 0x22 | 0x23 | 0x25 | 0x28..=0x2b if *character == CharacterId::Sephiroth => 0x14,
            stream => stream,
        }
    }

    /// Streams that [`rewrite_streams`] replaces, with the start of their
    /// original body and the new body.
    ///
    /// | Stream | Command | New body |
    /// | --- | --- | --- |
    /// | `0x17` | Last 2x-Cut pass | The swing of the attack stream `0x14` (strike at motion frame 2, motions `0x1e` and `0x1c`) in place of the strike in motion 0, then the return |
    /// | `0x19`, `0x1a` | 4x-Cut passes 2 and 3 | The same swing at the target, without the return |
    /// | `0x20`, `0x21` | Item on a party member, on an enemy | Motions 9 and 10 have 1 frame; a wait of 13 and 14 ticks after them gives them the 14 and 15 frames of the other party models |
    /// | `0x12` | Blown away by an attack | The stream of the other party models: slide 400 units back over 6 ticks, then hide the model; his own stream plays motion `0x0b` in an endless loop, so the action never ends |
    /// | `0x09` | Cover | The cover stream of the other party models: move in front of the covered member, motion 8 (1 frame, as theirs), a wait of 15 ticks, then the move back home; his own stream plays motion 8 only |
    ///
    /// The first pass of each command (`0x16`, `0x18`) runs to the target and
    /// swings there, and the last 4x-Cut pass (`0x1b`) swings and returns, so
    /// these keep their bodies. Without the item wait, the item effect starts
    /// before the item sound of the stream (sound `0x15` after 6 ticks), and
    /// that sound stops the sound of the effect.
    const REWRITES: [(usize, &[u8], &[u8]); 7] = [
        (
            0x17,
            &[0xf7, 0x02, 0x00, 0x00, 0xfa, 0xf0, 0x1d, 0xe5, 0xee],
            &[0xf7, 0x02, 0x1e, 0x1c, 0xfa, 0xf0, 0x1d, 0xe5, 0xee],
        ),
        (
            0x19,
            &[
                0xe5, 0xbd, 0xb0, 0x04, 0x00, 0x00, 0xf0, 0xf7, 0x06, 0x00, 0xee,
            ],
            &[
                0xe5, 0xbd, 0xb0, 0x04, 0x00, 0x00, 0xf0, 0xf7, 0x02, 0x1e, 0x1c, 0xee,
            ],
        ),
        (
            0x1a,
            &[
                0xe5, 0xbd, 0xb0, 0x04, 0x00, 0x00, 0xf0, 0xf7, 0x08, 0x00, 0xee,
            ],
            &[
                0xe5, 0xbd, 0xb0, 0x04, 0x00, 0x00, 0xf0, 0xf7, 0x02, 0x1e, 0x1c, 0xee,
            ],
        ),
        (
            0x20,
            &[
                0xe8, 0xfc, 0x03, 0xed, 0xd8, 0x06, 0x15, 0x00, 0x09, 0xea, 0xeb, 0xf4, 0x0a, 0xf3,
                0x04, 0xfa, 0xe5, 0xee,
            ],
            &[
                0xe8, 0xfc, 0x03, 0xed, 0xd8, 0x06, 0x15, 0x00, 0x09, 0xf4, 0x0d, 0xf3, 0xea, 0xeb,
                0xf4, 0x0a, 0xf3, 0x04, 0xfa, 0xe5, 0xee,
            ],
        ),
        (
            0x21,
            &[
                0xe8, 0xfc, 0x03, 0xed, 0xd8, 0x06, 0x15, 0x00, 0x0a, 0xea, 0xeb, 0xf4, 0x0a, 0xf3,
                0x04, 0xfa, 0xe5, 0xee,
            ],
            &[
                0xe8, 0xfc, 0x03, 0xed, 0xd8, 0x06, 0x15, 0x00, 0x0a, 0xf4, 0x0e, 0xf3, 0xea, 0xeb,
                0xf4, 0x0a, 0xf3, 0x04, 0xfa, 0xe5, 0xee,
            ],
        ),
        (
            0x12,
            &[0x0b, 0xfe, 0xc0],
            &[0xe5, 0xc4, 0x90, 0x01, 0x06, 0x12, 0xe7, 0x00, 0xf1],
        ),
        (
            0x09,
            &[0x08, 0xee],
            &[
                0xab, 0x90, 0x01, 0x00, 0x00, 0x08, 0xf4, 0x0f, 0xf3, 0xfa, 0xe5, 0xa6, 0xee,
            ],
        ),
    ];

    /// Gives Sephiroth's cut passes his attack swing, his item streams the
    /// motion length of the other party models, and his cover and blown-away
    /// streams their movement.
    ///
    /// The new bodies of [`REWRITES`] go to the end of the program bytes, and
    /// the streams start there. Modified data whose streams do not start with
    /// the original bodies fails and stays unchanged.
    pub(crate) fn rewrite_streams(scripts: Option<&mut Arc<ActorScripts>>) -> Result<()> {
        let scripts = scripts
            .and_then(Arc::get_mut)
            .context("Sephiroth's model has no unique program")?;
        for (stream, original, _) in REWRITES {
            let Some(StreamSlot::Entry { offset }) = scripts.streams.get(stream).copied() else {
                bail!("stream {stream:#x} has no entry");
            };
            ensure!(
                scripts.bytes.get(offset..offset + original.len()) == Some(original),
                "stream {stream:#x} has another body"
            );
        }
        for (stream, _, body) in REWRITES {
            let offset = scripts.bytes.len();
            scripts.bytes.extend_from_slice(body);
            *scripts
                .streams
                .get_mut(stream)
                .context("stream is absent")? = StreamSlot::Entry { offset };
        }
        Ok(())
    }

    /// Party package number of Vincent's battle model, which supplies the poses.
    pub(crate) const DONOR: u16 = 473;
    /// Vincent's low-HP motion, played by his stream 1.
    pub(crate) const DONOR_WEAK: usize = 1;
    /// Vincent's dead motion, played by his stream 2.
    pub(crate) const DONOR_DEAD: usize = 6;
    /// Sephiroth's idle motion; it supplies the hair and coat of both poses
    /// and the grip of the Masamune.
    const IDLE: usize = 0;
    /// Party stream of the low-HP idle.
    const WEAK_STREAM: usize = 1;
    /// Party stream of the dead idle.
    const DEAD_STREAM: usize = 2;
    /// Empty body slot below the Limit slots `0x2c..=0x33` that receives the
    /// low-HP pose; its weapon track is slot 73.
    const WEAK_SLOT: u8 = 21;
    /// Empty body slot that receives the dead pose; its weapon track is slot 72.
    const DEAD_SLOT: u8 = 20;
    /// Body slots that have weapon tracks; the track of body slot `n` is slot `n + 52`.
    const WEAPON_OFFSET: usize = 52;
    /// Sephiroth joints with the Vincent joint whose rotation they take.
    ///
    /// Torso and head (0 to 2), both legs (Sephiroth 20 to 25 and 32 to 36,
    /// Vincent 26 to 31 and 32 to 36) and both arms (37 to 46 in both). The
    /// other joints are Sephiroth's hair (3 to 19) and coat flaps (26 to 31).
    const JOINT_MAP: [(usize, usize); 24] = [
        (0, 0),
        (1, 1),
        (2, 2),
        (20, 26),
        (21, 27),
        (22, 28),
        (23, 29),
        (24, 30),
        (25, 31),
        (32, 32),
        (33, 33),
        (34, 34),
        (35, 35),
        (36, 36),
        (37, 37),
        (38, 38),
        (39, 39),
        (40, 40),
        (41, 41),
        (42, 42),
        (43, 43),
        (44, 44),
        (45, 45),
        (46, 46),
    ];
    /// Sephiroth joint that holds the Masamune.
    const HAND: usize = 41;

    /// Vincent's poses that Sephiroth borrows, decoded on Vincent's skeleton.
    pub(crate) struct DonorPoses {
        /// Low-HP motion frames.
        pub weak: ActorMotion,
        /// Dead motion frames.
        pub dead: ActorMotion,
    }

    /// Gives Sephiroth's model a low-HP and a dead pose from Vincent's poses.
    ///
    /// Each frame takes the root, torso, leg and arm rotations of Vincent's
    /// frame and the hair and coat rotations of Sephiroth's idle frames. The
    /// Masamune keeps its offset to his hand from his idle frame 0; in the
    /// dead pose it lies flat on the ground. Streams 1 and 2 then play the new
    /// slots. Modified data whose streams do not start with motion 0, or whose
    /// target slots hold poses, fails and stays unchanged.
    pub(crate) fn borrow_poses(
        skeleton: &Skeleton,
        donor: &DonorPoses,
        scripts: Option<&mut Arc<ActorScripts>>,
        motions: &mut [Result<ActorMotion, String>],
    ) -> Result<()> {
        let scripts = scripts
            .and_then(Arc::get_mut)
            .context("Sephiroth's model has no unique program")?;
        let weak_entry = motion_entry(scripts, WEAK_STREAM)?;
        let dead_entry = motion_entry(scripts, DEAD_STREAM)?;
        for slot in [WEAK_SLOT, DEAD_SLOT] {
            ensure!(
                motions.get(usize::from(slot)).is_some_and(|motion| motion
                    .as_ref()
                    .map_or(true, |motion| motion.frames.is_empty())),
                "body slot {slot} already holds a pose"
            );
        }
        let frame = |slot: usize, index: usize| -> Result<ActorPose> {
            let motion = motions
                .get(slot)
                .and_then(|motion| motion.as_ref().ok())
                .with_context(|| format!("body slot {slot} has no pose"))?;
            motion
                .frames
                .get(index % motion.frames.len().max(1))
                .cloned()
                .with_context(|| format!("body slot {slot} has no frame"))
        };
        let idle = frame(IDLE, 0)?;
        let weapon_idle = frame(IDLE + WEAPON_OFFSET, 0)?;
        let hand = model_space(skeleton, &idle)
            .get(HAND)
            .copied()
            .context("hand joint is absent")?;
        // The weapon root and the body root share the actor placement space.
        let grip = hand.compute_affine().inverse() * pose_root(&weapon_idle).compute_affine();
        let mut weak = Vec::new();
        for (index, source) in donor.weak.frames.iter().enumerate() {
            weak.push(merge(source, &frame(IDLE, index)?)?);
        }
        let mut dead = Vec::new();
        for source in &donor.dead.frames {
            dead.push(merge(source, &frame(IDLE, 0)?)?);
        }
        for (slot, frames) in [(WEAK_SLOT, weak), (DEAD_SLOT, dead)] {
            let mut weapon = Vec::with_capacity(frames.len());
            for pose in &frames {
                let hand = model_space(skeleton, pose)
                    .get(HAND)
                    .copied()
                    .context("hand joint is absent")?;
                let (_, rotation, translation) =
                    (hand.compute_affine() * grip).to_scale_rotation_translation();
                let rotation = if slot == DEAD_SLOT {
                    lie_flat(rotation)
                } else {
                    rotation
                };
                weapon.push(ActorPose {
                    translation,
                    rotations: vec![rotation],
                    // Effects read native angles only from body joints.
                    angles: weapon_idle.angles.clone(),
                });
            }
            let body = usize::from(slot);
            *motions
                .get_mut(body + WEAPON_OFFSET)
                .context("weapon track is absent")? = Ok(ActorMotion { frames: weapon });
            *motions.get_mut(body).context("body slot is absent")? = Ok(ActorMotion { frames });
        }
        *scripts
            .bytes
            .get_mut(weak_entry)
            .context("stream 1 is absent")? = WEAK_SLOT;
        *scripts
            .bytes
            .get_mut(dead_entry)
            .context("stream 2 is absent")? = DEAD_SLOT;
        Ok(())
    }

    /// Lays the Masamune on the ground in the direction that its blade points.
    ///
    /// The blade runs along the weapon's local Z axis. Its direction loses the
    /// vertical part, and local X points up, so the blade and its curve lie
    /// flat. A vertical blade keeps its rotation.
    fn lie_flat(rotation: Quat) -> Quat {
        let blade = rotation * Vec3::Z;
        let z = Vec3::new(blade.x, 0.0, blade.z).normalize_or_zero();
        if z == Vec3::ZERO {
            return rotation;
        }
        let x = Vec3::Y;
        Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
    }

    /// Returns the byte offset of a stream that starts with motion 0.
    fn motion_entry(scripts: &ActorScripts, stream: usize) -> Result<usize> {
        let Some(StreamSlot::Entry { offset }) = scripts.streams.get(stream).copied() else {
            bail!("stream {stream} has no entry");
        };
        ensure!(
            scripts.bytes.get(offset) == Some(&0),
            "stream {stream} does not start with motion 0"
        );
        Ok(offset)
    }

    /// Returns `own` with the root, torso, leg and arm rotations of `donor`.
    fn merge(donor: &ActorPose, own: &ActorPose) -> Result<ActorPose> {
        let mut pose = own.clone();
        pose.translation = donor.translation;
        // Index 0 is the implicit root; joint `n` is index `n + 1`.
        for index in
            std::iter::once((0, 0)).chain(JOINT_MAP.iter().map(|(own, donor)| (own + 1, donor + 1)))
        {
            let (target, source) = index;
            *pose.rotations.get_mut(target).context("joint is absent")? = *donor
                .rotations
                .get(source)
                .context("donor joint is absent")?;
            *pose.angles.get_mut(target).context("joint is absent")? =
                *donor.angles.get(source).context("donor joint is absent")?;
        }
        Ok(pose)
    }

    /// Returns the root transform of a pose in actor placement space.
    fn pose_root(pose: &ActorPose) -> Transform {
        Transform {
            translation: pose.translation,
            rotation: pose.rotations.first().copied().unwrap_or_default(),
            scale: Vec3::ONE,
        }
    }

    /// Returns every joint transform of a pose in actor placement space.
    fn model_space(skeleton: &Skeleton, pose: &ActorPose) -> Vec<Transform> {
        let root = pose_root(pose);
        let mut joints: Vec<Transform> = Vec::with_capacity(skeleton.joints.len());
        for (index, joint) in skeleton.joints.iter().enumerate() {
            let parent = joint
                .parent
                .and_then(|parent| joints.get(parent))
                .copied()
                .unwrap_or(root);
            let local = Transform {
                translation: joint.translation,
                rotation: pose.rotations.get(index + 1).copied().unwrap_or_default(),
                scale: Vec3::ONE,
            };
            joints.push(parent * local);
        }
        joints
    }
}
