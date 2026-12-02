//! Monarch notification policy, independent of Tauri and of the operating system.
//!
//! ```text
//! EngineUpdate ─► classify (category, text) ─► decide (priority, preferences, quiet hours,
//!                                              Windows state) ─► deduplicate ─► Dispatch
//! ```
//!
//! The desktop app subscribes to the engine's event bus, feeds each update to a [`Notifier`]
//! and delivers the resulting [`Dispatch`]: it records history, shows a Windows notification
//! and queues audio in an [`AnnouncementQueue`]: an [`AlertSound`] and/or speech. The
//! synthesized chimes in [`chime`] are the fallback when a recorded sound cannot be played.
//!
//! Permission alerts only point the user to the agent: nothing here approves, denies or
//! answers anything on the agent's behalf.

pub mod chime;
mod classify;
mod dedup;
mod model;
mod notifier;
mod policy;
mod preferences;
mod queue;
mod sound;

pub use classify::{Alert, MAX_BODY_CHARS, agent_label, category_of, classify, single_line};
pub use dedup::{DEFAULT_WINDOW_MS, Deduplicator};
pub use model::{Category, Priority};
pub use notifier::{DEFAULT_STALE_AFTER_MS, Dispatch, Notifier};
pub use policy::{Decision, Environment, SystemState, decide};
pub use preferences::{
    AgentPreferenceSet, AgentPreferences, AlertStyle, DEFAULT_ELEVENLABS_VOICE_ID,
    MAX_ELEVENLABS_VOICE_ID_LEN, MAX_VOICE_NAME_LEN, MAX_VOICE_RATE, MAX_VOLUME, MIN_VOICE_RATE,
    MINUTES_PER_DAY, NotificationPreferences, QuietHours, VoiceProvider,
    is_valid_elevenlabs_voice_id,
};
pub use queue::{Announcement, AnnouncementQueue, PushOutcome};
pub use sound::AlertSound;
