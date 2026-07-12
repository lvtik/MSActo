use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::io;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;
use url::Url;
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

fn filename_from_url(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    url.path_segments()?
        .last()
        .filter(|filename| !filename.is_empty())
        .map(str::to_string)
}

fn move_into_dir(src: &str, dir: &str) -> std::io::Result<()> {
    let filename = std::path::Path::new(src)
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid filename"))?;
    fs::rename(src, std::path::Path::new(dir).join(filename))?;
    Ok(())
}

fn unzip<P: AsRef<Path>>(archive_path: P, output_dir: P) -> Result<(), Box<dyn std::error::Error>> {
    let file = fs::File::open(&archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let out_path = Path::new(output_dir.as_ref()).join(entry.mangled_name());
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = fs::File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
        }
    }
    Ok(())
}

pub fn download(url: &str) -> Result<(), Box<dyn Error>> {
    let response = reqwest::blocking::get(url)?.error_for_status()?;
    let body = response.bytes()?;
    let filename = filename_from_url(url).ok_or("[!] Failed to extract filename from URL")?;
    let mut file = std::fs::File::create(filename)?;
    file.write_all(&body)?;
    Ok(())
}

fn get_office_path() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    
    let ctr_paths = [
        r"SOFTWARE\Microsoft\Office\ClickToRun\Configuration",
        r"SOFTWARE\WOW6432Node\Microsoft\Office\ClickToRun\Configuration",
    ];
    for path in &ctr_paths {
        if let Ok(key) = hklm.open_subkey(path) {
            if let Ok(install_path) = key.get_value::<String, _>("InstallPath") {
                let root_path = Path::new(&install_path).join("root");
                for off_ver in &["Office16", "Office15", "Office14"] {
                    let full_path = root_path.join(off_ver);
                    if full_path.join("OSPP.VBS").exists() {
                        return Some(full_path.to_string_lossy().to_string());
                    }
                }
                for off_ver in &["Office16", "Office15", "Office14"] {
                    let full_path = Path::new(&install_path).join(off_ver);
                    if full_path.join("OSPP.VBS").exists() {
                        return Some(full_path.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    let versions = ["16.0", "15.0", "14.0"];
    for ver in &versions {
        let path = format!(r"SOFTWARE\Microsoft\Office\{}\Common\InstallRoot", ver);
        if let Ok(key) = hklm.open_subkey(&path) {
            if let Ok(install_path) = key.get_value::<String, _>("Path") {
                if Path::new(&install_path).join("OSPP.VBS").exists() {
                    return Some(install_path);
                }
            }
        }
        let path_wow = format!(r"SOFTWARE\WOW6432Node\Microsoft\Office\{}\Common\InstallRoot", ver);
        if let Ok(key) = hklm.open_subkey(&path_wow) {
            if let Ok(install_path) = key.get_value::<String, _>("Path") {
                if Path::new(&install_path).join("OSPP.VBS").exists() {
                    return Some(install_path);
                }
            }
        }
    }

    let app_paths = [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\excel.exe",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\winword.exe",
    ];
    for app_path in &app_paths {
        if let Ok(key) = hklm.open_subkey(app_path) {
            if let Ok(path) = key.get_value::<String, _>("Path") {
                let path_stripped = path.trim_matches('"').trim_end_matches('\\');
                if Path::new(path_stripped).join("OSPP.VBS").exists() {
                    return Some(path_stripped.to_string());
                }
            }
            if let Ok(exe_path) = key.get_value::<String, _>("") {
                let exe_path_stripped = exe_path.trim_matches('"');
                if let Some(parent) = Path::new(exe_path_stripped).parent() {
                    if parent.join("OSPP.VBS").exists() {
                        return Some(parent.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    let program_files = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    let program_files_x86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());
    
    let common_paths = [
        format!(r"{}\Microsoft Office\Office16", program_files),
        format!(r"{}\Microsoft Office\root\Office16", program_files),
        format!(r"{}\Microsoft Office\Office16", program_files_x86),
        format!(r"{}\Microsoft Office\root\Office16", program_files_x86),
        format!(r"{}\Microsoft Office\Office15", program_files),
        format!(r"{}\Microsoft Office\root\Office15", program_files),
    ];

    for path in &common_paths {
        if Path::new(path).join("OSPP.VBS").exists() {
            return Some(path.clone());
        }
    }

    None
}

fn run_cmd(args: &[&str]) -> Result<(bool, String, String), String> {
    let output = Command::new("cmd")
        .args(["/C", &args.join(" ")])
        .output()
        .map_err(|e| format!("Failed to execute command: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((output.status.success(), stdout, stderr))
}

fn run_cscript(office_path: &str, args: &[&str]) -> Result<(bool, String, String), String> {
    let output = Command::new("cscript")
        .current_dir(office_path)
        .arg("ospp.vbs")
        .args(args)
        .output()
        .map_err(|e| format!("Failed to execute cscript: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((output.status.success(), stdout, stderr))
}

fn get_office_arch() -> String {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    
    let ctr_paths = [
        r"SOFTWARE\Microsoft\Office\ClickToRun\Configuration",
        r"SOFTWARE\WOW6432Node\Microsoft\Office\ClickToRun\Configuration",
    ];
    for path in &ctr_paths {
        if let Ok(key) = hklm.open_subkey(path) {
            if let Ok(platform) = key.get_value::<String, _>("Platform") {
                return platform.to_lowercase(); // "x86" or "x64"
            }
        }
    }
    
    let versions = ["16.0", "15.0", "14.0"];
    for ver in &versions {
        let path_wow = format!(r"SOFTWARE\WOW6432Node\Microsoft\Office\{}\Common\InstallRoot", ver);
        if hklm.open_subkey(&path_wow).is_ok() {
            return "x86".to_string();
        }
    }
    
    "x64".to_string() // Default to x64
}

pub fn install_spcc(key: &str) -> Result<(), String> {
    let office_path = get_office_path().ok_or("[!] Office not found. Is Microsoft Office installed?")?;
    let ospp_path = Path::new(&office_path).join("OSPP.VBS");
    if !ospp_path.exists() {
        return Err(format!("[!] OSPP.VBS not found at {:?}. Office installation might be corrupted.", ospp_path));
    }

    println!("[*] Downloading ohook...");
    download("https://github.com/asdcorp/ohook/releases/download/0.5/ohook_0.5.zip")
        .map_err(|e| format!("Failed to download ohook: {}", e))?;

    let temp_dir = std::env::var("TEMP").unwrap_or_else(|_| "C:\\Windows\\Temp".to_string());
    let extract_dir = format!("{}\\ohook_extract", temp_dir);
    
    let _ = fs::remove_dir_all(&extract_dir);
    fs::create_dir_all(&extract_dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;

    println!("[*] Extracting ohook...");
    unzip("ohook_0.5.zip", &extract_dir)
        .map_err(|e| format!("Failed to extract: {}", e))?;

    let office_arch = get_office_arch();
    let is_32bit = office_arch == "x86";
    let dll_name = if is_32bit { "sppc32.dll" } else { "sppc64.dll" };
    let vfs_system_folder = if is_32bit { "SystemX86" } else { "System" };

    let office_path_path = Path::new(&office_path);
    let mut target_dir = office_path_path.to_path_buf();
    
    let mut found_ctr = false;
    let mut current = office_path_path;
    while let Some(parent) = current.parent() {
        if parent.file_name().map_or(false, |n| n == "root") {
            target_dir = parent.join("vfs").join(vfs_system_folder);
            found_ctr = true;
            break;
        }
        current = parent;
    }
    
    if !found_ctr {
        if let Some(parent) = office_path_path.parent() {
            let root_check = parent.join("root");
            if root_check.exists() {
                target_dir = root_check.join("vfs").join(vfs_system_folder);
                found_ctr = true;
            }
        }
    }

    println!("[*] Target directory for DLL: {:?}", target_dir);
    fs::create_dir_all(&target_dir).map_err(|e| format!("Failed to create target dir: {}", e))?;

    let mut source_dll = Path::new(&extract_dir).join(dll_name);
    
    if !source_dll.exists() {
        source_dll = Path::new(&extract_dir).join("sppc64.dll");
        if !source_dll.exists() {
             source_dll = Path::new(&extract_dir).join("sppc32.dll");
        }
    }

    if !source_dll.exists() {
        return Err(format!("[!] sppc dll not found in ohook archive. Checked {:?}", source_dll));
    }

    let target_dll = target_dir.join("sppc.dll");
    let sppcs_link = target_dir.join("sppcs.dll");

    let _ = fs::remove_file(&target_dll);
    let _ = fs::remove_file(&sppcs_link);

    fs::copy(&source_dll, &target_dll).map_err(|e| format!("Failed to copy dll: {}", e))?;
    println!("[*] Copied {:?} to {:?}", source_dll.file_name().unwrap(), target_dll);

    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let sppc_origin = if is_32bit {
        Path::new(&system_root).join("SysWOW64").join("sppc.dll")
    } else {
        Path::new(&system_root).join("System32").join("sppc.dll")
    };
    if sppc_origin.exists() {
        let _ = run_cmd(&[&format!(r#"mklink "{}" "{}""#, sppcs_link.display(), sppc_origin.display())]);
    }

    let _ = run_cmd(&[r#"reg add HKCU\Software\Microsoft\Office\16.0\Common\Licensing\Resiliency /v "TimeOfLastHeartbeatFailure" /t REG_SZ /d "2040-01-01T00:00:00Z" /f"#]);

    println!("[*] Installing product key...");
    let (success, stdout, stderr) = run_cscript(&office_path, &[&format!("/inpkey:{}", key)])?;
    if !success {
        return Err(format!("Failed to install key: {}", stderr));
    }
    println!("{}", stdout);

    println!("[*] Activating Office...");
    let (success, stdout, stderr) = run_cscript(&office_path, &["/act"])?;
    if !success {
        return Err(format!("Activation failed: {}", stderr));
    }
    println!("{}", stdout);

    let _ = fs::remove_dir_all(&extract_dir);
    let _ = fs::remove_file("ohook_0.5.zip");

    println!("[*] Ohook activation completed successfully!");
    Ok(())
}

pub static OFFICE_PRODUCT_KEYS: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| {
        HashMap::from([
            // Office 365
            ("O365AppsBasicRetail", "3HYJN-9KG99-F8VG9-V3DT8-JFMHV"),
            ("O365BusinessRetail", "Y9NF9-M2QWD-FF6RJ-QJW36-RRF2T"),
            ("O365EduCloudRetail", "W62NQ-267QR-RTF74-PF2MH-JQMTH"),
            ("O365HomePremRetail", "3NMDC-G7C3W-68RGP-CB4MH-4CXCH"),
            ("O365ProPlusRetail", "H8DN8-Y2YP3-CR9JT-DHDR9-C7GP3"),
            ("O365SmallBusPremRetail", "2QCNB-RMDKJ-GC8PB-7QGQV-7QTQJ"),
            // Standard / Legacy Retail & Volume
            ("AccessRetail", "WHK4N-YQGHB-XWXCC-G3HYC-6JF94"),
            ("AccessRuntimeRetail", "RNB7V-P48F4-3FYY6-2P3R3-63BQV"),
            ("AccessVolume", "JJ2Y4-N8KM3-Y8KY3-Y22FR-R3KVK"),
            ("ExcelRetail", "RKJBN-VWTM2-BDKXX-RKQFD-JTYQ2"),
            ("ExcelVolume", "FVGNR-X82B2-6PRJM-YT4W7-8HV36"),
            ("HomeBusinessPipcRetail", "2WQNF-GBK4B-XVG6F-BBMX7-M4F2Y"),
            ("HomeBusinessRetail", "HM6FM-NVF78-KV9PM-F36B8-D9MXD"),
            ("HomeStudentARMRetail", "PBQPJ-NC22K-69MXD-KWMRF-WFG77"),
            ("HomeStudentPlusARMRetail", "6F2NY-7RTX4-MD9KM-TJ43H-94TBT"),
            ("HomeStudentRetail", "PNPRV-F2627-Q8JVC-3DGR9-WTYRK"),
            ("HomeStudentVNextRetail", "YWD4R-CNKVT-VG8VJ-9333B-RC3B8"),
            ("MondoRetail", "VNWHF-FKFBW-Q2RGD-HYHWF-R3HH2"),
            ("MondoVolume", "FMTQQ-84NR8-2744R-MXF4P-PGYR3"),
            ("OneNoteFreeRetail", "XYNTG-R96FY-369HX-YFPHY-F9CPM"),
            ("OneNoteRetail", "FXF6F-CNC26-W643C-K6KB7-6XXW3"),
            ("OneNoteVolume", "9TYVN-D76HK-BVMWT-Y7G88-9TPPV"),
            ("OutlookRetail", "7N4KG-P2QDH-86V9C-DJFVF-369W9"),
            ("OutlookVolume", "7QPNR-3HFDG-YP6T9-JQCKQ-KKXXC"),
            ("PersonalPipcRetail", "9CYB3-NFMRW-YFDG6-XC7TF-BY36J"),
            ("PersonalRetail", "FT7VF-XBN92-HPDJV-RHMBY-6VKBF"),
            ("PowerPointRetail", "N7GCB-WQT7K-QRHWG-TTPYD-7T9XF"),
            ("PowerPointVolume", "X3RT9-NDG64-VMK2M-KQ6XY-DPFGV"),
            ("ProPlusRetail", "GM43N-F742Q-6JDDK-M622J-J8GDV"),
            ("ProPlusVolume", "FNVK8-8DVCJ-F7X3J-KGVQB-RC2QY"),
            ("ProfessionalPipcRetail", "CF9DD-6CNW2-BJWJQ-CVCFX-Y7TXD"),
            ("ProfessionalRetail", "NXFTK-YD9Y7-X9MMJ-9BWM6-J2QVH"),
            ("ProjectProRetail", "WPY8N-PDPY4-FC7TF-KMP7P-KWYFY"),
            ("ProjectProVolume", "PKC3N-8F99H-28MVY-J4RYY-CWGDH"),
            ("ProjectProXVolume", "JBNPH-YF2F7-Q9Y29-86CTG-C9YGV"),
            ("ProjectStdRetail", "NTHQT-VKK6W-BRB87-HV346-Y96W8"),
            ("ProjectStdVolume", "4TGWV-6N9P6-G2H8Y-2HWKB-B4G93"),
            ("ProjectStdXVolume", "N3W2Q-69MBT-27RD9-BH8V3-JT2C8"),
            ("PublisherRetail", "WKWND-X6G9G-CDMTV-CPGYJ-6MVBF"),
            ("PublisherVolume", "9QVN2-PXXRX-8V4W8-Q7926-TJGD8"),
            ("SkypeServiceBypassRetail", "6MDN4-WF3FV-4WH3Q-W699V-RGCMY"),
            (
                "SkypeforBusinessEntryRetail",
                "4N4D8-3J7Y3-YYW7C-73HD2-V8RHY",
            ),
            ("SkypeforBusinessRetail", "PBJ79-77NY4-VRGFG-Y8WYC-CKCRC"),
            ("SkypeforBusinessVolume", "DMTCJ-KNRKR-JV8TQ-V2CR2-VFTFH"),
            ("StandardRetail", "2FPWN-4H6CM-KD8QQ-8HCHC-P9XYW"),
            ("StandardVolume", "WHGMQ-JNMGT-MDQVF-WDR69-KQBWC"),
            ("VisioProRetail", "NVK2G-2MY4G-7JX2P-7D6F2-VFQBR"),
            ("VisioProVolume", "NRKT9-C8GP2-XDYXQ-YW72K-MG92B"),
            ("VisioProXVolume", "G98Q2-B6N77-CFH9J-K824G-XQCC4"),
            ("VisioStdRetail", "NCRB7-VP48F-43FYY-62P3R-367WK"),
            ("VisioStdVolume", "XNCJB-YY883-JRW64-DPXMX-JXCR6"),
            ("VisioStdXVolume", "B2HTN-JPH8C-J6Y6V-HCHKB-43MGT"),
            ("WordRetail", "P8K82-NQ7GG-JKY8T-6VHVY-88GGD"),
            ("WordVolume", "YHMWC-YN6V9-WJPXD-3WQKP-TMVCV"),
            // 2019 Editions
            ("Access2019Retail", "WRYJ6-G3NP7-7VH94-8X7KP-JB7HC"),
            ("Access2019Volume", "6FWHX-NKYXK-BW34Q-7XC9F-Q9PX7"),
            ("AccessRuntime2019Retail", "FGQNJ-JWJCG-7Q8MG-RMRGJ-9TQVF"),
            ("Excel2019Retail", "KBPNW-64CMM-8KWCB-23F44-8B7HM"),
            ("Excel2019Volume", "8NT4X-GQMCK-62X4P-TW6QP-YKPYF"),
            ("HomeBusiness2019Retail", "QBN2Y-9B284-9KW78-K48PB-R62YT"),
            ("HomeStudentARM2019Retail", "DJTNY-4HDWM-TDWB2-8PWC2-W2RRT"),
            (
                "HomeStudentPlusARM2019Retail",
                "NM8WT-CFHB2-QBGXK-J8W6J-GVK8F",
            ),
            ("HomeStudent2019Retail", "XNWPM-32XQC-Y7QJC-QGGBV-YY7JK"),
            ("Outlook2019Retail", "WR43D-NMWQQ-HCQR2-VKXDR-37B7H"),
            ("Outlook2019Volume", "RN3QB-GT6D7-YB3VH-F3RPB-3GQYB"),
            ("Personal2019Retail", "NMBY8-V3CV7-BX6K6-2922Y-43M7T"),
            ("PowerPoint2019Retail", "HN27K-JHJ8R-7T7KK-WJYC3-FM7MM"),
            ("PowerPoint2019Volume", "29GNM-VM33V-WR23K-HG2DT-KTQYR"),
            ("ProPlus2019Retail", "BN4XJ-R9DYY-96W48-YK8DM-MY7PY"),
            ("ProPlus2019Volume", "T8YBN-4YV3X-KK24Q-QXBD7-T3C63"),
            ("Professional2019Retail", "9NXDK-MRY98-2VJV8-GF73J-TQ9FK"),
            ("ProjectPro2019Retail", "JDTNC-PP77T-T9H2W-G4J2J-VH8JK"),
            ("ProjectPro2019Volume", "TBXBD-FNWKJ-WRHBD-KBPHH-XD9F2"),
            ("ProjectStd2019Retail", "R3JNT-8PBDP-MTWCK-VD2V8-HMKF9"),
            ("ProjectStd2019Volume", "RBRFX-MQNDJ-4XFHF-7QVDR-JHXGC"),
            ("Publisher2019Retail", "4QC36-NW3YH-D2Y9D-RJPC7-VVB9D"),
            ("Publisher2019Volume", "K8F2D-NBM32-BF26V-YCKFJ-29Y9W"),
            (
                "SkypeforBusiness2019Retail",
                "JBDKF-6NCD6-49K3G-2TV79-BKP73",
            ),
            (
                "SkypeforBusiness2019Volume",
                "9MNQ7-YPQ3B-6WJXM-G83T3-CBBDK",
            ),
            (
                "SkypeforBusinessEntry2019Retail",
                "N9722-BV9H6-WTJTT-FPB93-978MK",
            ),
            ("Standard2019Retail", "NDGVM-MD27H-2XHVC-KDDX2-YKP74"),
            ("Standard2019Volume", "NT3V6-XMBK7-Q66MF-VMKR4-FC33M"),
            ("VisioPro2019Retail", "2NWVW-QGF4T-9CPMB-WYDQ9-7XP79"),
            ("VisioPro2019Volume", "33YF4-GNCQ3-J6GDM-J67P3-FM7QP"),
            ("VisioStd2019Retail", "263WK-3N797-7R437-28BKG-3V8M8"),
            ("VisioStd2019Volume", "BGNHX-QTPRJ-F9C9G-R8QQG-8T27F"),
            ("Word2019Retail", "JXR8H-NJ3MK-X66W8-78CWD-QRVR2"),
            ("Word2019Volume", "9F36R-PNVHH-3DXGQ-7CD2H-R9D3V"),
            // 2021 Editions
            ("Access2021Retail", "P286B-N3XYP-36QRQ-29CMP-RVX9M"),
            ("AccessRuntime2021Retail", "MNX9D-PB834-VCGY2-K2RW2-2DP3D"),
            ("Access2021Volume", "JBH3N-P97FP-FRTJD-MGK2C-VFWG6"),
            ("Excel2021Retail", "V6QFB-7N7G9-PF7W9-M8FQM-MY8G9"),
            ("Excel2021Volume", "WNYR4-KMR9H-KVC8W-7HJ8B-K79DQ"),
            ("HomeBusiness2021Retail", "JM99N-4MMD8-DQCGJ-VMYFY-R63YK"),
            ("HomeStudent2021Retail", "N3CWD-38XVH-KRX2Y-YRP74-6RBB2"),
            ("OneNoteFree2021Retail", "CNM3W-V94GB-QJQHH-BDQ3J-33Y8H"),
            ("OneNote2021Retail", "NB2TQ-3Y79C-77C6M-QMY7H-7QY8P"),
            ("OneNote2021Volume", "THNKC-KFR6C-Y86Q9-W8CB3-GF7PD"),
            ("Outlook2021Retail", "4NCWR-9V92Y-34VB2-RPTHR-YTGR7"),
            ("Outlook2021Volume", "JQ9MJ-QYN6B-67PX9-GYFVY-QJ6TB"),
            ("Personal2021Retail", "RRRYB-DN749-GCPW4-9H6VK-HCHPT"),
            ("PowerPoint2021Retail", "3KXXQ-PVN2C-8P7YY-HCV88-GVM96"),
            ("PowerPoint2021Volume", "39G2N-3BD9C-C4XCM-BD4QG-FVYDY"),
            ("ProPlus2021Retail", "8WXTP-MN628-KY44G-VJWCK-C7PCF"),
            ("ProPlus2021Volume", "RNHJY-DTFXW-HW9F8-4982D-MD2CW"),
            ("ProPlusSPLA2021Volume", "JRJNJ-33M7C-R73X3-P9XF7-R9F6M"),
            ("Professional2021Retail", "DJPHV-NCJV6-GWPT6-K26JX-C7PBG"),
            ("ProjectPro2021Retail", "QKHNX-M9GGH-T3QMW-YPK4Q-QRWMV"),
            ("ProjectPro2021Volume", "HVC34-CVNPG-RVCMT-X2JRF-CR7RK"),
            ("ProjectStd2021Retail", "2B96V-X9NJY-WFBRC-Q8MP2-7CHRR"),
            ("ProjectStd2021Volume", "3CNQX-T34TY-99RH4-C4YD2-KW6WH"),
            ("Publisher2021Retail", "CDNFG-77T8D-VKQJX-B7KT3-KK28V"),
            ("Publisher2021Volume", "2KXJH-3NHTW-RDBPX-QFRXJ-MTGXF"),
            (
                "SkypeforBusiness2021Retail",
                "DVBXN-HFT43-CVPRQ-J89TF-VMMHG",
            ),
            (
                "SkypeforBusiness2021Volume",
                "R3FCY-NHGC7-CBPVP-8Q934-YTGXG",
            ),
            ("Standard2021Retail", "HXNXB-J4JGM-TCF44-2X2CV-FJVVH"),
            ("Standard2021Volume", "2CJN4-C9XK2-HFPQ6-YH498-82TXH"),
            ("StandardSPLA2021Volume", "BQWDW-NJ9YF-P7Y79-H6DCT-MKQ9C"),
            ("VisioPro2021Retail", "T6P26-NJVBR-76BK8-WBCDY-TX3BC"),
            ("VisioPro2021Volume", "JNKBX-MH9P4-K8YYV-8CG2Y-VQ2C8"),
            ("VisioStd2021Retail", "89NYY-KB93R-7X22F-93QDF-DJ6YM"),
            ("VisioStd2021Volume", "BW43B-4PNFP-V637F-23TR2-J47TX"),
            ("Word2021Retail", "VNCC4-CJQVK-BKX34-77Y8H-CYXMR"),
            ("Word2021Volume", "BJG97-NW3GM-8QQQ7-FH76G-686XM"),
            // 2024 Editions
            ("Access2024Retail", "P6NMW-JMTRC-R6MQ6-HH3F2-BTHKB"),
            ("Access2024Volume", "CXNJT-98HPP-92HX7-MX6GY-2PVFR"),
            ("Excel2024Retail", "82CNJ-W82TW-BY23W-BVJ6W-W48GP"),
            ("Excel2024Volume", "7Y287-9N2KC-8MRR3-BKY82-2DQRV"),
            ("Home2024Retail", "N69X7-73KPT-899FD-P8HQ4-QGTP4"),
            ("HomeBusiness2024Retail", "PRKQM-YNPQR-77QT6-328D7-BD223"),
            ("Outlook2024Retail", "2CFK4-N44KG-7XG89-CWDG6-P7P27"),
            ("Outlook2024Volume", "NQPXP-WVB87-H3MMB-FYBW2-9QFPB"),
            ("PowerPoint2024Retail", "CT2KT-GTNWH-9HFGW-J2PWJ-XW7KJ"),
            ("PowerPoint2024Volume", "RRXFN-JJ26R-RVWD2-V7WMP-27PWQ"),
            ("ProjectPro2024Retail", "GNJ6P-Y4RBM-C32WW-2VJKJ-MTHKK"),
            ("ProjectPro2024Volume", "WNFMR-HK4R7-7FJVM-VQ3JC-76HF6"),
            ("ProjectStd2024Retail", "C2PNM-2GQFC-CY3XR-WXCP4-GX3XM"),
            ("ProjectStd2024Volume", "F2VNW-MW8TT-K622Q-4D96H-PWJ8X"),
            ("ProPlus2024Retail", "VWCNX-7FKBD-FHJYG-XBR4B-88KC6"),
            ("ProPlus2024Volume", "4YV2J-VNG7W-YGTP3-443TK-TF8CP"),
            (
                "SkypeforBusiness2024Volume",
                "XKRBW-KN2FF-G8CKY-HXVG6-FVY2V",
            ),
            ("Standard2024Volume", "GVG6N-6WCHH-K2MVP-RQ78V-3J7GJ"),
            ("VisioPro2024Retail", "HGRBX-N68QF-6DY8J-CGX4W-XW7KP"),
            ("VisioPro2024Volume", "GBNHB-B2G3Q-G42YB-3MFC2-7CJCX"),
            ("VisioStd2024Retail", "VBXPJ-38NR3-C4DKF-C8RT7-RGHKQ"),
            ("VisioStd2024Volume", "YNFTY-63K7P-FKHXK-28YYT-D32XB"),
            ("Word2024Retail", "XN33R-RP676-GMY2F-T3MH7-GCVKR"),
            ("Word2024Volume", "WD8CQ-6KNQM-8W2CX-2RT63-KK3TP"),
        ])
    });

pub fn find_office_product(product: &str) -> Option<&'static str> {
    let product_norm = product.to_lowercase();
    
    for (k, v) in OFFICE_PRODUCT_KEYS.iter() {
        if k.to_lowercase() == product_norm {
            return Some(*v);
        }
    }

    let product_base = product_norm.split('.').next().unwrap_or(&product_norm);
    if product_base != product_norm {
        for (k, v) in OFFICE_PRODUCT_KEYS.iter() {
            if k.to_lowercase() == product_base {
                return Some(*v);
            }
        }
    }

    let friendly_mappings = [
        ("professional plus", "ProPlus"),
        ("proplus", "ProPlus"),
        ("professional", "Professional"),
        ("standard", "Standard"),
        ("homebusiness", "HomeBusiness"),
        ("home & business", "HomeBusiness"),
        ("home and business", "HomeBusiness"),
        ("homestudent", "HomeStudent"),
        ("home & student", "HomeStudent"),
        ("home and student", "HomeStudent"),
        ("homepremium", "HomePrem"),
        ("home premium", "HomePrem"),
        ("home", "Home"),
        ("business", "Business"),
        ("mondo", "Mondo"),
        ("visio pro", "VisioPro"),
        ("visiopro", "VisioPro"),
        ("visio std", "VisioStd"),
        ("visiostd", "VisioStd"),
        ("project pro", "ProjectPro"),
        ("projectpro", "ProjectPro"),
        ("project std", "ProjectStd"),
        ("projectstd", "ProjectStd"),
        ("access", "Access"),
        ("excel", "Excel"),
        ("word", "Word"),
        ("powerpoint", "PowerPoint"),
        ("outlook", "Outlook"),
        ("publisher", "Publisher"),
        ("onenote", "OneNote"),
    ];

    let years = ["2024", "2021", "2019", "2016", "2013"];
    
    for (friendly, id_prefix) in friendly_mappings {
        if product_norm.contains(friendly) {
            for year in years {
                if product_norm.contains(year) {
                    let target_id = format!("{}{}", id_prefix, year).to_lowercase();
                    for (k, v) in OFFICE_PRODUCT_KEYS.iter() {
                        let k_lower = k.to_lowercase();
                        if k_lower == format!("{}retail", target_id) || 
                           k_lower == format!("{}volume", target_id) ||
                           k_lower == target_id {
                            return Some(*v);
                        }
                    }
                }
            }
            
            let id_prefix_lower = id_prefix.to_lowercase();
            for (k, v) in OFFICE_PRODUCT_KEYS.iter() {
                let k_lower = k.to_lowercase();
                if k_lower == format!("{}retail", id_prefix_lower) || 
                   k_lower == format!("{}volume", id_prefix_lower) ||
                   k_lower == id_prefix_lower {
                    return Some(*v);
                }
            }
        }
    }

    if product_norm.contains("365") || product_norm.contains("o365") {
        if product_norm.contains("proplus") || product_norm.contains("professional plus") {
            return OFFICE_PRODUCT_KEYS.get("O365ProPlusRetail").copied();
        }
        if product_norm.contains("business") {
            return OFFICE_PRODUCT_KEYS.get("O365BusinessRetail").copied();
        }
        if product_norm.contains("home") {
            return OFFICE_PRODUCT_KEYS.get("O365HomePremRetail").copied();
        }
        if product_norm.contains("edu") || product_norm.contains("education") {
            return OFFICE_PRODUCT_KEYS.get("O365EduCloudRetail").copied();
        }
        return OFFICE_PRODUCT_KEYS.get("O365ProPlusRetail").copied(); 
    }

    None
}
