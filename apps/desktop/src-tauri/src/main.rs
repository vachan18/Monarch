// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // Claude Code and Antigravity run this executable as a hook
    // (`--monarch-claude-code-hook --data-dir …`, `--monarch-antigravity-hook --data-dir …`).
    // That mode is handled before anything of the desktop app starts: no window, tray,
    // single-instance handshake or database. It reads the payload from stdin, forwards the
    // event and exits with status 0.
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(arg) if arg == monarch_claude_code::HOOK_ARG => {
            monarch_claude_code::hook::run(args);
            return ExitCode::SUCCESS;
        }
        Some(arg) if arg == monarch_antigravity::HOOK_ARG => {
            monarch_antigravity::hook::run(args);
            return ExitCode::SUCCESS;
        }
        Some(arg) if arg == monarch_desktop_lib::REMOVE_HOOKS_ARG => {
            return if monarch_desktop_lib::disconnect_for_uninstall() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        _ => {}
    }
    monarch_desktop_lib::run();
    ExitCode::SUCCESS
}
