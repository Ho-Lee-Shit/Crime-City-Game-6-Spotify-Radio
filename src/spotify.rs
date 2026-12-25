//! Spotify Web API client (PKCE login, player control, playlists).
//! Everything here runs on one worker thread, never on the game thread.

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::emit;
use crate::smtc::Smtc;

const REDIRECT: &str = "http://127.0.0.1:8888/callback";
const SCOPES: &str = "user-read-playback-state user-modify-playback-state \
                      playlist-read-private playlist-read-collaborative user-library-read user-library-modify";
const API: &str = "https://api.spotify.com/v1";

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into());
    base.join("gta6-spotify-phone")
}

/// How long after an action Spotify's new state is read back.
const SETTLE: Duration = Duration::from_millis(200);

/// One thread, idle (0 % CPU) until the app sends something. Commands that pile
/// up while one runs are merged: repeated state polls become one, only the last
/// volume is sent, and the state read-back after an action waits on the queue,
/// never in a sleep, so a new key press is handled at once.
pub fn worker(rx: Receiver<String>) {
    // WinRT (SMTC) on this thread.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut sp = Spotify::new();
    let mut refresh_at: Option<Instant> = None;
    loop {
        let first = match refresh_at {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            },
        };
        let Some(first) = first else {
            refresh_at = None;
            guarded(|| sp.emit_state(false));
            continue;
        };
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        let (mut state, mut full, mut volume, mut acted) = (false, false, None, false);
        for msg in batch {
            let cmd: Value = serde_json::from_str(&msg).unwrap_or(Value::Null);
            match cmd["cmd"].as_str().unwrap_or("") {
                "state" => {
                    state = true;
                    full |= cmd["full"].as_bool().unwrap_or(false);
                }
                "volume" => volume = cmd["percent"].as_i64(),
                "boost" => station_boost(cmd["db"].as_f64().unwrap_or(0.0)),
                "bass" => station_bass(cmd["car"].as_f64().unwrap_or(0.0), cmd["earbuds"].as_f64().unwrap_or(0.0)),
                "party" => station_party(cmd["on"].as_bool().unwrap_or(false)),
                _ => acted |= guarded(|| sp.handle(&cmd)),
            }
        }
        if let Some(v) = volume {
            guarded(|| sp.volume(v));
        }
        if acted {
            refresh_at = Some(Instant::now() + SETTLE);
        } else if state && refresh_at.is_none() {
            guarded(|| sp.emit_state(full));
        }
    }
}

/// Run one step; a failure becomes a message in the app, a panic never reaches the game.
/// True when the step succeeded.
fn guarded(f: impl FnOnce() -> Result<(), String>) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            emit("spotify:error", &json!({ "message": e }).to_string());
            false
        }
        Err(_) => {
            emit("spotify:error", r#"{"message":"erreur interne"}"#);
            false
        }
    }
}

pub struct Spotify {
    agent: ureq::Agent,
    smtc: Smtc,
    client_id: String,
    access: String,
    refresh: String,
    expires: Instant,
    /// Track URIs of the last "liked songs" list, to play it as a queue.
    liked: Vec<String>,
    song: Song,
}

/// The current song as the Web API knows it (Windows' media controls give no URI): looked up
/// once per song while the app is open, for the heart.
#[derive(Default)]
struct Song {
    key: String,
    uri: String,
    liked: bool,
    tries: u32,
}

/// Lookups per song: right after a skip the Web API may still be on the song before.
const SONG_TRIES: u32 = 3;

impl Spotify {
    pub fn new() -> Self {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default().trim().to_string();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(6)))
            .build()
            .into();
        Self {
            agent,
            smtc: Smtc::default(),
            client_id: read("client_id.txt"),
            access: String::new(),
            refresh: read("refresh_token.txt"),
            expires: Instant::now(),
            liked: Vec::new(),
            song: Song::default(),
        }
    }

    fn handle(&mut self, cmd: &Value) -> Result<(), String> {
        let s = |k: &str| cmd.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        // Play/pause/skip/shuffle go through Windows' media controls first: local,
        // instant, no account needed. The Web API is the fallback (and the only
        // way for the library, choosing a song and the volume).
        match s("cmd").as_str() {
            "login" => self.login(),
            "toggle" => {
                let playing = match self.smtc.now() {
                    Some(n) => n.playing,
                    None => self.call("GET", "/me/player", None)?["is_playing"].as_bool().unwrap_or(false),
                };
                if playing {
                    if self.smtc.pause().is_none() {
                        self.call("PUT", "/me/player/pause", None)?;
                    }
                } else {
                    require_game()?; // pausing is always fine, starting sound is not
                    if self.smtc.play().is_none() {
                        self.call("PUT", "/me/player/play", None)?;
                    }
                }
                Ok(())
            }
            "next" => {
                require_game()?;
                if self.smtc.next().is_none() {
                    self.call("POST", "/me/player/next", None)?;
                }
                Ok(())
            }
            "prev" => {
                require_game()?;
                if self.smtc.prev().is_none() {
                    self.call("POST", "/me/player/previous", None)?;
                }
                Ok(())
            }
            "shuffle" => {
                let local = self.smtc.now().and_then(|n| n.shuffle);
                if let Some(on) = local {
                    if self.smtc.set_shuffle(!on) == Some(true) {
                        return Ok(());
                    }
                }
                let on = self.call("GET", "/me/player", None)?["shuffle_state"].as_bool().unwrap_or(false);
                self.call("PUT", &format!("/me/player/shuffle?state={}", !on), None).map(|_| ())
            }
            "repeat" => {
                let local = self.smtc.now().and_then(|n| n.repeat);
                if let Some(mode) = local {
                    if self.smtc.set_repeat(next_repeat(mode)) == Some(true) {
                        return Ok(());
                    }
                }
                let v = self.call("GET", "/me/player", None)?;
                let next = next_repeat(v["repeat_state"].as_str().unwrap_or("off"));
                self.call("PUT", &format!("/me/player/repeat?state={next}"), None).map(|_| ())
            }
            "seek" => {
                let ms = cmd["ms"].as_f64().unwrap_or(0.0).max(0.0) as i64;
                if self.smtc.seek(ms) == Some(true) {
                    return Ok(());
                }
                self.call("PUT", &format!("/me/player/seek?position_ms={ms}"), None).map(|_| ())
            }
            "like" => self.like(),
            "queue" => self.emit_queue(),
            "playlists" => self.emit_playlists(),
            "tracks" => self.emit_tracks(&s("context")),
            "search" => self.emit_search(&s("q")),
            "play" => {
                require_game()?;
                self.play(&s("context"), &s("uri"))
            }
            other => Err(format!("commande inconnue: {other}")),
        }
    }

    fn volume(&mut self, v: i64) -> Result<(), String> {
        let v = v.clamp(0, 100);
        self.call("PUT", &format!("/me/player/volume?volume_percent={v}"), None).map(|_| ())
    }

    /// Look the current song up (URI, already liked?). False: not known, or the Web API is on another song.
    fn find_song(&mut self, key: &str, title: &str, duration_ms: i64) -> Result<bool, String> {
        let p = self.call("GET", "/me/player", None)?;
        let item = &p["item"];
        let uri = item["uri"].as_str().unwrap_or("");
        if !uri.starts_with("spotify:track:") || !same_song(item, title, duration_ms) {
            return Ok(false); // a local file and a podcast have no heart
        }
        let v = self.call("GET", &format!("/me/library/contains?uris={}", enc(uri)), None)?;
        self.song = Song { key: key.into(), uri: uri.into(), liked: v[0].as_bool().unwrap_or(false), tries: 0 };
        Ok(true)
    }

    fn emit_song(&self, title: &str) {
        emit("spotify:song", &json!({ "title": title, "liked": self.song.liked }).to_string());
    }

    /// Add the current song to the liked ones, or take it out.
    fn like(&mut self) -> Result<(), String> {
        let n = self.smtc.now().ok_or("No device found. Open Spotify on your PC.")?;
        let key = song_key(&n.title, &n.artist);
        if (self.song.key != key || self.song.uri.is_empty()) && !self.find_song(&key, &n.title, n.duration_ms)? {
            return Err("Spotify did not recognize this track. Try again.".into());
        }
        let method = if self.song.liked { "DELETE" } else { "PUT" };
        let done = match self.raw(method, &format!("/me/library?uris={}", enc(&self.song.uri)), None) {
            // linked before v1.3.0: that link does not allow changing the library
            Ok((403, _)) => Err("Link your account again: Settings > Spotify account".into()),
            Ok((status, v)) => check(status, v).map(|_| ()),
            Err(e) => Err(e),
        };
        if done.is_ok() {
            self.song.liked = !self.song.liked;
        }
        self.emit_song(&n.title); // on a failure, the app puts its heart back
        done
    }

    /// The song playing, then what comes next (Spotify gives about 20 of them).
    fn emit_queue(&mut self) -> Result<(), String> {
        let v = self.call("GET", "/me/player/queue", None)?;
        let row = |t: &Value, now: bool| {
            let sub = if t["artists"].is_array() { join_names(&t["artists"]) } else { t["show"]["name"].as_str().unwrap_or("").to_string() };
            json!({ "name": t["name"], "sub": sub, "now": now })
        };
        let mut items = Vec::new();
        if v["currently_playing"]["name"].is_string() {
            items.push(row(&v["currently_playing"], true));
        }
        items.extend(v["queue"].as_array().into_iter().flatten().filter(|t| t["name"].is_string()).map(|t| row(t, false)));
        emit("spotify:list", &json!({ "kind": "queue", "items": items }).to_string());
        Ok(())
    }

    fn logged_in(&self) -> bool {
        !self.refresh.is_empty() || !self.access.is_empty()
    }

    // ---------- auth ----------

    fn require_client_id(&self) -> Result<(), String> {
        if self.client_id.is_empty() {
            return Err("Spotify account not linked. Open Library > Log in".into());
        }
        Ok(())
    }

    /// One-time account link (PKCE, no password ever seen by the mod). With no
    /// Client ID yet, the browser first opens a local page that explains how to
    /// get one and takes it pasted in: no file to edit by hand.
    fn login(&mut self) -> Result<(), String> {
        let verifier = random_token(64);
        let state = random_token(16);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(Sha256::digest(verifier.as_bytes()));
        let auth_url = |id: &str| {
            format!(
                "https://accounts.spotify.com/authorize?client_id={}&response_type=code&redirect_uri={}\
                 &code_challenge_method=S256&code_challenge={}&state={}&scope={}",
                enc(id), enc(REDIRECT), challenge, state, enc(SCOPES)
            )
        };
        let listener = TcpListener::bind("127.0.0.1:8888").map_err(|e| format!("port 8888: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let start = if self.client_id.is_empty() { "http://127.0.0.1:8888/".to_string() } else { auth_url(&self.client_id) };
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &start])
            .spawn()
            .map_err(|e| format!("browser: {e}"))?;
        emit("spotify:error", r#"{"message":"Continue in your browser (Alt+Tab)"}"#);

        let deadline = Instant::now() + Duration::from_secs(if self.client_id.is_empty() { 600 } else { 180 });
        let code = loop {
            if Instant::now() > deadline {
                return Err("Sign-in timed out".into());
            }
            let Ok((mut sock, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let _ = sock.set_nonblocking(false);
            let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let (path, q) = parse_request(&req);
            let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
            match path.as_str() {
                "/" => respond(&mut sock, "200 OK", "text/html", &setup_page("")),
                "/setup" => {
                    let id = get("client_id").unwrap_or_default().trim().to_ascii_lowercase();
                    if !valid_client_id(&id) {
                        respond(&mut sock, "200 OK", "text/html",
                            &setup_page("That is not a valid Client ID. It must be 32 characters using only 0-9 and a-f."));
                        continue;
                    }
                    std::fs::write(data_dir().join("client_id.txt"), &id).map_err(|e| e.to_string())?;
                    self.client_id = id;
                    let _ = write!(sock, "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        auth_url(&self.client_id));
                }
                "/callback" => {
                    let ok = get("state").as_deref() == Some(state.as_str()) && get("code").is_some();
                    let body = if ok { DONE_PAGE } else { REFUSED_PAGE };
                    respond(&mut sock, "200 OK", "text/html", body);
                    if ok {
                        break get("code").unwrap();
                    }
                    if get("error").is_some() {
                        return Err("Sign-in was denied".into());
                    }
                }
                _ => respond(&mut sock, "404 Not Found", "text/plain", ""),
            }
        };

        let id = self.client_id.clone();
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT),
            ("client_id", id.as_str()),
            ("code_verifier", verifier.as_str()),
        ];
        self.token_request(&form)?;
        self.song = Song::default(); // the new link may allow more: the heart is looked up again
        emit("spotify:error", r#"{"message":"Account linked"}"#);
        Ok(())
    }

    fn token_request(&mut self, form: &[(&str, &str)]) -> Result<(), String> {
        let mut res = self
            .agent
            .post("https://accounts.spotify.com/api/token")
            .send_form(form.iter().copied())
            .map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let text = res.body_mut().read_to_string().unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status != 200 {
            // A dead refresh token must not loop forever.
            self.refresh.clear();
            let _ = std::fs::remove_file(data_dir().join("refresh_token.txt"));
            return Err(format!("auth {status}: {}", v["error_description"].as_str().unwrap_or(&text)));
        }
        self.access = v["access_token"].as_str().unwrap_or_default().to_string();
        let secs = v["expires_in"].as_u64().unwrap_or(3600);
        self.expires = Instant::now() + Duration::from_secs(secs.saturating_sub(60));
        if let Some(r) = v["refresh_token"].as_str() {
            self.refresh = r.to_string();
            std::fs::write(data_dir().join("refresh_token.txt"), r).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn token(&mut self) -> Result<String, String> {
        if !self.access.is_empty() && Instant::now() < self.expires {
            return Ok(self.access.clone());
        }
        self.require_client_id()?;
        if self.refresh.is_empty() {
            return Err("Spotify account not linked. Open Library > Log in".into());
        }
        let (r, id) = (self.refresh.clone(), self.client_id.clone());
        self.token_request(&[("grant_type", "refresh_token"), ("refresh_token", &r), ("client_id", &id)])?;
        Ok(self.access.clone())
    }

    // ---------- web api ----------

    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let (status, v) = self.raw(method, path, body)?;
        // Spotify open but idle = no *active* device: retry on the first available one.
        if status == 404 && path.starts_with("/me/player") && method != "GET" && !path.contains("device_id") {
            let (_, d) = self.raw("GET", "/me/player/devices", None)?;
            let id = d["devices"].as_array().and_then(|a| a.first()).and_then(|x| x["id"].as_str());
            let Some(id) = id else {
                return Err("No Spotify device found. Open Spotify on your PC.".into());
            };
            let sep = if path.contains('?') { '&' } else { '?' };
            let (s2, v2) = self.raw(method, &format!("{path}{sep}device_id={id}"), body)?;
            return check(s2, v2);
        }
        check(status, v)
    }

    fn raw(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
        let auth = format!("Bearer {}", self.token()?);
        let url = format!("{API}{path}");
        let res = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &auth).call(),
            ("PUT", Some(b)) => self.agent.put(&url).header("Authorization", &auth)
                .header("Content-Type", "application/json").send(b.to_string()),
            ("PUT", None) => self.agent.put(&url).header("Authorization", &auth).send_empty(),
            ("DELETE", _) => self.agent.delete(&url).header("Authorization", &auth).call(),
            (_, Some(b)) => self.agent.post(&url).header("Authorization", &auth)
                .header("Content-Type", "application/json").send(b.to_string()),
            (_, None) => self.agent.post(&url).header("Authorization", &auth).send_empty(),
        };
        let mut res = res.map_err(|e| format!("Network error: {e}"))?;
        let status = res.status().as_u16();
        if status == 401 {
            self.access.clear(); // next call refreshes
        }
        let text = res.body_mut().read_to_string().unwrap_or_default();
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    fn play(&mut self, context: &str, uri: &str) -> Result<(), String> {
        let body = if context == "liked" {
            // A plain URI list only takes a numeric offset.
            let pos = self.liked.iter().position(|u| u == uri).unwrap_or(0);
            json!({ "uris": self.liked, "offset": { "position": pos } })
        } else if context.is_empty() {
            json!({ "uris": [uri] })
        } else if uri.is_empty() {
            json!({ "context_uri": context })
        } else {
            json!({ "context_uri": context, "offset": { "uri": uri } })
        };
        self.call("PUT", "/me/player/play", Some(&body)).map(|_| ())
    }

    /// Current state for the app. Read locally from Windows' media controls
    /// (no network); `full` (sent when the app opens) adds the volume, which
    /// only the Web API knows.
    fn emit_state(&mut self, full: bool) -> Result<(), String> {
        let routed = game_routed();
        let mut st = json!({
            "logged_in": self.logged_in(),
            "client_id": !self.client_id.is_empty(),
            "radio_mod": routed.is_some(),
            "routed": routed == Some(true),
            "spotify": false,
        });
        let now = self.smtc.now();
        if let Some(n) = &now {
            st["spotify"] = json!(true);
            st["playing"] = json!(n.playing);
            st["title"] = json!(n.title);
            st["artist"] = json!(n.artist);
            st["cover"] = json!(n.cover);
            st["progress_ms"] = json!(n.progress_ms);
            st["duration_ms"] = json!(n.duration_ms);
            st["shuffle"] = json!(n.shuffle.unwrap_or(false));
            st["repeat_mode"] = json!(n.repeat.unwrap_or("off"));
        }
        if full && self.logged_in() {
            if let Ok(p) = self.call("GET", "/me/player", None) {
                st["volume"] = json!(p["device"]["volume_percent"].as_i64().unwrap_or(-1));
                if let Some(sh) = p["shuffle_state"].as_bool() {
                    st["shuffle"] = json!(sh);
                }
                if let Some(r) = p["repeat_state"].as_str() {
                    st["repeat_mode"] = json!(r);
                }
            }
        }
        emit("spotify:state", &st.to_string());
        // the heart, after the state so nothing waits for it; its errors stay silent (it is just not shown)
        if let Some(n) = now.filter(|n| self.logged_in() && !n.title.is_empty()) {
            let key = song_key(&n.title, &n.artist);
            if self.song.key != key {
                self.song = Song { key: key.clone(), ..Song::default() };
            }
            if self.song.uri.is_empty() && self.song.tries < SONG_TRIES {
                self.song.tries += 1;
                let _ = self.find_song(&key, &n.title, n.duration_ms);
            }
            if !self.song.uri.is_empty() && (full || self.song.tries == 0) {
                self.song.tries = SONG_TRIES; // said once per song, and when the app opens
                self.emit_song(&n.title);
            }
        }
        Ok(())
    }

    fn emit_playlists(&mut self) -> Result<(), String> {
        let v = self.call("GET", "/me/playlists?limit=50", None)?;
        let mut items = vec![json!({ "name": "Liked Songs", "sub": "", "uri": "liked" })];
        for p in v["items"].as_array().into_iter().flatten() {
            items.push(json!({
                "name": p["name"].as_str().unwrap_or("?"),
                "sub": p["owner"]["display_name"].as_str().unwrap_or(""),
                "uri": p["uri"].as_str().unwrap_or(""),
            }));
        }
        emit("spotify:list", &json!({ "kind": "playlists", "items": items }).to_string());
        Ok(())
    }

    /// Songs matching the text typed in the app. Each plays within its album,
    /// so the music goes on after it.
    fn emit_search(&mut self, q: &str) -> Result<(), String> {
        let q = q.trim();
        if q.is_empty() {
            return Ok(());
        }
        // 10 results: fits the phone and stays within dev-mode app limits.
        let v = self.call("GET", &format!("/search?type=track&limit=10&q={}", enc(q)), None)?;
        let items: Vec<Value> = v["tracks"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t["uri"].is_string())
            .map(|t| json!({ "name": t["name"], "sub": join_names(&t["artists"]), "uri": t["uri"],
                             "context": t["album"]["uri"] }))
            .collect();
        emit("spotify:list", &json!({ "kind": "search", "query": q, "items": items }).to_string());
        Ok(())
    }

    fn emit_tracks(&mut self, context: &str) -> Result<(), String> {
        let v = if context == "liked" {
            self.call("GET", "/me/tracks?limit=50", None)?
        } else {
            let id = context.rsplit(':').next().unwrap_or("");
            // Feb 2026 API: /tracks became /items and each entry's `track` became `item`.
            // ponytail: first 50 tracks only, add paging (offset=) if bigger playlists matter.
            self.call("GET", &format!("/playlists/{id}/items?limit=50"), None)?
        };
        let items: Vec<Value> = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| if e["item"].is_object() { &e["item"] } else { &e["track"] })
            .filter(|t| t["uri"].is_string())
            .map(|t| json!({ "name": t["name"], "sub": join_names(&t["artists"]), "uri": t["uri"] }))
            .collect();
        if context == "liked" {
            self.liked = items.iter().filter_map(|t| t["uri"].as_str().map(String::from)).collect();
        }
        emit("spotify:list", &json!({ "kind": "tracks", "context": context, "items": items }).to_string());
        Ok(())
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, out: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, len: u32) -> u32;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

/// The station's boost (app settings), in dB: vi_radio's own output gain, in thousandths.
fn station_boost(db: f64) {
    let name: Vec<u16> = "vi_radio.asi".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return;
        }
        let f = GetProcAddress(m, b"vi_inject_gain\0".as_ptr());
        if f.is_null() {
            return;
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        f(&boost_thousandths(db));
    }
}

fn boost_thousandths(db: f64) -> u64 {
    let db = if db.is_finite() { db.clamp(0.0, 12.0) } else { 0.0 };
    (1000.0 * 10f64.powf(db / 20.0)).round() as u64
}

/// Bass boost in tenths of a dB, as vi_radio's injector exports expect. Each output is set independently.
fn station_bass(car_db: f64, earbuds_db: f64) {
    let name: Vec<u16> = "vi_radio.asi".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return;
        }
        for (symbol, db) in [(b"vi_inject_bass_car\0".as_ptr(), car_db), (b"vi_inject_bass_earbuds\0".as_ptr(), earbuds_db)] {
            let f = GetProcAddress(m, symbol);
            if f.is_null() {
                continue; // an older vi_radio without the bass exports
            }
            let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
            f(&bass_tenths(db));
        }
    }
}

fn bass_tenths(db: f64) -> u64 {
    let db = if db.is_finite() { db.clamp(0.0, 12.0) } else { 0.0 };
    (db * 10.0).round() as u64
}

/// Party mode (app Settings): experimental +50 dB input drive in the outside-car gain stage, with true-peak limiting.
fn station_party(on: bool) {
    let name: Vec<u16> = "vi_radio.asi".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return;
        }
        let f = GetProcAddress(m, b"vi_inject_party_mode\0".as_ptr());
        if f.is_null() {
            return; // an older vi_radio without Party mode
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        f(&u64::from(on));
    }
}

/// Does the game carry Spotify right now? Asks the bundled, patched vi_radio.asi
/// (c4k3ss' GTA-VI-Spotify-Radio), which plays Spotify through the game's audio
/// (car radio, earbuds) and mutes it on the PC. None = that vi_radio is not loaded.
fn game_routed() -> Option<bool> {
    let name: Vec<u16> = "vi_radio.asi".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return None;
        }
        let f = GetProcAddress(m, b"vi_spotify_routed\0".as_ptr());
        if f.is_null() {
            return None; // upstream vi_radio without the patch
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        Some(f(std::ptr::null()) != 0)
    }
}

/// The app only plays music the game can carry: never on the PC's own speakers.
fn require_game() -> Result<(), String> {
    match game_routed() {
        Some(true) => Ok(()),
        Some(false) => Err("Put in your earbuds or switch the radio to Spotify".into()),
        None => Err("vi_radio.asi (the included version) was not found".into()),
    }
}

/// VISE's scripts folder: our .asi sits in <runner>\plugins, VISE reads
/// `scripts_dir` from <runner>\vise.ini (default "scripts").
pub fn scripts_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let runner = module_path()
            .and_then(|p| p.parent()?.parent().map(PathBuf::from))
            .unwrap_or_else(|| ".".into());
        let ini = std::fs::read_to_string(runner.join("vise.ini")).unwrap_or_default();
        let rel = ini
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == "scripts_dir")
            .map(|(_, v)| v.split(';').next().unwrap_or("").trim().trim_matches('"').to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "scripts".into());
        runner.join(rel)
    })
    .clone()
}

fn module_path() -> Option<PathBuf> {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    let mut h = std::ptr::null_mut();
    let mut buf = [0u16; 1024];
    unsafe {
        let anchor = module_path as *const u16;
        if GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, anchor, &mut h) == 0 {
            return None;
        }
        let n = GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) as usize;
        (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

/// Copy Windows' Segoe UI next to the script so the phone app gets real fonts
/// (VISE loads fonts only from the scripts folder). Missing fonts = default font.
pub fn install_fonts() {
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let dst = scripts_dir().join("spotify_phone").join("fonts");
    let _ = std::fs::create_dir_all(&dst);
    for f in ["segoeui.ttf", "segoeuib.ttf"] {
        if !dst.join(f).exists() {
            let _ = std::fs::copy(windir.join("Fonts").join(f), dst.join(f));
        }
    }
}

fn check(status: u16, v: Value) -> Result<Value, String> {
    match status {
        200..=299 => Ok(v),
        // Dev-mode apps: player control needs Premium, and since Feb 2026 a playlist
        // you follow but don't own can't be read.
        403 => Err("Refused: Spotify Premium is required, or the playlist belongs to another account".into()),
        _ => Err(format!("Spotify {status}: {}", v["error"]["message"].as_str().unwrap_or("error"))),
    }
}

fn song_key(title: &str, artist: &str) -> String {
    format!("{title}\u{1}{artist}")
}

/// Is the Web API's song the one Windows shows? Same title, or same length (titles can be translated).
fn same_song(item: &Value, title: &str, duration_ms: i64) -> bool {
    item["name"].as_str() == Some(title)
        || (duration_ms > 0 && item["duration_ms"].as_i64().is_some_and(|d| (d - duration_ms).abs() <= 1000))
}

/// The repeat button's order, as in Spotify: off, the playlist, the song.
fn next_repeat(mode: &str) -> &'static str {
    match mode {
        "off" => "context",
        "context" => "track",
        _ => "off",
    }
}

fn join_names(arr: &Value) -> String {
    arr.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn random_token(len: usize) -> String {
    const CH: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut b = vec![0u8; len];
    getrandom::fill(&mut b).expect("OS RNG");
    b.iter().map(|x| CH[*x as usize % CH.len()] as char).collect()
}

/// Percent-encode a query value (RFC 3986 unreserved kept).
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Path and query pairs from "GET /path?a=1&b=2 HTTP/1.1".
fn parse_request(req: &str) -> (String, Vec<(String, String)>) {
    let target = req.split_whitespace().nth(1).unwrap_or("");
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let pairs = q
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), dec(v)))
        .collect();
    (path.to_string(), pairs)
}

fn respond(sock: &mut std::net::TcpStream, status: &str, ctype: &str, body: &str) {
    let _ = write!(
        sock,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// A Spotify Client ID is 32 hex characters (also keeps the URL clean).
fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

const PAGE_STYLE: &str = "<meta name=viewport content='width=device-width'><style>\
body{font-family:Segoe UI,sans-serif;background:#121212;color:#fff;max-width:640px;margin:40px auto;padding:0 20px;line-height:1.6}\
a{color:#1ed760}code{background:#2a2a2a;padding:2px 6px;border-radius:4px}\
input{width:100%;padding:10px;font-size:16px;border-radius:6px;border:1px solid #555;background:#1e1e1e;color:#fff;box-sizing:border-box}\
button{margin-top:12px;padding:10px 28px;font-size:16px;border:0;border-radius:24px;background:#1ed760;color:#000;font-weight:600;cursor:pointer}\
.err{color:#ff6b6b}</style>";

/// Local page shown once: how to get a Client ID, and a field to paste it.
fn setup_page(err: &str) -> String {
    format!(
        "<!doctype html><html lang=en><head><title>Link Spotify to GTA VI</title>{PAGE_STYLE}</head><body>\
<h1>Link Spotify to GTA VI</h1>\
<p>Spotify requires each app to have its own Client ID. This takes about two minutes and only needs to be done once.</p>\
<ol><li>Open <a href='https://developer.spotify.com/dashboard' target=_blank>developer.spotify.com/dashboard</a> \
and sign in with your Spotify account.</li>\
<li><b>Create app</b>: choose any name and description. Under <b>Redirect URIs</b>, enter \
<code>{REDIRECT}</code> then select <b>Add</b>. Check <b>Web API</b>, accept the terms, then select <b>Save</b>.</li>\
<li>Open the app you created, copy its <b>Client ID</b> and paste it here:</li></ol>\
<form action=/setup><input name=client_id placeholder='e.g. 1a2b3c4d5e6f...' autofocus autocomplete=off>\
<p class=err>{err}</p><button>Continue</button></form>\
<p>Spotify will then ask you to authorize the app. Select Agree, then return to the game.</p></body></html>"
    )
}

const DONE_PAGE: &str = "<!doctype html><html lang=en><head><title>Spotify connected</title>\
<style>body{font-family:Segoe UI,sans-serif;background:#121212;color:#fff;text-align:center;margin-top:120px}</style>\
</head><body><h1 style='color:#1ed760'>Spotify connected</h1><p>You can close this page and return to the game.</p></body></html>";

const REFUSED_PAGE: &str = "<!doctype html><html lang=en><head><title>Sign-in refused</title>\
<style>body{font-family:Segoe UI,sans-serif;background:#121212;color:#fff;text-align:center;margin-top:120px}</style>\
</head><body><h1>Sign-in refused</h1><p>Try signing in again from the game.</p></body></html>";

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(x) => {
                        out.push(x);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_order_and_song_match() {
        assert_eq!(["off", "context", "track"].map(next_repeat), ["context", "track", "off"]);
        let item = json!({ "name": "One More Time", "duration_ms": 320_357 });
        assert!(same_song(&item, "One More Time", 0));
        assert!(same_song(&item, "Encore une fois", 320_000));
        assert!(!same_song(&item, "Aerodynamic", 212_000) && !same_song(&Value::Null, "x", 0));
    }

    #[test]
    fn station_boost_in_thousandths() {
        assert_eq!(boost_thousandths(0.0), 1000);
        assert_eq!(boost_thousandths(6.0), 1995);
        assert_eq!((boost_thousandths(-20.0), boost_thousandths(99.0), boost_thousandths(f64::NAN)), (1000, 3981, 1000));
    }

    #[test]
    fn bass_boost_in_tenths_of_a_db() {
        assert_eq!(bass_tenths(0.0), 0);
        assert_eq!(bass_tenths(2.0), 20);
        assert_eq!(bass_tenths(12.0), 120);
        assert_eq!((bass_tenths(-20.0), bass_tenths(99.0), bass_tenths(f64::NAN), bass_tenths(f64::INFINITY)), (0, 120, 0, 0));
    }

    #[test]
    fn callback_and_encoding() {
        let (p, q) = parse_request("GET /callback?code=AQ%2Bx_y&state=abc HTTP/1.1\r\nHost: x\r\n");
        assert_eq!(p, "/callback");
        assert_eq!(q, vec![("code".into(), "AQ+x_y".into()), ("state".into(), "abc".into())]);
        let (p, q) = parse_request("GET /favicon.ico HTTP/1.1");
        assert_eq!((p.as_str(), q.len()), ("/favicon.ico", 0));
        assert!(valid_client_id("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcde"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcdeg"));
        assert!(setup_page("x").contains(REDIRECT));
        assert_eq!(dec("100%"), "100%");
        assert_eq!(enc("a b:/"), "a%20b%3A%2F");
        assert_eq!(random_token(64).len(), 64);
    }

    /// Writes the account-link page to target/setup_preview.html to look at it.
    #[test]
    #[ignore]
    fn preview_setup_page() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/target/setup_preview.html"), setup_page("")).unwrap();
    }

    #[test]
    fn status_mapping() {
        assert!(check(204, Value::Null).is_ok());
        let e = check(404, json!({"error": {"message": "nope"}})).unwrap_err();
        assert!(e.contains("404") && e.contains("nope"));
    }
}
