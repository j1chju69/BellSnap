//! Build script: embeds `assets/chalkak.ico` as Win32 `RT_ICON` / `RT_GROUP_ICON`
//! resources into Windows MSVC binaries without any external build dependencies.

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

fn main() {
    println!("cargo:rerun-if-changed=assets/chalkak.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("chalkak.ico");
    let ico_bytes = fs::read(&ico_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", ico_path.display()));

    let res_bytes = build_res_from_ico(&ico_bytes);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("chalkak.res");
    fs::write(&res_path, res_bytes)
        .unwrap_or_else(|e| panic!("failed to write {}: {e}", res_path.display()));

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn pad4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn push_resource(out: &mut Vec<u8>, res_type: u16, res_name: u16, mem_flags: u16, data: &[u8]) {
    let data_size = data.len() as u32;
    let header_size: u32 = 32; // fixed size with ordinal type & ordinal name

    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&header_size.to_le_bytes());
    // Ordinal type: 0xFFFF, id
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    // Ordinal name: 0xFFFF, id
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_name.to_le_bytes());
    // DataVersion (4)
    out.extend_from_slice(&0u32.to_le_bytes());
    // MemoryFlags (2)
    out.extend_from_slice(&mem_flags.to_le_bytes());
    // LanguageId (2)
    out.extend_from_slice(&0u16.to_le_bytes());
    // Version (4)
    out.extend_from_slice(&0u32.to_le_bytes());
    // Characteristics (4)
    out.extend_from_slice(&0u32.to_le_bytes());

    out.extend_from_slice(data);
    pad4(out);
}

fn build_res_from_ico(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "ICO file too short");
    let reserved = read_u16(ico, 0);
    let ico_type = read_u16(ico, 2);
    let count = read_u16(ico, 4) as usize;
    assert_eq!(reserved, 0, "invalid ICO reserved field");
    assert_eq!(ico_type, 1, "expected ICO type 1");
    assert!(count > 0, "ICO contains no images");
    assert!(ico.len() >= 6 + count * 16, "ICO directory truncated");

    let mut res = Vec::with_capacity(ico.len() + 512);
    // Standard 32-byte null RES file header.
    push_resource(&mut res, 0, 0, 0, &[]);

    let mut group_dir = Vec::with_capacity(6 + count * 14);
    group_dir.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    group_dir.extend_from_slice(&1u16.to_le_bytes()); // idType (icon)
    group_dir.extend_from_slice(&(count as u16).to_le_bytes()); // idCount

    for i in 0..count {
        let entry_off = 6 + i * 16;
        let entry = &ico[entry_off..entry_off + 16];
        let bytes_in_res = read_u32(entry, 8) as usize;
        let image_offset = read_u32(entry, 12) as usize;
        assert!(
            image_offset + bytes_in_res <= ico.len(),
            "ICO image {i} out of bounds"
        );
        let img_data = &ico[image_offset..image_offset + bytes_in_res];
        let icon_id = (i + 1) as u16;

        // RT_ICON: MOVEABLE | DISCARDABLE (0x1010)
        push_resource(&mut res, RT_ICON, icon_id, 0x1010, img_data);

        // GRPICONDIRENTRY: first 12 bytes from ICONDIRENTRY + 2-byte nID
        group_dir.extend_from_slice(&entry[0..12]);
        group_dir.extend_from_slice(&icon_id.to_le_bytes());
    }

    // RT_GROUP_ICON: MOVEABLE | PURE | DISCARDABLE (0x1030)
    push_resource(&mut res, RT_GROUP_ICON, 1, 0x1030, &group_dir);

    res
}
