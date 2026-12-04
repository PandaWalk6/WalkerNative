//! (Engineer DL1, `VICTORY_DLSS=quality`, Series X profile only) Places in the title's code changed at load, in the
//! mapped image only (never the files on disk, never the image cache): the title then upscales through its
//! FidelityFX path, whose dispatches DLSS takes (`victory_hle::fidelityfx`), and with `VICTORY_DLSS_OUTPUT=2560x1440`
//! it presents a 2560x1440 picture whose scene is drawn at Quality's 2/3 (1706x960), every pass sized by the title's
//! own size code.
//!
//! What the title does (game_scarlett_master.exe 1.0.2.1, image offsets; READ from the sibling project Darner's notes,
//! `apps/darner/src/native_1440p.rs`, GPL-3.0, after DexNom's fork, and checked here against the bytes):
//! - +0x7e9421 `mov eax, 6; cmovne eax, ecx`: the renderer, 6 (its own temporal pass, `CS_TAA2_Resolve`) unless the
//!   console is a Series S with the upscaler, 7 (the FidelityFX path). Made 7 always.
//! - +0x28ef69a `movzx eax, al; mov [r14+0x90], eax; test al, al; jne`: the FidelityFX path's render size, scaled
//!   (2/3 of the output, the constant at +0x615d95c) only on Series S. Made "quality, scaled" always.
//! - With a 2560x1440 output: +0x1d70b98, the last store of the settings' video block (`vmovups [rsi+0x638], ymm0`),
//!   becomes a jump to code of ours in padding at +0x55ff285 that stores it, then writes what the Series S preset
//!   writes (the legacy UI flag 1 at +0x638, the legacy UI size 3840x2160 at +0x63c) and the output size at +0x654,
//!   and jumps back. Without the legacy flag the menus and HUD were laid out 1.5 times too large (Darner).
//! - With it: +0x247ad4a `mov ecx, 0x4000000`, the UI memory pool's Series X size, grown to hold two 3840x2160 legacy
//!   UI surfaces and two 2560x1440 UI targets (else the title stops at its allocator's check, Darner).
//! - Only checked, left as they are: the scaled branch's load (+0x28ef6b2) and its constant 2/3 (+0x615d95c), the
//!   temporal scene scale 2/3 (+0x28f1e7e), the Series X SDR display mode 3840x2160 at 60 (+0x615c100: the pause map
//!   and the layout follow it, as on Series S).
//!
//! Every place is compared with the stock bytes first; if one differs (another build), nothing is changed.

/// A place in the image: its offset, the bytes there in the stock build, and what goes there (`None`: only
/// checked).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub name: &'static str,
    pub at: usize,
    pub stock: Vec<u8>,
    pub code: Option<Vec<u8>>,
}

const RENDERER: usize = 0x007e_9421;
const SIZING: usize = 0x028e_f69a;
const SCALED_LOAD: usize = 0x028e_f6b2;
const UPSCALER_SCALE: usize = 0x0615_d95c;
const TEMPORAL_SCALE: usize = 0x028f_1e7e;
const SDR_MODE: usize = 0x0615_c100;
const UI_POOL: usize = 0x0247_ad4a;
const SETTINGS_STORE: usize = 0x01d7_0b98;
const SETTINGS_STORE_LEN: usize = 11;
const CAVE: usize = 0x055f_f285;
const CAVE_LEN: usize = 59;

/// The FidelityFX quality mode the title notes for Quality (native 0, quality 1, balanced 2, ...).
const FFX_QUALITY: u8 = 1;
/// 2/3 as the title stores it.
const TWO_THIRDS: [u8; 4] = [0xab, 0xaa, 0x2a, 0x3f];

/// The outputs a run may ask for (`VICTORY_DLSS_OUTPUT`): 2560x1440 only, the size the UI pool is made for here (a
/// wider one broke the picture past 2560 columns in Darner).
pub const OUTPUTS: [(u32, u32); 1] = [(2560, 1440)];

/// `VICTORY_DLSS_OUTPUT`: `2560x1440` (or `1440`, `1440p`); `Err` names a value that is not one of [`OUTPUTS`].
pub fn output_named(value: &str) -> Result<Option<(u32, u32)>, String> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "" | "0" | "off" | "native" | "stock" => Ok(None),
        "1440" | "1440p" | "2560x1440" => Ok(Some((2560, 1440))),
        _ => Err(format!("VICTORY_DLSS_OUTPUT={value}: only 2560x1440 is known; the title's own output is kept")),
    }
}

/// The output `VICTORY_DLSS_OUTPUT` asks for, if any.
pub fn asked_output() -> Option<(u32, u32)> {
    match output_named(&std::env::var("VICTORY_DLSS_OUTPUT").unwrap_or_default()) {
        Ok(output) => output,
        Err(why) => {
            tracing::warn!("{why}");
            None
        }
    }
}

/// Bytes of one 64 KiB-tiled RGBA8 surface (tiles of 128 by 128 texels).
fn ui_surface_bytes(width: u32, height: u32) -> u64 {
    u64::from(width.div_ceil(128)) * u64::from(height.div_ceil(128)) * 0x1_0000
}

/// The UI pool for a 2560x1440 output with the legacy UI: two 3840x2160 legacy surfaces and two 2560x1440 targets,
/// rounded up to 2 MiB (the title's check allows no more than 0x1fffff left over).
fn ui_pool_bytes() -> u32 {
    let bytes = 2 * ui_surface_bytes(3840, 2160) + 2 * ui_surface_bytes(2560, 1440);
    bytes.next_multiple_of(2 << 20) as u32
}

/// Our code in the padding: the title's store, the three settings as the Series S preset has them with `output`,
/// `vzeroupper`, the jump back behind the changed store.
fn cave_code(output: (u32, u32)) -> Vec<u8> {
    let pair = |w: u32, h: u32| (u64::from(h) << 32 | u64::from(w)).to_le_bytes();
    let mut code = Vec::with_capacity(CAVE_LEN);
    code.extend_from_slice(&[0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00]); // vmovups [rsi+0x638], ymm0
    code.extend_from_slice(&[0xc6, 0x86, 0x38, 0x06, 0x00, 0x00, 0x01]); // mov byte [rsi+0x638], 1
    code.extend_from_slice(&[0x48, 0xb8]); // mov rax, 3840x2160
    code.extend_from_slice(&pair(3840, 2160));
    code.extend_from_slice(&[0x48, 0x89, 0x86, 0x3c, 0x06, 0x00, 0x00]); // mov [rsi+0x63c], rax
    code.extend_from_slice(&[0x48, 0xb8]); // mov rax, output
    code.extend_from_slice(&pair(output.0, output.1));
    code.extend_from_slice(&[0x48, 0x89, 0x86, 0x54, 0x06, 0x00, 0x00]); // mov [rsi+0x654], rax
    code.extend_from_slice(&[0xc5, 0xf8, 0x77]); // vzeroupper
    let back = (SETTINGS_STORE + SETTINGS_STORE_LEN) as i64 - (CAVE + code.len() + 5) as i64;
    code.push(0xe9); // jmp back
    code.extend_from_slice(&(back as i32).to_le_bytes());
    code
}

/// The places for Quality, with a 2560x1440 output if `output` names it.
pub fn sites(output: Option<(u32, u32)>) -> Vec<Site> {
    let mut sites = vec![
        Site {
            name: "renderer selection",
            at: RENDERER,
            stock: vec![0xb8, 0x06, 0x00, 0x00, 0x00, 0x0f, 0x45, 0xc1],
            code: Some(vec![0xb8, 0x07, 0x00, 0x00, 0x00, 0x90, 0x90, 0x90]),
        },
        Site {
            name: "FidelityFX path's render size",
            at: SIZING,
            stock: vec![0x0f, 0xb6, 0xc0, 0x41, 0x89, 0x86, 0x90, 0x00, 0x00, 0x00, 0x84, 0xc0, 0x75, 0x0a],
            // mov eax, quality; mov [r14+0x90], eax; jmp scaled
            code: Some(vec![0xb8, FFX_QUALITY, 0x00, 0x00, 0x00, 0x41, 0x89, 0x86, 0x90, 0x00, 0x00, 0x00, 0xeb, 0x0a]),
        },
        Site { name: "the scaled branch's load", at: SCALED_LOAD, stock: vec![0xc5, 0xfa, 0x10, 0x05, 0xa2, 0xe2, 0x86, 0x03], code: None },
        Site { name: "the upscaler's scale (2/3)", at: UPSCALER_SCALE, stock: TWO_THIRDS.to_vec(), code: None },
        Site { name: "the temporal scene scale (2/3)", at: TEMPORAL_SCALE, stock: TWO_THIRDS.to_vec(), code: None },
    ];
    if let Some(output) = output {
        let mut store = vec![0x90; SETTINGS_STORE_LEN];
        store[0] = 0xe9;
        store[1..5].copy_from_slice(&((CAVE as i64 - (SETTINGS_STORE + 5) as i64) as i32).to_le_bytes());
        let mut pool = vec![0xb9];
        pool.extend_from_slice(&ui_pool_bytes().to_le_bytes());
        let cave = cave_code(output);
        sites.extend([
            Site {
                name: "the Series X SDR display mode (3840x2160, 60 Hz)",
                at: SDR_MODE,
                stock: vec![0x00, 0x0f, 0x00, 0x00, 0x70, 0x08, 0x00, 0x00, 0x3c, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00],
                code: None,
            },
            Site { name: "the UI pool's Series X size", at: UI_POOL, stock: vec![0xb9, 0x00, 0x00, 0x00, 0x04], code: Some(pool) },
            Site {
                name: "the settings' video block store",
                at: SETTINGS_STORE,
                stock: vec![0xc5, 0xfc, 0x11, 0x86, 0x38, 0x06, 0x00, 0x00, 0xc5, 0xf8, 0x77],
                code: Some(store),
            },
            Site { name: "padding for our settings code", at: CAVE, stock: vec![0xcc; cave.len()], code: Some(cave) },
        ]);
    }
    sites
}

/// Where the image's bytes differ from `sites`' stock ones (the names); empty if all are as expected.
pub fn mismatches(image: &[u8], sites: &[Site]) -> Vec<&'static str> {
    sites
        .iter()
        .filter(|s| s.at.checked_add(s.stock.len()).is_none_or(|end| end > image.len()) || image[s.at..s.at + s.stock.len()] != s.stock[..])
        .map(|s| s.name)
        .collect()
}

/// Writes `sites` into the image mapped at `base` (`size` bytes), all or nothing: `Err` names the places whose
/// bytes are not the stock ones, and nothing is changed then.
///
/// # Safety
/// The image is mapped at `base` for `size` bytes and none of its code runs yet.
#[cfg(windows)]
pub unsafe fn apply(base: usize, size: usize, sites: &[Site]) -> Result<usize, String> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the mapped image (the caller's promise).
    let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
    let wrong = mismatches(image, sites);
    if !wrong.is_empty() {
        return Err(format!("the title's bytes are not the stock ones at: {}", wrong.join(", ")));
    }
    let mut written = 0;
    for site in sites {
        let Some(code) = &site.code else { continue };
        let at = base + site.at;
        let mut old = 0;
        // SAFETY: inside the mapped image (checked above), made writable for this and put back; nothing runs it yet.
        unsafe {
            if VirtualProtect(at as *const _, code.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                return Err(format!("{}: Windows would not make it writable (written before it: {written})", site.name));
            }
            std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
            VirtualProtect(at as *const _, code.len(), old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), at as *const _, code.len());
        }
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names() {
        assert_eq!(output_named(""), Ok(None));
        assert_eq!(output_named("1440p"), Ok(Some((2560, 1440))));
        assert_eq!(output_named(" 2560X1440 "), Ok(Some((2560, 1440))));
        assert!(output_named("3440x1440").is_err());
        assert!(output_named("1920x1080").is_err());
    }

    /// The UI pool holds two legacy 3840x2160 surfaces and two 2560x1440 targets: 0x5e00000, the size Darner's
    /// test expects of its own computation.
    #[test]
    fn the_ui_pool_holds_the_legacy_surfaces() {
        assert_eq!(ui_surface_bytes(3840, 2160), 30 * 17 * 0x1_0000);
        assert_eq!(ui_pool_bytes(), 0x05e0_0000);
        let sites = sites(Some((2560, 1440)));
        let pool = sites.iter().find(|s| s.at == UI_POOL).unwrap();
        assert_eq!(pool.code.as_deref(), Some(&[0xb9, 0x00, 0x00, 0xe0, 0x05][..]));
    }

    /// The store becomes a jump to the padding, whose code ends with a jump back behind the store and fits.
    #[test]
    fn the_settings_code_goes_there_and_back() {
        let sites = sites(Some((2560, 1440)));
        let store = sites.iter().find(|s| s.at == SETTINGS_STORE).unwrap().code.clone().unwrap();
        assert_eq!(store.len(), SETTINGS_STORE_LEN);
        let to = i32::from_le_bytes(store[1..5].try_into().unwrap());
        assert_eq!((SETTINGS_STORE + 5).wrapping_add_signed(to as isize), CAVE);
        let cave = cave_code((2560, 1440));
        assert!(cave.len() <= CAVE_LEN);
        let back = i32::from_le_bytes(cave[cave.len() - 4..].try_into().unwrap());
        assert_eq!((CAVE + cave.len()).wrapping_add_signed(back as isize), SETTINGS_STORE + SETTINGS_STORE_LEN);
        // The output size as the title keeps it: width, then height.
        let at = cave.windows(2).rposition(|w| w == [0x48, 0xb8]).unwrap();
        assert_eq!(&cave[at + 2..at + 10], &(1440u64 << 32 | 2560).to_le_bytes());
    }

    /// The scaled branch: the sizing's jump lands on the load of 2/3.
    #[test]
    fn the_sizing_jumps_to_the_scaled_load() {
        let sizing = sites(None).into_iter().find(|s| s.at == SIZING).unwrap().code.unwrap();
        assert_eq!(sizing.len(), 14);
        assert_eq!(SIZING + 14 + usize::from(sizing[13]), SCALED_LOAD);
        // The load's displacement names the 2/3 constant.
        let disp = i32::from_le_bytes([0xa2, 0xe2, 0x86, 0x03]);
        assert_eq!((SCALED_LOAD + 8).wrapping_add_signed(disp as isize), UPSCALER_SCALE);
    }

    /// All or nothing: one place that differs and nothing is changed.
    #[test]
    fn one_place_that_differs_stops_all() {
        let sites = sites(Some((2560, 1440)));
        let end = sites.iter().map(|s| s.at + s.stock.len()).max().unwrap();
        let mut image = vec![0u8; end];
        for s in &sites {
            image[s.at..s.at + s.stock.len()].copy_from_slice(&s.stock);
        }
        assert!(mismatches(&image, &sites).is_empty());
        image[RENDERER] = 0xb9;
        assert_eq!(mismatches(&image, &sites), vec!["renderer selection"]);
        assert_eq!(mismatches(&image[..100], &sites).len(), sites.len());
    }

    /// With the retail executable named by `VICTORY_TEST_TITLE_IMAGE` (read only; nothing of it is kept here):
    /// every place holds the stock bytes. Without it, nothing is checked.
    #[test]
    fn the_retail_image_has_the_stock_bytes() {
        let Some(path) = std::env::var_os("VICTORY_TEST_TITLE_IMAGE") else { return };
        let bytes = std::fs::read(path).unwrap();
        let image = crate::prepare(&bytes).unwrap();
        let mapped = image_layout(&image);
        assert!(mismatches(&mapped, &sites(Some((2560, 1440)))).is_empty());
    }

    /// The image's sections at their offsets, as mapped.
    fn image_layout(image: &crate::PreparedImage) -> Vec<u8> {
        let size = image.info.size_of_image as usize;
        let mut mapped = vec![0u8; size];
        for (rva, len) in [(RENDERER, 8), (SIZING, 14), (SCALED_LOAD, 8), (UPSCALER_SCALE, 4), (TEMPORAL_SCALE, 4), (SDR_MODE, 16), (UI_POOL, 5), (SETTINGS_STORE, 11), (CAVE, CAVE_LEN)] {
            let offset = image.info.rva_to_file_offset(rva as u32).unwrap() as usize;
            mapped[rva..rva + len].copy_from_slice(&image.bytes[offset..offset + len]);
        }
        mapped
    }
}
