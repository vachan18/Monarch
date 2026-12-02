//! Recorded alert sounds, embedded in the executable so they work in every build without
//! resolving resource paths. Files live in `src-tauri/sounds/`.

use monarch_notify::AlertSound;

const PERMISSION: &[u8] = include_bytes!("../../sounds/permission-needed.mp3");
const IMPORTANT: &[u8] = include_bytes!("../../sounds/notification-important.mp3");
const NOTIFICATION: &[u8] = include_bytes!("../../sounds/notification.mp3");

/// The MP3 data for `sound`.
#[must_use]
pub const fn mp3(sound: AlertSound) -> &'static [u8] {
    match sound {
        AlertSound::Permission => PERMISSION,
        AlertSound::Important => IMPORTANT,
        AlertSound::Notification => NOTIFICATION,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [AlertSound; 3] = [
        AlertSound::Permission,
        AlertSound::Important,
        AlertSound::Notification,
    ];

    #[test]
    fn every_sound_is_a_distinct_mp3() {
        for sound in ALL {
            let data = mp3(sound);
            assert!(data.starts_with(b"ID3"), "{sound:?} is MP3 with an ID3 tag");
            assert!(
                data.len() > 1_000 && data.len() < 512 * 1024,
                "{sound:?} size"
            );
        }
        assert_ne!(mp3(AlertSound::Permission), mp3(AlertSound::Important));
        assert_ne!(mp3(AlertSound::Important), mp3(AlertSound::Notification));
        assert_ne!(mp3(AlertSound::Permission), mp3(AlertSound::Notification));
    }
}
