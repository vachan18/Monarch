/// App commands callable from the frontend. `tauri-build` generates an `allow-<command>` /
/// `deny-<command>` permission for each, and declaring them makes Tauri enforce the
/// capabilities for app commands: a command is only callable from windows whose capability
/// grants its `allow-*` permission. Keep in sync with `generate_handler!` in `src/lib.rs`.
const COMMANDS: &[&str] = &[
    "get_settings",
    "set_widget_visible",
    "set_widget_expanded",
    "set_widget_always_on_top",
    "set_notifications_enabled",
    "set_launch_on_startup",
    "show_dashboard",
    "get_claude_code_status",
    "set_claude_code_enabled",
    "get_antigravity_status",
    "set_antigravity_enabled",
    "add_antigravity_workspace",
    "remove_antigravity_workspace",
    "set_notification_preferences",
    "get_notification_history",
    "set_notification_read",
    "mark_all_notifications_read",
    "dismiss_notification",
    "clear_notifications",
    "get_notification_system_status",
    "list_voices",
    "test_announcement",
    "get_voice_service_status",
    "set_elevenlabs_api_key",
    "remove_elevenlabs_api_key",
    "set_insight_preferences",
    "get_ai_status",
    "set_ai_api_key",
    "remove_ai_api_key",
    "get_analytics",
    "get_summary",
    "clear_ai_cache",
    "get_event_service",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
