pub mod detector;
pub mod hwid;
pub mod ohook;

use crate::detector::{detect_office_products, windows_edition};
use crate::hwid::{
    activate,
    apply_product_key,
    check_activation,
    find_windows_edition,
    save_ticket_by_edition,
};
use crate::ohook::{find_office_product, install_spcc};

use tauri::{AppHandle, Emitter};

async fn emit_log(app: &AppHandle, line: impl Into<String>) {
    let _ = app.emit("log-stream", line.into());
}

#[tauri::command]
async fn activate_windows(app: AppHandle) -> Result<(), String> {
    emit_log(&app, "[*] Getting necessary info...\n").await;

    let edition = match windows_edition() {
        Ok(e) => e,
        Err(e) => {
            let msg = format!("[!] Failed to get Windows edition: {}\n", e);
            emit_log(&app, &msg).await;
            return Err(msg);
        }
    };

    let Some(edition_info) = find_windows_edition(&edition) else {
        let msg = format!("[!] The {} edition is not supported!\n", edition);
        emit_log(&app, &msg).await;
        return Err(msg);
    };

    emit_log(&app, format!("[*] Detected supported Windows edition: {}\n", edition_info.name)).await;

    let edition_clone = edition.clone();
    let save_ticket_result = tauri::async_runtime::spawn_blocking(move || {
        save_ticket_by_edition(&edition_clone)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?;

    if let Err(e) = save_ticket_result {
        let msg = format!("[!] Failed to save ticket: {}\n", e);
        emit_log(&app, &msg).await;
        return Err(msg);
    }

    emit_log(&app, "[*] Applying product key...\n").await;
    let edition_clone = edition.clone();
    let output = tauri::async_runtime::spawn_blocking(move || {
        apply_product_key(&edition_clone)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?;

    match output {
        Ok(out) => emit_log(&app, format!("{:?}\n", out)).await,
        Err(e) => {
            let msg = format!("[!] Failed to apply product key: {}\n", e);
            emit_log(&app, &msg).await;
            return Err(msg);
        }
    }

    emit_log(&app, "[*] Activating...\n").await;
    let activation_result = tauri::async_runtime::spawn_blocking(activate)
        .await
        .map_err(|e| format!("Task join error: {}", e))?;

    match activation_result {
        Ok(res) => emit_log(&app, format!("Activation status: {:?}\n", res.status)).await,
        Err(e) => {
            let msg = format!("[!] Activation failed: {}\n", e);
            emit_log(&app, &msg).await;
            return Err(msg);
        }
    }

    let check_result = tauri::async_runtime::spawn_blocking(check_activation)
        .await
        .map_err(|e| format!("Task join error: {}", e))?;

    let activation_check = match check_result {
        Ok(res) => res,
        Err(e) => {
            let msg = format!("[!] Activation check failed: {}\n", e);
            emit_log(&app, &msg).await;
            return Err(msg);
        }
    };
    emit_log(&app, format!("Activation check: {:?}\n", activation_check)).await;

    Ok(())
}

#[tauri::command]
async fn activate_office(app: AppHandle) -> Result<(), String> {
    let products = match detect_office_products() {
        Ok(products) => products,
        Err(e) => {
            let msg = format!("[!] Failed to find MS Office: {}\n", e);
            emit_log(&app, &msg).await;
            return Err(msg);
        }
    };

    if products.is_empty() {
        emit_log(&app, "[!] Could not find any MS Office products in registry.\n").await;
        return Ok(());
    }

    emit_log(&app, format!("[*] Found {} potential Office product(s)...\n", products.len())).await;

    for product in products {
        emit_log(&app, format!("[*] Checking product: {}\n", product)).await;
        let Some(key) = find_office_product(product.as_str()) else {
            emit_log(&app, format!("[!] Product '{}' is not supported (no key found).\n", product)).await;
            continue;
        };

        emit_log(&app, format!("[+] Supported product detected: {}\n", product)).await;
        let install_result = tauri::async_runtime::spawn_blocking(move || {
            install_spcc(key)
        })
        .await
        .map_err(|e| format!("Task join error: {}", e))?;

        match install_result {
            Ok(()) => {
                emit_log(&app, format!("[*] Successfully activated {}\n", product)).await;
            }
            Err(e) => {
                let msg = format!("[!] Error activating {}: {}\n", product, e);
                emit_log(&app, &msg).await;
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn open_url(url: &str) -> Result<(), String> {
    open::that(url).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            open_url,
            activate_windows,
            activate_office
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}