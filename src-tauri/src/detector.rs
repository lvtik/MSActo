use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

pub fn windows_edition() -> Result<String, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let cv = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .map_err(|e| e.to_string())?;

    let product_name: String = cv.get_value("ProductName")
        .map_err(|e| e.to_string())?;

    let edition = product_name
        .splitn(3, ' ')
        .nth(2)
        .unwrap_or(&product_name)
        .to_string();

    Ok(edition)
}

pub fn detect_office_products() -> Result<Vec<String>, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut products: Vec<String> = Vec::new();

    let c2r_paths = [
        r"SOFTWARE\Microsoft\Office\ClickToRun\Configuration",
        r"SOFTWARE\WOW6432Node\Microsoft\Office\ClickToRun\Configuration",
    ];

    for path in &c2r_paths {
        if let Ok(key) = hklm.open_subkey(path) {
            if let Ok(ids) = key.get_value::<String, _>("ProductReleaseIds") {
                for id in ids.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    if !products.contains(&id) && !id.to_lowercase().contains("proof") {
                        products.push(id);
                    }
                }
            }
        }
    }

    let versions = ["16.0", "15.0", "14.0"];
    for ver in &versions {
        let reg_path = format!(r"SOFTWARE\Microsoft\Office\{}\Registration", ver);
        if let Ok(reg_key) = hklm.open_subkey(&reg_path) {
            for subkey_name in reg_key.enum_keys().filter_map(|x| x.ok()) {
                if let Ok(subkey) = reg_key.open_subkey(&subkey_name) {
                    if let Ok(product_name) = subkey.get_value::<String, _>("ProductName") {
                         if !product_name.is_empty() {
                             // Clean up product name
                             let cleaned_name = product_name.trim().to_string();
                             if !products.contains(&cleaned_name) && 
                                (cleaned_name.to_lowercase().contains("office") || 
                                 cleaned_name.to_lowercase().contains("microsoft 365")) {
                                 products.push(cleaned_name);
                             }
                         }
                    }
                }
            }
        }
    }

    Ok(products)
}