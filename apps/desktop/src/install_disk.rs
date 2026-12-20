//! Ejects the installer's disk image on a Mac. A teacher opens the `.dmg`,
//! drags GraderCraft to Applications, and the disk stays on the desktop. A
//! disk image cannot run anything itself, so the installed app ejects it when
//! it starts.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Apple's tool for disk images.
const HDIUTIL: &str = "/usr/bin/hdiutil";

/// Eject the installer's disk when this is the installed app. Runs on a thread
/// of its own, so the window never waits for it. A disk that cannot be ejected
/// (a file on it is open) is left alone.
pub fn eject_in_background() {
    std::thread::spawn(|| {
        if std::env::current_exe().is_ok_and(|exe| is_installed(&exe, std::env::home_dir())) {
            eject();
        }
    });
}

/// Whether the app runs from an Applications folder. Started from the disk
/// itself, it must not eject the disk it runs from.
fn is_installed(exe: &Path, home: Option<PathBuf>) -> bool {
    exe.starts_with("/Applications")
        || home.is_some_and(|home| exe.starts_with(home.join("Applications")))
}

/// Eject every mounted GraderCraft installer.
fn eject() {
    let Ok(listing) = Command::new(HDIUTIL).arg("info").output() else {
        return;
    };
    for disk in mounted_images(&String::from_utf8_lossy(&listing.stdout)) {
        if is_installer(&disk) {
            // Never forced: macOS refuses while something on the disk is in use.
            let _ = Command::new(HDIUTIL)
                .args(["detach", "-quiet"])
                .arg(&disk)
                .status();
        }
    }
}

/// Where `hdiutil info` says disk images named GraderCraft are mounted. It
/// lists disk images only, so a USB stick of that name is never among them.
/// macOS adds a number to a second one: `/Volumes/GraderCraft 1`.
fn mounted_images(listing: &str) -> Vec<PathBuf> {
    listing
        .lines()
        .filter(|line| line.starts_with("/dev/"))
        .filter_map(|line| line.rsplit('\t').next())
        .filter(|place| {
            place
                .strip_prefix("/Volumes/GraderCraft")
                .is_some_and(|rest| {
                    rest.is_empty()
                        || rest.strip_prefix(' ').is_some_and(|number| {
                            !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
                        })
                })
        })
        .map(PathBuf::from)
        .collect()
}

/// Whether a disk holds what the installer does: the app, and the shortcut to
/// Applications that it is dragged onto.
fn is_installer(disk: &Path) -> bool {
    disk.join("GraderCraft.app").is_dir() && disk.join("Applications").is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_installed_app_ejects() {
        let home = || Some(PathBuf::from("/Users/a"));
        let exe =
            |folder: &str| PathBuf::from(format!("{folder}/GraderCraft.app/Contents/MacOS/x"));
        assert!(is_installed(&exe("/Applications"), home()));
        assert!(is_installed(&exe("/Users/a/Applications"), home()));
        // From the disk, from macOS's quarantine copy of it, and from a build.
        assert!(!is_installed(&exe("/Volumes/GraderCraft"), home()));
        assert!(!is_installed(
            &exe("/private/var/folders/AppTranslocation/1/d"),
            home()
        ));
        assert!(!is_installed(&exe("/Users/a/code/target/release"), None));
    }

    #[test]
    fn finds_mounted_gradercraft_images_only() {
        let listing = "image-path      : /Users/a/Downloads/GraderCraft-Mac.dmg\n\
            /dev/disk4\tGUID_partition_scheme\t\n\
            /dev/disk4s1\t48465300-0000-11AA\t/Volumes/GraderCraft\n\
            /dev/disk5s1\t48465300-0000-11AA\t/Volumes/GraderCraft 1\n\
            /dev/disk6s1\t48465300-0000-11AA\t/Volumes/GraderCraft backup\n\
            /dev/disk7s1\t48465300-0000-11AA\t/Volumes/Other\n";
        assert_eq!(
            mounted_images(listing),
            [
                PathBuf::from("/Volumes/GraderCraft"),
                PathBuf::from("/Volumes/GraderCraft 1")
            ]
        );
    }
}
