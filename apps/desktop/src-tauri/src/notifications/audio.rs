//! Plays queued chimes and announcements one at a time on a dedicated thread.
//!
//! Playback blocks (speech takes seconds), so it runs on its own OS thread rather than on the
//! async runtime. The queue is bounded and deduplicated (see `monarch_notify::queue`), so a
//! burst of alerts never builds up a long backlog of speech. Volume, voice and style are read
//! from the settings when an item is played, so changes apply immediately.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use monarch_notify::{
    AlertStyle, Announcement, AnnouncementQueue, PushOutcome, VoiceProvider, chime,
};

use super::elevenlabs::{CloudError, ElevenLabs};
use super::{now_ms, platform, sounds};
use crate::settings::SettingsStore;

#[derive(Default)]
struct State {
    queue: AnnouncementQueue,
    shutdown: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct AudioQueue {
    shared: Arc<Shared>,
}

impl AudioQueue {
    pub fn start(store: Arc<SettingsStore>, cloud: Arc<ElevenLabs>) -> Self {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("monarch-audio".to_owned())
            .spawn(move || run(&worker, &store, &cloud));
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start the audio thread; sounds and voice are off");
            shared.lock().shutdown = true;
        }
        Self { shared }
    }

    pub fn enqueue(&self, announcement: Announcement) -> PushOutcome {
        let mut state = self.shared.lock();
        if state.shutdown {
            return PushOutcome::Dropped;
        }
        let outcome = state.queue.push(announcement);
        drop(state);
        self.shared.wake.notify_one();
        outcome
    }

    /// Drops pending announcements and stops the thread after the current one.
    pub fn shutdown(&self) {
        let mut state = self.shared.lock();
        state.shutdown = true;
        state.queue.clear();
        drop(state);
        self.shared.wake.notify_one();
    }
}

fn run(shared: &Shared, store: &SettingsStore, cloud: &ElevenLabs) {
    loop {
        let next = {
            let mut state = shared.lock();
            loop {
                if state.shutdown {
                    return;
                }
                if let Some(next) = state.queue.pop(now_ms()) {
                    break next;
                }
                state = shared
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        play(&next, store, cloud);
    }
}

fn play(announcement: &Announcement, store: &SettingsStore, cloud: &ElevenLabs) {
    let prefs = store.snapshot().notifications;
    if prefs.alert_style == AlertStyle::Silent {
        return; // Switched to silent while this was waiting.
    }
    if let Some(sound) = announcement.sound {
        let volume = f64::from(prefs.sound_volume) / 100.0;
        if let Err(error) = platform::play_alert_mp3(sounds::mp3(sound), volume) {
            tracing::warn!(%error, ?sound, "could not play the alert sound; using the chime");
            if let Err(error) = platform::play_wav(&chime::wav(announcement.priority), volume) {
                tracing::warn!(%error, "could not play the fallback chime");
            }
        }
    }
    if let Some(text) = &announcement.speech
        && prefs.alert_style == AlertStyle::Voice
    {
        let volume = f64::from(prefs.voice_volume) / 100.0;
        let rate = f64::from(prefs.voice_rate) / 100.0;
        if prefs.voice_provider == VoiceProvider::ElevenLabs {
            match cloud.synthesize(&prefs.elevenlabs_voice_id, text) {
                Ok(mp3) => match platform::play_mp3(&mp3, volume, rate) {
                    Ok(()) => return,
                    Err(error) => tracing::warn!(%error, "could not play ElevenLabs speech"),
                },
                Err(CloudError::NoKey) => {
                    tracing::debug!("no ElevenLabs API key; using the Windows voice");
                }
                Err(error) => {
                    tracing::warn!(%error, "ElevenLabs unavailable; using the Windows voice");
                }
            }
        }
        // Local Windows voice: the default fallback whenever ElevenLabs cannot be used.
        if let Err(error) = platform::speak(text, prefs.voice_name.as_deref(), volume, rate) {
            tracing::warn!(%error, "could not speak the announcement");
        }
    }
}
