// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use is_elevated::is_elevated;

fn main() {
    if !is_elevated() {
        use native_dialog::{MessageDialog, MessageType};
        MessageDialog::new()
            .set_type(MessageType::Error)
            .set_title("Administrator Privileges Required")
            .set_text("This application requires administrator privileges to modify system settings and activate Windows/Office.\n\nPlease right-click the executable and select 'Run as administrator'.")
            .show_alert()
            .unwrap();
        return;
    }

    msacto_lib::run()
}