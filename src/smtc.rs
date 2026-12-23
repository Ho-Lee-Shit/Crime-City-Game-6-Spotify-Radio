//! Spotify desktop through Windows' media controls (SMTC): local, instant, no
//! network and no Spotify account link needed. Covers play/pause/skip, the
//! current song, its progress and its cover.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::DataReader;

/// Covers kept on disk; older ones are deleted.
const MAX_COVERS: usize = 100;
/// Spotify's thumbnails are ~300x300 JPEGs; anything far bigger is not one.
const MAX_THUMB: u64 = 4 << 20;

pub struct Now {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub progress_ms: i64,
    pub duration_ms: i64,
    pub shuffle: Option<bool>,
    /// "off", "context" (the playlist) or "track", the Web API's words.
    pub repeat: Option<&'static str>,
    /// Path relative to the scripts folder, "" when there is no cover.
    pub cover: String,
}

#[derive(Default)]
pub struct Smtc {
    mgr: Option<Manager>,
    song_key: String,
    cover: String,
    /// The app id of Spotify's session once found by its window title (Spotify can
    /// register as "Chromium.<id>" instead of a name holding "spotify"). Kept on
    /// disk: paused, Spotify's window no longer shows the song to match it again.
    spotify_id: Option<String>,
    id_loaded: bool,
}

/// Where the found session id is kept between runs.
fn id_file() -> PathBuf {
    crate::spotify::scripts_dir().join("spotify_phone").join("smtc_session.txt")
}

/// A plausible app id: short, printable, no path or line breaks.
fn plausible_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_graphic())
}

/// Titles of the visible top-level windows of Spotify.exe. While a song is loaded
/// the main window's title is "Artist - Title"; paused it reads "Spotify Premium".
fn spotify_window_titles() -> Vec<String> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    fn is_spotify(pid: u32) -> bool {
        let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            return false;
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
        let _ = unsafe { CloseHandle(h) };
        ok.is_ok()
            && String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().ends_with("\\spotify.exe")
    }

    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lparam.0 as *mut Vec<String>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            let mut buf = [0u16; 512];
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
            if n > 0 {
                let mut pid = 0u32;
                unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
                if pid != 0 && is_spotify(pid) {
                    out.push(String::from_utf16_lossy(&buf[..n as usize]));
                }
            }
        }
        BOOL(1)
    }

    let mut titles: Vec<String> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut titles as *mut Vec<String> as isize)) };
    titles
}

impl Smtc {
    fn session(&mut self) -> Option<Session> {
        if self.mgr.is_none() {
            self.mgr = Manager::RequestAsync().ok()?.join().ok();
        }
        let sessions = self.mgr.as_ref()?.GetSessions().ok()?;
        let all: Vec<Session> = (0..sessions.Size().ok()?).filter_map(|i| sessions.GetAt(i).ok()).collect();
        let id_of = |s: &Session| s.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default();
        if !self.id_loaded {
            self.id_loaded = true;
            if let Ok(text) = std::fs::read_to_string(id_file()) {
                let id = text.trim().to_string();
                if plausible_id(&id) {
                    self.spotify_id = Some(id);
                }
            }
        }

        // 1. A session named after Spotify, or the one found before by its window.
        if let Some(s) = all.iter().find(|s| {
            let id = id_of(s);
            id.to_lowercase().contains("spotify") || self.spotify_id.as_deref() == Some(id.as_str())
        }) {
            return Some(s.clone());
        }
        // 2. The session whose song is the one in Spotify.exe's window title.
        let titles = spotify_window_titles();
        if titles.is_empty() {
            return None;
        }
        for s in &all {
            let Some(props) = s.TryGetMediaPropertiesAsync().ok().and_then(|op| op.join().ok()) else {
                continue;
            };
            let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let artist = props.Artist().map(|t| t.to_string()).unwrap_or_default();
            let full = format!("{artist} - {title}");
            if titles.iter().any(|w| *w == full || (artist.is_empty() && w.ends_with(&title))) {
                let id = id_of(s);
                crate::log(&format!("spotify: session found by window title ({id})"));
                if plausible_id(&id) && self.spotify_id.as_deref() != Some(id.as_str()) {
                    let _ = std::fs::write(id_file(), &id);
                }
                self.spotify_id = Some(id);
                return Some(s.clone());
            }
        }
        None
    }

    /// What Spotify plays now; None when Spotify is not running.
    pub fn now(&mut self) -> Option<Now> {
        let s = self.session()?;
        let info = s.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        let shuffle = info.IsShuffleActive().ok().and_then(|r| r.Value().ok());
        let repeat = info.AutoRepeatMode().ok().and_then(|r| r.Value().ok()).map(|r| match r {
            Repeat::Track => "track",
            Repeat::List => "context",
            _ => "off",
        });
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
        let artist = props.Artist().map(|t| t.to_string()).unwrap_or_default();
        let album = props.AlbumTitle().map(|t| t.to_string()).unwrap_or_default();

        // Position is as of LastUpdatedTime; move it on to now while playing.
        let (mut progress_ms, mut duration_ms) = (0, 0);
        if let Ok(t) = s.GetTimelineProperties() {
            let pos = t.Position().map(|p| p.Duration).unwrap_or(0);
            let end = t.EndTime().map(|p| p.Duration).unwrap_or(0);
            let upd = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            let ahead = if playing && upd > 0 { (filetime_now() - upd).max(0) } else { 0 };
            duration_ms = end / 10_000;
            progress_ms = ((pos + ahead) / 10_000).clamp(0, duration_ms.max(0));
        }

        // The cover only changes with the song: read Spotify's thumbnail once per song.
        let key = format!("{title}\u{1}{artist}\u{1}{album}");
        if key != self.song_key {
            self.song_key = key;
            self.cover = save_cover(&props, &self.song_key).unwrap_or_default();
        }
        Some(Now { playing, title, artist, progress_ms, duration_ms, shuffle, repeat, cover: self.cover.clone() })
    }

    /// Each returns None when Spotify is not running, else whether Spotify accepted.
    pub fn play(&mut self) -> Option<bool> {
        self.session()?.TryPlayAsync().ok()?.join().ok()
    }
    pub fn pause(&mut self) -> Option<bool> {
        self.session()?.TryPauseAsync().ok()?.join().ok()
    }
    pub fn next(&mut self) -> Option<bool> {
        self.session()?.TrySkipNextAsync().ok()?.join().ok()
    }
    pub fn prev(&mut self) -> Option<bool> {
        self.session()?.TrySkipPreviousAsync().ok()?.join().ok()
    }
    pub fn set_shuffle(&mut self, on: bool) -> Option<bool> {
        self.session()?.TryChangeShuffleActiveAsync(on).ok()?.join().ok()
    }
    pub fn set_repeat(&mut self, mode: &str) -> Option<bool> {
        let mode = match mode {
            "track" => Repeat::Track,
            "context" => Repeat::List,
            _ => Repeat::None,
        };
        self.session()?.TryChangeAutoRepeatModeAsync(mode).ok()?.join().ok()
    }
    pub fn seek(&mut self, ms: i64) -> Option<bool> {
        self.session()?.TryChangePlaybackPositionAsync(ms * 10_000).ok()?.join().ok()
    }
}

/// Windows FILETIME now (100 ns since 1601), the unit SMTC timestamps use.
fn filetime_now() -> i64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Write the song's thumbnail under scripts/spotify_phone/covers (VISE's
/// draw_image reads only there; it caches by path, hence one file per song).
fn save_cover(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties, key: &str) -> Option<String> {
    let rel = format!("spotify_phone/covers/{:016x}.jpg", fnv(key));
    let path = crate::spotify::scripts_dir().join(&rel);
    if path.exists() {
        return Some(rel);
    }
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMB {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; n as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let dir = path.parent()?.to_path_buf();
    std::fs::create_dir_all(&dir).ok()?;
    // Write then rename: the game never reads half a file.
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    prune(&dir);
    Some(rel)
}

fn prune(dir: &PathBuf) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= MAX_COVERS {
        return;
    }
    files.sort();
    for (_, p) in &files[..files.len() - MAX_COVERS] {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv("a"), 0xaf63dc4c8601ec8c);
        assert_ne!(fnv("a\u{1}b"), fnv("a\u{1}c"));
    }

    /// Reads (never changes) what Spotify plays on this PC: `cargo test -- --ignored live`.
    #[test]
    #[ignore]
    fn live_spotify_read_only() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let t = std::time::Instant::now();
        let mut s = Smtc::default();
        match s.now() {
            Some(n) => println!(
                "spotify: playing={} title={:?} artist={:?} {}/{} ms shuffle={:?} repeat={:?} cover={:?} in {:?}",
                n.playing, n.title, n.artist, n.progress_ms, n.duration_ms, n.shuffle, n.repeat, n.cover, t.elapsed()
            ),
            None => println!("spotify not running (no media session) in {:?}", t.elapsed()),
        }
        if let Some(c) = s.session().and_then(|s| s.GetPlaybackInfo().ok()?.Controls().ok()) {
            println!("spotify allows: repeat={:?} seek={:?}", c.IsRepeatEnabled(), c.IsPlaybackPositionEnabled());
        }
        let t = std::time::Instant::now();
        let _ = s.now();
        println!("second read: {:?}", t.elapsed());
    }
}
