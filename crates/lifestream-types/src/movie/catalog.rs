//! Maps movie identifiers to movie files, camera packets and playback modes.
//!
//! Movie ids below `0x14` select the same movie on every disc. Ids from `0x14`
//! select a movie of the current disc. The table reproduces the movie table
//! of the original executable.

use crate::MovieId;

/// Selects what playback does at the end of the movie stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoviePlayback {
    /// Marks the movie complete at end of stream.
    Once,
    /// Seeks back to the start at end of stream.
    Loop,
}

/// Describes the files and playback mode of a movie.
#[derive(Debug)]
pub struct MovieEntry {
    /// Movie file name; [`movie_path`] resolves its directory.
    pub file: &'static str,
    /// Camera-packet file name in `cd/moviecam.lgp`; absent when the movie keeps the scene camera.
    pub camera: Option<&'static str>,
    /// End-of-stream behavior.
    pub playback: MoviePlayback,
}

/// Builds a [`MovieEntry`] from movie playback parameters.
macro_rules! movie {
    ($file:literal, $camera:expr, once) => {
        MovieEntry {
            file: $file,
            camera: $camera,
            playback: MoviePlayback::Once,
        }
    };
    ($file:literal, $camera:expr, loop) => {
        MovieEntry {
            file: $file,
            camera: $camera,
            playback: MoviePlayback::Loop,
        }
    };
}

/// Stores movie entries shared by every disc for movie ids `0x00..=0x13`.
const COMMON_MOVIES: [MovieEntry; 20] = [
    movie!("fship2.avi", Some("fship2.cam"), once),
    movie!("fship2n.avi", Some("fship2n.cam"), once),
    movie!("d_ropego.avi", Some("dropego.cam"), once),
    movie!("d_ropein.avi", Some("dropein.cam"), once),
    movie!("u_ropein.avi", Some("uropein.cam"), once),
    movie!("u_ropego.avi", Some("uropego.cam"), once),
    movie!("gold2.avi", Some("gold2.cam"), once),
    movie!("gold3.avi", Some("gold3.cam"), once),
    movie!("gold4.avi", Some("gold4.cam"), once),
    movie!("gold6.avi", Some("gold6.cam"), once),
    movie!("gold5.avi", Some("gold5.cam"), once),
    movie!("boogup.avi", Some("boogup.cam"), once),
    movie!("boogdown.avi", Some("boogdown.cam"), once),
    movie!("junair_u.avi", Some("junaird.cam"), once),
    movie!("junair_d.avi", Some("junairu.cam"), once),
    movie!("junelein.avi", Some("junelein.cam"), once),
    movie!("junelego.avi", Some("junelego.cam"), once),
    movie!("junin_in.avi", Some("junin_in.cam"), once),
    movie!("junin_go.avi", Some("junin_go.cam"), once),
    movie!("moriya.avi", Some("moriya.cam"), once),
];

/// Stores disc 1 movie entries for movie ids `0x14..=0x35`.
const DISC_1_MOVIES: [MovieEntry; 34] = [
    movie!("mkup.avi", Some("mkup.cam"), once),
    movie!("northmk.avi", Some("northmk.cam"), once),
    movie!("mk8.avi", Some("mk8.cam"), once),
    movie!("ontrain.avi", Some("ontrain.cam"), once),
    movie!("mainplr.avi", Some("mainplr.cam"), once),
    movie!("smk.avi", Some("smk.cam"), once),
    movie!("southmk.avi", Some("southmk.cam"), once),
    movie!("plrexp.avi", Some("plrexp.cam"), once),
    movie!("fallpl.avi", Some("fallpl.cam"), once),
    movie!("monitor.avi", Some("monitor.cam"), once),
    movie!("bike.avi", Some("bikeget.cam"), once),
    movie!("mtnvl.avi", Some("mtnvl.cam"), once),
    movie!("mtnvl2.avi", Some("mtnvl2.cam"), once),
    movie!("brgnvl.avi", Some("brgnvl.cam"), once),
    movie!("nvlmk.avi", Some("nvlmk.cam"), once),
    movie!("nivlsfs.avi", Some("nivlsfs.cam"), once),
    movie!("jenova_e.avi", None, once),
    movie!("junon.avi", Some("junon.cam"), once),
    movie!("hiwind0.avi", Some("hiwind0.cam"), once),
    movie!("mtcrl.avi", Some("mtcrl.cam"), once),
    movie!("gold1.avi", Some("gold1.cam"), once),
    movie!("biskdead.avi", Some("biskdead.cam"), once),
    movie!("boogdemo.avi", Some("boogdemo.cam"), once),
    movie!("boogstar.avi", Some("boogstar.cam"), once),
    movie!("setogake.avi", Some("setogake.cam"), once),
    movie!("rcktfail.avi", Some("rcktfail.cam"), once),
    movie!("jairofly.avi", Some("jairofly.cam"), once),
    movie!("jairofal.avi", Some("jairofal.cam"), once),
    movie!("gold7.avi", Some("gold7.cam"), once),
    movie!("gold7_2.avi", Some("gold7_2.cam"), once),
    movie!("earithdd.avi", Some("earithdd.cam"), once),
    movie!("funeral.avi", Some("funeral.cam"), once),
    movie!("car_1209.avi", Some("car_1209.cam"), once),
    movie!("opening.avi", Some("opening.cam"), once),
];

/// Stores disc 2 movie entries for movie ids `0x14..=0x3C`.
const DISC_2_MOVIES: [MovieEntry; 41] = [
    movie!("greatpit.avi", Some("greatpit.cam"), once),
    movie!("c_scene1.avi", Some("cscene1.cam"), once),
    movie!("c_scene2.avi", Some("cscene2.cam"), once),
    movie!("c_scene3.avi", Some("cscene3.cam"), once),
    movie!("biglight.avi", Some("biglight.cam"), once),
    movie!("meteosky.avi", Some("meteosky.cam"), once),
    movie!("weapon0.avi", Some("weapon0.cam"), once),
    movie!("weapon1.avi", Some("weapon1.cam"), once),
    movie!("weapon2.avi", Some("weapon2.cam"), once),
    movie!("weapon3.avi", Some("weapon3.cam"), once),
    movie!("weapon4.avi", Some("weapon4.cam"), once),
    movie!("weapon5.avi", Some("weapon5.cam"), once),
    movie!("hwindfly.avi", Some("hwindfly.cam"), once),
    movie!("phoenix.avi", Some("phoenix.cam"), once),
    movie!("nrcrl.avi", Some("nrcrl.cam"), once),
    movie!("nrcrl_b.avi", Some("nrcrlb.cam"), once),
    movie!("dumcrush.avi", Some("dumcrush.cam"), once),
    movie!("zmind01.avi", Some("zmind11.cam"), once),
    movie!("zmind02.avi", Some("zmind21.cam"), once),
    movie!("zmind03.avi", Some("zmind31.cam"), once),
    movie!("gelnica.avi", Some("gelnica.cam"), once),
    movie!("rcketoff.avi", Some("rcketoff.cam"), once),
    movie!("white2.avi", None, loop),
    movie!("junsea.avi", Some("junsea.cam"), once),
    movie!("rckethit0.avi", Some("rckthit.cam"), once),
    movie!("rckethit1.avi", Some("rckthit2.cam"), once),
    movie!("meteofix.avi", Some("meteofix.cam"), once),
    movie!("canonon.avi", Some("canonon.cam"), once),
    movie!("feelwin0.avi", Some("feelwin0.cam"), once),
    movie!("feelwin1.avi", Some("feelwin1.cam"), once),
    movie!("canonht1.avi", Some("canonht1.cam"), once),
    movie!("canonht2.avi", Some("canonht2.cam"), once),
    movie!("canonh3f.avi", Some("canonh3f.cam"), once),
    movie!("parashot.avi", Some("parashot.cam"), once),
    movie!("hwindjet.avi", Some("hwindjet.cam"), once),
    movie!("canonht0.avi", Some("canonht0.cam"), once),
    movie!("wh2e2.avi", Some("wh2e2.cam"), once),
    movie!("loslake1.avi", Some("loslake1.cam"), once),
    movie!("lslmv.avi", Some("lslmv.cam"), once),
    movie!("canonh1p.avi", Some("canonh1p.cam"), once),
    movie!("canon.avi", Some("canon.cam"), once),
];

/// Stores disc 3 movie entries for movie ids `0x14..=0x1D`.
const DISC_3_MOVIES: [MovieEntry; 10] = [
    movie!("last4_2.avi", None, loop),
    movie!("last4_3.avi", None, loop),
    movie!("last4_4.avi", Some("last4_4.cam"), once),
    movie!("lastmap.avi", None, loop),
    movie!("lastflor.avi", Some("lastflor.cam"), once),
    movie!("ending1.avi", Some("ending1.cam"), once),
    movie!("ending3.avi", Some("ending3.cam"), once),
    movie!("fcar.avi", Some("fcar.cam"), once),
    movie!("white2.avi", None, loop),
    movie!("ending2.avi", Some("ending2.cam"), once),
];

/// Stores disc-specific movie entries indexed by `disk_id - 1` and `movie_id - 0x14`.
const DISC_MOVIES: [&[MovieEntry]; 3] = [&DISC_1_MOVIES, &DISC_2_MOVIES, &DISC_3_MOVIES];

/// Lists the movie files that the Steam release keeps in the language directory.
const LOCALIZED_MOVIES: [&str; 2] = ["ending2.avi", "jenova_e.avi"];

/// Returns the VFS path of a movie file.
///
/// `ending2.avi` and `jenova_e.avi` are in the language directory of the
/// selected language, which resolves at `ff7/data/lang/movies`; every other
/// movie is in `ff7/data/movies`.
pub fn movie_path(file: &str) -> String {
    if LOCALIZED_MOVIES.contains(&file) {
        format!("ff7/data/lang/movies/{file}")
    } else {
        format!("ff7/data/movies/{file}")
    }
}

/// Returns the catalog entry of a movie, or `None` for ids without a movie on the disc.
pub fn movie_entry(movie: &MovieId) -> Option<&'static MovieEntry> {
    if movie.id < 0x14 {
        return COMMON_MOVIES.get(usize::from(movie.id));
    }

    let disc_index = usize::from(movie.disc.checked_sub(1)?);
    let movie_index = usize::from(movie.id - 0x14);

    DISC_MOVIES
        .get(disc_index)
        .and_then(|movies| movies.get(movie_index))
}
