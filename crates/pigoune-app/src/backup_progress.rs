use gettextrs::{gettext, ngettext};
use gtk::glib;
use pigoune_core::{BackupPhase, BackupProgress};

pub fn phase_text(phase: BackupPhase) -> String {
    match phase {
        BackupPhase::Writing => gettext("Writing the archive…"),
        BackupPhase::Verifying => gettext("Verifying the archive…"),
        BackupPhase::Restoring => gettext("Restoring…"),
    }
}

pub fn status_text(progress: &BackupProgress) -> String {
    gettext("{done} of {total}")
        .replace("{done}", &size_text(progress.done))
        .replace("{total}", &size_text(progress.total))
}

pub fn missing_text(assets: usize) -> String {
    ngettext(
        "{count} asset has no readable file and is not in the archive.",
        "{count} assets have no readable file and are not in the archive.",
        u32::try_from(assets).unwrap_or(u32::MAX),
    )
    .replace("{count}", &assets.to_string())
}

pub fn size_text(bytes: u64) -> String {
    glib::format_size(bytes).to_string()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a progress bar does not need exact byte counts beyond 2^52"
)]
pub fn fraction(progress: &BackupProgress) -> f64 {
    if progress.total == 0 {
        return 0.0;
    }
    (progress.done as f64 / progress.total as f64).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::fraction;
    use pigoune_core::{BackupPhase, BackupProgress};

    fn progress(done: u64, total: u64) -> BackupProgress {
        BackupProgress {
            phase: BackupPhase::Writing,
            done,
            total,
        }
    }

    #[test]
    fn the_bar_follows_the_bytes_and_never_overshoots() {
        assert!((fraction(&progress(50, 200)) - 0.25).abs() < f64::EPSILON);
        assert!((fraction(&progress(300, 200)) - 1.0).abs() < f64::EPSILON);
        assert!(fraction(&progress(5, 0)).abs() < f64::EPSILON);
    }
}
