//! (Round 23, `VICTORY_SAMPLER_ORDER=1`, off by default; start-time only) Static samplers given to the card's driver
//! in one order in every process.
//!
//! Port of foxhound v0.8 `pipeline/samplers.rs` (readmet3xt-lab/foxhound 4349ab5, GPL-3.0-or-later; on by default
//! there, `VICTORY_SAMPLER_ORDER=0` off). Foxhound's measurements (4070 SUPER), from its notes:
//!
//! The driver keeps static samplers in a table of its own, in the order in which a process first makes each, and a
//! compiled pipeline holds its samplers' places in that table (`library`'s `with_static_samplers`). The driver's cache
//! on disk finds a pipeline again only where those places are the same. The title's pipelines are made by several
//! threads in the order the title asks for them, so the places differed from run to run:
//!
//! - 120 pipelines made from a folder never used before: 13.6 s the first time, 0.6 s again in the same order,
//!   2.5 s in the reverse order (compiled again), 0.6 s in the reverse order again.
//! - The title started to its menu: 15 pipelines a second with 12 processors busy for 13 s, on the first start and on
//!   every later one; the opening then ran at 3 to 9 frames a second for 30 s. The driver's cache grew by 46 MB with
//!   every such start.
//!
//! So every distinct static sampler is written to a list in the cache ([`FILE`], one line each, in the order first
//! met), and every process makes them all in that order when its device is made ([`prime`]), in root signatures of
//! their own that live as long as the process: a sampler's place is then its line in the list, whoever asks first. A
//! sampler met later ([`know`]) is added at the end, by one process at a time. The title has 28 in all (the driver's
//! table holds 2,032).
//!
//! In this tree: the first run with the switch writes the list (and compiles as before); from the second run on the
//! places are the same and the driver's cache can find the pipelines again (`round23 sampler-order` meter: pipelines
//! with static samplers and their time). It also makes pipelines loaded from our library with static samplers
//! (`VICTORY_SAMPLERS_MADE` unset) sample through their own samplers, as the places are those of the run that stored
//! them once both ran with the list.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use victory_shader::emit::StaticSampler;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;

/// The list, beside the pipeline library.
const FILE: &str = "static-samplers.txt";

/// A sampler as the host is given it: filter, the three address modes, the LOD bias (bits), the anisotropy, the
/// comparison, the border, the least and the greatest LOD (bits).
type Words = [u32; 10];

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Those made so far in this process, for [`know`]'s quick answer.
static SEEN: RwLock<Option<HashSet<Words>>> = RwLock::new(None);

struct Made {
    known: HashSet<Words>,
    /// The root signatures that hold them: kept, so that the driver keeps their places.
    kept: Vec<ID3D12RootSignature>,
}

// SAFETY: D3D12 objects are free-threaded; these are only held.
unsafe impl Send for Made {}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

fn on() -> bool {
    crate::round23::sampler_order()
}

/// (PB, pipes-ahead) `VICTORY_SAMPLER_ORDER=1`: this process makes its static samplers in the list's order.
pub(crate) fn ordered() -> bool {
    on()
}

/// (PB) Set when the list could not be opened or added to: this process's places may then be its own, and its
/// pipelines with static samplers are neither stored nor loaded (`library::blob_folder`).
static BROKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (PB) Whether this process's sampler places may differ from the list's ([`BROKEN`]).
pub(crate) fn list_broken() -> bool {
    BROKEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// (PB) The first line of a list this tree makes: its name, never a sampler ([`parse`] passes it by).
const NAMED: &str = "# list ";

/// (PB) The list's name: what the folder of stored static-sampler pipelines is called by (`library::blob_folder_for`).
/// The list is only ever added to, so the places of its samplers stay as long as it lives; a list removed and made
/// again (other places) has another name. `None` without a folder or a list yet; once known, this process's for good.
pub(crate) fn list_id() -> Option<&'static str> {
    static ID: OnceLock<String> = OnceLock::new();
    if let Some(id) = ID.get() {
        return Some(id);
    }
    let id = id_of(&std::fs::read(DIR.get()?.join(FILE)).ok()?)?;
    Some(ID.get_or_init(|| id))
}

/// [`list_id`] of the list's bytes: the name its first line gives; for a list without one (made by a build before
/// this one) a hash of what it holds now, so that it is another once the list has grown; `None` for a list without a
/// name or a sampler.
fn id_of(listed: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(listed);
    if let Some(name) = text.lines().next().and_then(|l| l.strip_prefix(NAMED)) {
        let name: String = name.trim().chars().filter(char::is_ascii_hexdigit).take(16).collect();
        return (!name.is_empty()).then_some(name);
    }
    text.lines().filter_map(parse).next()?;
    Some(blake3::hash(listed).to_hex()[..12].to_owned())
}

/// (PB) A new list's first line ([`NAMED`]): a name no other list has had.
fn new_name() -> String {
    let mut h = blake3::Hasher::new();
    h.update(&std::process::id().to_le_bytes());
    h.update(&std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()).to_le_bytes());
    h.update(&(DIR.get().map(|d| d.as_os_str().len()).unwrap_or(0) as u64).to_le_bytes());
    format!("{NAMED}{}\n", &h.finalize().to_hex()[..16])
}

/// The list is kept in `dir` (the pipelines' folder of the cache) from now on.
pub(crate) fn use_folder(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// What `victory warm` adds to its fingerprint (`known::fingerprint`): pipelines made with the samplers in another
/// order are not the driver's to find again. Empty with the switch off (the fingerprint is then as before).
pub(crate) fn order() -> Vec<u8> {
    if !on() {
        return Vec::new();
    }
    let mut bytes = b"static samplers in one order, made first\n".to_vec();
    // (PB, pipes-ahead) A named list by its name: what is added to it leaves the places of what was made before as
    // they were, so a warm that goes on where it stopped is not made to begin again; it is named first here.
    name_list();
    match list_id() {
        Some(name) => bytes.extend(name.as_bytes()),
        None => bytes.extend(DIR.get().and_then(|d| std::fs::read(d.join(FILE)).ok()).unwrap_or_default()),
    }
    bytes
}

/// (PB) Gives the list its name ([`NAMED`]) if there is no list yet, without a device (a warm's first process).
fn name_list() {
    if !on() || DIR.get().is_none_or(|d| d.join(FILE).exists()) {
        return;
    }
    if let Some(mut file) = open_alone() {
        let mut listed = String::new();
        let _ = file.read_to_string(&mut listed);
        if listed.is_empty() && file.write_all(new_name().as_bytes()).is_err() {
            BROKEN.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Makes the samplers of the list, in its order: called when the device is made, before anything else has a static
/// sampler.
pub(crate) fn prime(device: &ID3D12Device) {
    if on() {
        let made = sync(device, &[], true);
        tracing::warn!(
            samplers = made,
            list = ?DIR.get().map(|d| d.join(FILE)),
            "ROUND 23 SWITCH ON: VICTORY_SAMPLER_ORDER=1: static samplers made in the order of the cache's list"
        );
    }
}

/// A shader with these static samplers is about to get a pipeline, or was translated: those not yet in the list are
/// added to it and made.
pub(crate) fn know(samplers: &[StaticSampler]) {
    if samplers.is_empty() || !on() {
        return;
    }
    // Not `host()`: a translation must not open the device.
    let Some(host) = crate::host::host_made() else { return };
    let supported = aniso_point_mip(&host.device);
    let words: Vec<Words> = samplers.iter().map(|s| words(s, supported)).collect();
    {
        let seen = SEEN.read().unwrap_or_else(|e| e.into_inner());
        if seen.as_ref().is_some_and(|seen| words.iter().all(|w| seen.contains(w))) {
            return;
        }
    }
    sync(&host.device, &words, false);
}

/// As `pipeline::host` asks it.
fn aniso_point_mip(device: &ID3D12Device) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS19::default();
        // SAFETY: the feature query writes the structure of the given size.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS19,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            )
        }
        .is_ok()
            && options.AnisoFilterWithPointMipSupported.as_bool()
    })
}

fn words(s: &StaticSampler, aniso_point_mip_supported: bool) -> Words {
    let [u, v, w] = s.address;
    [
        s.filter_for_host(aniso_point_mip_supported),
        u,
        v,
        w,
        s.mip_lod_bias.to_bits(),
        s.max_anisotropy,
        s.comparison,
        s.border,
        s.min_lod.to_bits(),
        s.max_lod.to_bits(),
    ]
}

fn line(w: &Words) -> String {
    w.iter().map(|v| format!("{v:x}")).collect::<Vec<_>>().join(" ")
}

fn parse(line: &str) -> Option<Words> {
    let mut words = [0u32; 10];
    let mut given = line.split_ascii_whitespace();
    for w in &mut words {
        *w = u32::from_str_radix(given.next()?, 16).ok()?;
    }
    given.next().is_none().then_some(words)
}

/// The list's file, open for this process alone (others wait in their own call of this), or `None` without a folder
/// or after ten seconds.
fn open_alone() -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = DIR.get()?;
    let _ = std::fs::create_dir_all(dir);
    let began = Instant::now();
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(dir.join(FILE)) {
            Ok(file) => return Some(file),
            Err(_) if began.elapsed() < Duration::from_secs(10) => {
                // (Another process has it open.)
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                BROKEN.store(true, std::sync::atomic::Ordering::Relaxed);
                tracing::warn!(error = %e, "the list of static samplers could not be opened; their order is this process's own");
                return None;
            }
        }
    }
}

/// Makes what the list holds and this process has not made yet, in the list's order, then `mine` where new (added to
/// the list). How many this process has made in all. `first`: at the device's making (for the meter).
fn sync(device: &ID3D12Device, mine: &[Words], first: bool) -> usize {
    let began = Instant::now();
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let made = made.get_or_insert_with(|| Made { known: HashSet::new(), kept: Vec::new() });
    let mut file = open_alone();
    let mut listed = String::new();
    if let Some(file) = &mut file {
        let _ = file.read_to_string(&mut listed);
    }
    let mut new = Vec::new();
    let mut from_list = 0u64;
    for w in listed.lines().filter_map(parse) {
        if made.known.insert(w) {
            new.push(w);
            from_list += 1;
        }
    }
    // (PB) A list made now gets its name first ([`list_id`]).
    let mut added = if file.is_some() && listed.is_empty() { new_name() } else { String::new() };
    let mut added_n = 0u64;
    for w in mine {
        if made.known.insert(*w) {
            new.push(*w);
            added.push_str(&line(w));
            added.push('\n');
            added_n += 1;
        }
    }
    for w in &new {
        match root_with(device, w) {
            Ok(root) => made.kept.push(root),
            Err(e) => tracing::warn!(error = %e, sampler = line(w), "a static sampler of the list was refused"),
        }
    }
    if let Some(file) = &mut file
        && !added.is_empty()
    {
        if !listed.is_empty() && !listed.ends_with('\n') {
            added.insert(0, '\n');
        }
        if let Err(e) = file.seek(SeekFrom::End(0)).and_then(|_| file.write_all(added.as_bytes())) {
            BROKEN.store(true, std::sync::atomic::Ordering::Relaxed);
            tracing::warn!(error = %e, "the list of static samplers was not written");
        }
    }
    drop(file);
    let mut seen = SEEN.write().unwrap_or_else(|e| e.into_inner());
    seen.get_or_insert_default().extend(new);
    if crate::round23::meter() {
        use crate::round23::{SO_ADDED, SO_NS_ROOTS, SO_PRIMED, add};
        add(SO_PRIMED, if first { from_list } else { 0 });
        add(SO_ADDED, added_n + if first { 0 } else { from_list });
        add(SO_NS_ROOTS, began.elapsed().as_nanos() as u64);
    }
    made.known.len()
}

/// A root signature with the one static sampler `w`.
fn root_with(device: &ID3D12Device, w: &Words) -> windows::core::Result<ID3D12RootSignature> {
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER(w[0] as i32),
        AddressU: D3D12_TEXTURE_ADDRESS_MODE(w[1] as i32),
        AddressV: D3D12_TEXTURE_ADDRESS_MODE(w[2] as i32),
        AddressW: D3D12_TEXTURE_ADDRESS_MODE(w[3] as i32),
        MipLODBias: f32::from_bits(w[4]),
        MaxAnisotropy: w[5],
        ComparisonFunc: D3D12_COMPARISON_FUNC(w[6] as i32),
        BorderColor: D3D12_STATIC_BORDER_COLOR(w[7] as i32),
        MinLOD: f32::from_bits(w[8]),
        MaxLOD: f32::from_bits(w[9]),
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                ..Default::default()
            },
        },
    };
    // SAFETY: the description points at `sampler`, which lives through the call; the blob is read in full before it
    // is released.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None)?;
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes)
    }
}

/// (Round 23 meter) A pipeline with static samplers being made or loaded: its time, counted when this goes.
pub(crate) struct Timed(Option<Instant>);

impl Timed {
    pub(crate) fn new(samplers: bool) -> Timed {
        Timed((samplers && crate::round23::meter()).then(Instant::now))
    }
}

impl Drop for Timed {
    fn drop(&mut self) {
        crate::round23::timed(self.0, crate::round23::SO_NS_PIPES, crate::round23::SO_PIPES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_back_as_its_sampler() {
        let w: Words = [0x15, 3, 3, 3, 0, 1, 1, 0, 0, 0x4140_0000];
        assert_eq!(parse(&line(&w)), Some(w));
        assert_eq!(parse("15 3 3"), None);
        assert_eq!(parse("15 3 3 3 0 1 1 0 0 41400000 7"), None);
        assert_eq!(parse(""), None);
    }

    /// (PB) The stored static-sampler pipelines' folder is named by the list: a named list by its name whatever is
    /// added to it; one without a name (an older build's) by what it holds, so another once it has grown or was
    /// written again in another order; none without a name or a sampler.
    #[test]
    fn a_list_is_named_by_its_first_line_or_by_what_it_holds() {
        let a = line(&[0x15, 3, 3, 3, 0, 1, 1, 0, 0, 0x4140_0000]) + "\n";
        let b = line(&[0x55, 1, 1, 1, 0, 16, 1, 0, 0, 0x4140_0000]) + "\n";
        assert_eq!(id_of(b""), None);
        assert_eq!(id_of(b"\n\n"), None);
        assert_eq!(id_of(b"not a sampler\n"), None);
        // An older build's list.
        let one = id_of(a.as_bytes()).expect("a list");
        assert_eq!(one.len(), 12);
        assert_eq!(id_of(a.as_bytes()).as_deref(), Some(one.as_str()));
        let grown = id_of(format!("{a}{b}").as_bytes()).expect("a list");
        assert_ne!(one, grown);
        assert_ne!(grown, id_of(format!("{b}{a}").as_bytes()).expect("a list"));
        // A named list keeps its name as it grows; a list made again has another.
        let name = new_name();
        assert!(name.starts_with(NAMED) && name.ends_with('\n'));
        assert_eq!(parse(name.trim_end()), None, "the name is not read as a sampler");
        let named = id_of(name.as_bytes()).expect("named");
        assert_eq!(named.len(), 16);
        assert_eq!(id_of(format!("{name}{a}{b}").as_bytes()).as_deref(), Some(named.as_str()));
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert_ne!(id_of(new_name().as_bytes()).as_deref(), Some(named.as_str()));
        assert_eq!(id_of(b"# list \n"), None);
    }
}
