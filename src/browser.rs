//! A real web browser without a window, for the PC in the world: the Chromium that
//! is installed here, run with a profile of its own and steered through its
//! DevTools protocol. It sends pictures of its page, and its sound goes through a
//! second page ("the ears") that turns it down and puts it in its place.

use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use image::RgbaImage;
use serde_json::{json, Value};

/// The page's size, in its pixels
pub const PAGE: [u32; 2] = [1024, 804];
pub const HOME: &str = "https://www.youtube.com/";
const SEARCH: &str = "https://duckduckgo.com/?q=";
/// Where the ears are. Nothing is asked of the network for it
const EARS: &str = "https://ears.invalid/";
const FLATPAKS: [&str; 5] = [
    "org.chromium.Chromium",
    "io.github.ungoogled_software.ungoogled_chromium",
    "com.google.Chrome",
    "com.brave.Browser",
    "com.microsoft.Edge",
];
const PROGRAMS: [&str; 9] = [
    "chromium",
    "chromium-browser",
    "google-chrome-stable",
    "google-chrome",
    "chrome",
    "brave",
    "brave-browser",
    "microsoft-edge",
    "msedge",
];

/// Runs in every page before its own scripts. There is one window without tabs, so
/// links for new ones open in it, and lists to choose from are drawn by the page, as
/// the system's do not show in its pictures
const IN_PAGES: &str = r#"(() => {
  const here = a => { if (a && a.target && a.target !== '_self') a.target = '_self'; };
  addEventListener('click', e => here(e.composedPath().find(n => n.tagName === 'A')), true);
  addEventListener('submit', e => here(e.target), true);
  window.open = url => { if (url) location.href = new URL(url, location.href); return window; };
  let list = null;
  const shut = () => { if (list) { list.remove(); list = null; } };
  addEventListener('mousedown', e => {
    const at = e.composedPath()[0];
    if (list && list.contains(at)) return;
    shut();
    const box = at.closest && at.closest('select');
    if (!box || box.multiple || box.size > 1 || box.disabled) return;
    e.preventDefault();
    box.focus();
    const r = box.getBoundingClientRect(), below = innerHeight - r.bottom > 160;
    list = document.createElement('div');
    list.style.cssText = `all:initial;position:fixed;z-index:2147483647;left:${r.left}px;min-width:${r.width}px;` +
      (below ? `top:${r.bottom}px;max-height:${innerHeight - r.bottom - 8}px;`
             : `bottom:${innerHeight - r.top}px;max-height:${r.top - 8}px;`) +
      'overflow:auto;background:#fff;color:#000;border:1px solid #555;font:14px sans-serif';
    for (const o of box.options) {
      const row = document.createElement('div');
      row.textContent = o.label;
      row.style.cssText = 'padding:4px 8px;cursor:pointer;' + (o.selected ? 'background:#316ac5;color:#fff;' : '') +
        (o.disabled ? 'opacity:.5;' : '');
      row.onclick = () => {
        if (o.disabled) return;
        box.value = o.value;
        for (const name of ['input', 'change']) box.dispatchEvent(new Event(name, { bubbles: true }));
        shut();
      };
      list.append(row);
    }
    document.documentElement.append(list);
  }, true);
})()"#;

/// The ears: the tab's own sound is taken from it and played from here, partly as it
/// is, when one sits in front of it, and partly from where the PC is
const LISTEN: &str = r#"(async () => {
  const s = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: {
    suppressLocalAudioPlayback: true, echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
  s.getVideoTracks().forEach(t => t.stop());
  const c = new AudioContext(), from = c.createMediaStreamSource(s);
  const near = c.createGain(), far = c.createGain();
  const place = new PannerNode(c, { panningModel: 'HRTF', rolloffFactor: 0, positionZ: -1 });
  near.gain.value = far.gain.value = 0;
  from.connect(near).connect(c.destination);
  from.connect(far).connect(place).connect(c.destination);
  const to = (p, v) => p.setTargetAtTime(v, c.currentTime, 0.04);
  window.hear = (n, f, x, y, z) => {
    to(near.gain, n); to(far.gain, f);
    to(place.positionX, x); to(place.positionY, y); to(place.positionZ, z);
  };
  const meter = window.meter = c.createAnalyser();
  near.connect(meter); far.connect(meter);
  window.level = () => {
    const b = new Float32Array(2048); meter.getFloatTimeDomainData(b); return Math.max(...b);
  };
  await c.resume();
  return true;
})()"#;

/// What the page under the mouse would have the cursor look like
const CURSOR: &str = r#"(() => {
  let e = document.elementFromPoint(X, Y);
  while (e && e.shadowRoot && e.shadowRoot.elementFromPoint(X, Y) && e.shadowRoot.elementFromPoint(X, Y) !== e)
    e = e.shadowRoot.elementFromPoint(X, Y);
  if (!e) return 'default';
  const c = getComputedStyle(e).cursor;
  if (c !== 'auto') return c;
  if (e.closest('a[href]')) return 'pointer';
  return e.matches('input:not([type=button],[type=submit],[type=checkbox],[type=radio]),textarea') ||
    e.isContentEditable ? 'text' : 'default';
})()"#;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Shape {
    #[default]
    Arrow,
    Hand,
    Text,
}

/// What is known about the page
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Page {
    pub ready: bool,
    pub title: String,
    pub url: String,
    pub loading: bool,
    /// where back and forward lead, as the browser numbers them
    pub back: Option<i64>,
    pub forward: Option<i64>,
    pub cursor: Shape,
    /// why there is no browser
    pub problem: Option<String>,
    /// whether its sound comes through the ears. If it cannot, it is silent
    pub heard: bool,
}

// Which answers matter: the rest of an id is a count
const IGNORED: u64 = 0;
const OF_HISTORY: u64 = 1;
const OF_CURSOR: u64 = 2;
const WAITED_FOR: u64 = 3;
const OF_SELECTION: u64 = 4;
const KINDS: u64 = 5;

#[derive(Default)]
struct Shared {
    page: Mutex<Page>,
    /// the latest picture
    picture: Mutex<Option<RgbaImage>>,
    /// what is selected, after it was asked for
    selection: Mutex<Option<String>>,
    /// where the browser's files are, which tells its processes from others
    profile: Mutex<Option<PathBuf>>,
    out: Mutex<Option<TcpStream>>,
    next: AtomicU64,
    /// the sessions with the page and the ears
    sessions: Mutex<[String; 2]>,
    child: Mutex<Option<Child>>,
    over: AtomicBool,
    /// the page to begin with
    first: Mutex<String>,
    /// whether pictures are wanted
    watched: AtomicBool,
}

impl Shared {
    fn send(&self, kind: u64, session: &str, method: &str, params: Value) -> u64 {
        let id = (self.next.fetch_add(1, Ordering::Relaxed) + 1) * KINDS + kind;
        let mut message = json!({ "id": id, "method": method, "params": params });
        if !session.is_empty() {
            message["sessionId"] = session.into();
        }
        if let Some(out) = self.out.lock().unwrap().as_mut() {
            let _ = out.write_all(&frame(message.to_string().as_bytes()));
        }
        id
    }

    fn to_page(&self, kind: u64, method: &str, params: Value) {
        let session = self.sessions.lock().unwrap()[0].clone();
        if !session.is_empty() {
            self.send(kind, &session, method, params);
        }
    }

    /// Start sending pictures, or stop. Starting twice would end them
    fn watch(&self) {
        self.to_page(IGNORED, "Page.stopScreencast", json!({}));
        if self.watched.load(Ordering::SeqCst) {
            let how = json!({ "format": "jpeg", "quality": 85, "maxWidth": PAGE[0], "maxHeight": PAGE[1] });
            self.to_page(IGNORED, "Page.startScreencast", how);
        }
    }

    /// Close it, politely first
    fn stop(&self) {
        if self.over.swap(true, Ordering::SeqCst) {
            return;
        }
        self.send(IGNORED, "", "Browser.close", json!({}));
        let child = self.child.lock().unwrap().take();
        if let Some(mut child) = child {
            for _ in 0..20 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(profile) = self.profile.lock().unwrap().take() {
            sweep(&profile);
        }
        if let Some(out) = self.out.lock().unwrap().take() {
            let _ = out.shutdown(Shutdown::Both);
        }
    }
}

/// Flatpak's own helpers can stay behind when the browser has closed. They are those
/// that were started with its profile, which nobody else uses
fn sweep(profile: &std::path::Path) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let ours = format!("--user-data-dir={}", profile.display());
    for process in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let id = process.file_name().to_string_lossy().into_owned();
        let line = std::fs::read(process.path().join("cmdline")).unwrap_or_default();
        if id.bytes().all(|b| b.is_ascii_digit()) && line.split(|&b| b == 0).any(|a| a == ours.as_bytes()) {
            let _ = Command::new("kill").arg(id).status();
        }
    }
}

/// A WebSocket's text frame, as a client sends it
fn frame(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0x81];
    match text.len() {
        n @ 0..=125 => out.push(0x80 | n as u8),
        n @ 126..=0xffff => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    // (the mask only matters to proxies in between, and there are none: all zeros)
    out.extend([0; 4]);
    out.extend(text);
    out
}

/// The next whole message that comes in
fn read_message(from: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut head = [0; 2];
        from.read_exact(&mut head)?;
        let length = match head[1] & 127 {
            126 => {
                let mut n = [0; 2];
                from.read_exact(&mut n)?;
                u16::from_be_bytes(n) as u64
            }
            127 => {
                let mut n = [0; 8];
                from.read_exact(&mut n)?;
                u64::from_be_bytes(n)
            }
            n => n as u64,
        };
        if length > 64 << 20 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let start = out.len();
        out.resize(start + length as usize, 0);
        from.read_exact(&mut out[start..])?;
        match head[0] & 15 {
            8 => return Err(std::io::ErrorKind::ConnectionAborted.into()),
            9 | 10 => out.truncate(start),
            _ if head[0] & 128 != 0 => return Ok(out),
            _ => {}
        }
    }
}

/// Every browser that may be here: how to start it, and where its profile can be
fn candidates() -> Vec<(Command, PathBuf)> {
    let mut out = Vec::new();
    let own = crate::settings::path().and_then(|p| Some(p.parent()?.join("browser")));
    let own = own.unwrap_or_else(|| std::env::temp_dir().join("kologang-browser"));
    let mut add = |program: PathBuf| out.push((Command::new(program), own.clone()));
    if let Some(chosen) = std::env::var_os("KOLOGANG_BROWSER").filter(|b| !b.is_empty()) {
        add(chosen.into());
    }
    let folders: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for program in PROGRAMS {
        let name = format!("{program}{}", std::env::consts::EXE_SUFFIX);
        if let Some(found) = folders.iter().map(|f| f.join(&name)).find(|p| p.is_file()) {
            add(found);
        }
    }
    let mut elsewhere: Vec<PathBuf> = ["Google Chrome", "Chromium", "Brave Browser", "Microsoft Edge"]
        .map(|n| format!("/Applications/{n}.app/Contents/MacOS/{n}").into())
        .into();
    for folder in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os) {
        for program in ["Google/Chrome/Application/chrome.exe", "Chromium/Application/chrome.exe"] {
            elsewhere.push(PathBuf::from(&folder).join(program));
        }
        elsewhere.push(PathBuf::from(&folder).join("Microsoft/Edge/Application/msedge.exe"));
    }
    elsewhere.into_iter().filter(|p| p.is_file()).for_each(add);
    // (they may only write in their own folder)
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for id in FLATPAKS {
            let installed =
                [home.join(".local/share/flatpak/app"), "/var/lib/flatpak/app".into()].map(|f| f.join(id));
            if installed.iter().any(|f| f.exists()) {
                let mut command = Command::new("flatpak");
                command.args(["run", "--die-with-parent", id]);
                let data = home.join(".var/app").join(id).join("data");
                let profile = data.join("kologang-browser");
                crate::settings::move_old(&data.join("fnak3-browser"), &profile);
                out.push((command, profile));
            }
        }
    }
    out
}

/// Start one of them, and find out where it listens
fn start(shared: &Shared, title: &str) -> Result<(String, String), String> {
    let found = candidates();
    if found.is_empty() {
        return Err("NO BROWSER FOUND: INSTALL CHROMIUM OR CHROME".into());
    }
    for (command, profile) in found {
        // (a second game here at the same time needs another profile)
        for profile in [profile.clone(), profile.with_extension("2")] {
            if shared.over.load(Ordering::SeqCst) {
                return Err("CLOSED".into());
            }
            let child = Command::new(command.get_program())
                .args(command.get_args())
                .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run"])
                .args(["--no-default-browser-check"])
                .arg(format!("--window-size={},{}", PAGE[0], PAGE[1]))
                .arg(format!("--auto-select-tab-capture-source-by-title={title}"))
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg("about:blank")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn();
            let Ok(mut child) = child else { break };
            let mut said = BufReader::new(child.stderr.take().unwrap());
            *shared.child.lock().unwrap() = Some(child);
            let mut line = Vec::new();
            while said.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let text = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                if let Some((host, path)) =
                    text.split_once("listening on ws://").and_then(|(_, rest)| rest.trim().split_once('/'))
                {
                    let place = (host.to_string(), format!("/{path}"));
                    // (what else it says must be read, or it would wait for ever)
                    thread::spawn(move || std::io::copy(&mut said, &mut std::io::sink()));
                    *shared.profile.lock().unwrap() = Some(profile);
                    return Ok(place);
                }
            }
            if let Some(mut child) = shared.child.lock().unwrap().take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    Err("THE BROWSER DOES NOT START".into())
}

/// The connection while it is being set up, when answers are waited for
struct Talk<'a> {
    shared: &'a Shared,
    from: BufReader<TcpStream>,
    /// what came in meanwhile
    later: VecDeque<Value>,
}

impl Talk<'_> {
    fn next(&mut self) -> Result<Value, String> {
        let message = read_message(&mut self.from).map_err(|_| "THE BROWSER HAS STOPPED")?;
        serde_json::from_slice(&message).map_err(|_| "THE BROWSER TALKS NONSENSE".into())
    }

    fn ask(&mut self, session: &str, method: &str, params: Value) -> Result<Value, String> {
        let id = self.shared.send(WAITED_FOR, session, method, params);
        loop {
            let mut message = self.next()?;
            if message["id"] == id {
                return match message.get("error") {
                    Some(error) => Err(format!("{method}: {}", error["message"])),
                    None => Ok(message["result"].take()),
                };
            }
            self.later.push_back(message);
        }
    }

    /// Something from a script in a page, as if somebody had clicked there
    fn evaluate(&mut self, session: &str, script: &str) -> Result<Value, String> {
        let how =
            json!({ "expression": script, "awaitPromise": true, "returnByValue": true, "userGesture": true });
        let mut answer = self.ask(session, "Runtime.evaluate", how)?;
        if let Some(wrong) = answer.get("exceptionDetails") {
            return Err(wrong["exception"]["description"].as_str().unwrap_or("?").to_string());
        }
        Ok(answer["result"]["value"].take())
    }

    fn new_page(&mut self) -> Result<String, String> {
        let size = json!({ "url": "about:blank", "newWindow": true, "width": PAGE[0], "height": PAGE[1] });
        let target = self.ask("", "Target.createTarget", size)?["targetId"].take();
        let how = json!({ "targetId": target, "flatten": true });
        let session = self.ask("", "Target.attachToTarget", how)?["sessionId"].take();
        let session = session.as_str().ok_or("NO PAGE")?.to_string();
        self.ask(&session, "Page.enable", json!({}))?;
        // (neither is in the background)
        self.ask(&session, "Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))?;
        Ok(session)
    }

    /// Make the window as much larger than the page as its own bars are, one of which
    /// says that the tab is being listened to
    fn fit(&mut self, page: &str) -> Result<(), String> {
        let window = self.ask(page, "Browser.getWindowForTarget", json!({}))?["windowId"].take();
        let mut size = PAGE.map(i64::from);
        for _ in 0..40 {
            let now = self.evaluate(page, "[innerWidth, innerHeight]")?;
            let short = [0, 1].map(|k| PAGE[k] as i64 - now[k].as_i64().unwrap_or(0));
            if short == [0; 2] {
                return Ok(());
            }
            size = [0, 1].map(|k| (size[k] + short[k]).clamp(100, 3000));
            let bounds = json!({ "windowId": window, "bounds": { "width": size[0], "height": size[1] } });
            self.ask("", "Browser.setWindowBounds", bounds)?;
            thread::sleep(Duration::from_millis(50));
        }
        Err("THE PAGE DOES NOT FIT".into())
    }

    /// The page for the sound, listening to the tab with a title
    fn grow_ears(&mut self) -> Result<String, String> {
        let ears = self.new_page()?;
        let only = json!({ "patterns": [{ "urlPattern": format!("{EARS}*") }] });
        self.ask(&ears, "Fetch.enable", only)?;
        let id = self.shared.send(WAITED_FOR, &ears, "Page.navigate", json!({ "url": EARS }));
        // (the page is made up here)
        let (mut answered, mut loaded) = (false, false);
        while !(answered && loaded) {
            let message = self.next()?;
            answered |= message["id"] == id;
            if message["sessionId"] == ears.as_str() && message["method"] == "Page.loadEventFired" {
                loaded = true;
            } else if message["sessionId"] == ears.as_str() && message["method"] == "Fetch.requestPaused" {
                let page = json!({
                    "requestId": message["params"]["requestId"],
                    "responseCode": 200,
                    "responseHeaders": [{ "name": "Content-Type", "value": "text/html" }],
                    "body": BASE64.encode("<title>ears</title>"),
                });
                self.shared.send(IGNORED, &ears, "Fetch.fulfillRequest", page);
            }
        }
        self.evaluate(&ears, LISTEN)?;
        Ok(ears)
    }
}

/// Start it, and then hear it out until it stops
fn run(shared: &Shared) -> Result<(), String> {
    // (nobody can guess the title, so no page can listen to others with it)
    let chance = std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), 0);
    let title = format!("kologang-{chance:x}");
    let (host, path) = start(shared, &title)?;

    let fail = |_| "CANNOT TALK TO THE BROWSER".to_string();
    let mut stream = TcpStream::connect(&host).map_err(fail)?;
    let _ = stream.set_nodelay(true);
    let key = BASE64.encode(chance.to_be_bytes().repeat(2));
    let hello = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(hello.as_bytes()).map_err(fail)?;
    let mut from = BufReader::new(stream.try_clone().map_err(fail)?);
    let mut line = String::new();
    while from.read_line(&mut line).map_err(fail)? > 2 {
        line.clear();
    }
    *shared.out.lock().unwrap() = Some(stream);

    let mut talk = Talk { shared, from, later: VecDeque::new() };
    let page = talk.new_page()?;
    talk.evaluate(&page, &format!("document.title = '{title}'"))?;
    let no_files = json!({ "behavior": "deny" });
    talk.ask("", "Browser.setDownloadBehavior", no_files)?;
    let ears = talk.grow_ears();
    if let Err(why) = &ears {
        bevy::log::warn!("the PC stays silent: {why}");
    }
    let frames = talk.ask(&page, "Page.getFrameTree", json!({}))?;
    let main = frames["frameTree"]["frame"]["id"].as_str().unwrap_or_default().to_string();
    talk.fit(&page)?;
    talk.ask(&page, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": IN_PAGES }))?;
    talk.ask(&page, "Page.bringToFront", json!({}))?;
    {
        let heard = ears.is_ok();
        *shared.sessions.lock().unwrap() = [page.clone(), ears.unwrap_or_default()];
        let mut known = shared.page.lock().unwrap();
        (known.ready, known.heard) = (true, heard);
    }
    let first = shared.first.lock().unwrap().clone();
    shared.send(IGNORED, &page, "Page.navigate", json!({ "url": first }));

    loop {
        let message = match talk.later.pop_front() {
            Some(message) => message,
            None => talk.next()?,
        };
        if let Some(id) = message["id"].as_u64() {
            let mut known = shared.page.lock().unwrap();
            let result = &message["result"];
            match id % KINDS {
                OF_HISTORY => {
                    let at = result["currentIndex"].as_u64().unwrap_or(0) as usize;
                    let Some(entries) = result["entries"].as_array() else { continue };
                    let id = |i: usize| entries.get(i).and_then(|e| e["id"].as_i64());
                    // (before the first page there is an empty one)
                    let empty = |i: usize| entries.get(i).is_some_and(|e| e["url"] == "about:blank");
                    known.back = at.checked_sub(1).filter(|&i| !empty(i)).and_then(id);
                    known.forward = id(at + 1);
                    if let Some(now) = entries.get(at) {
                        known.url = now["url"].as_str().unwrap_or_default().into();
                        known.title = now["title"].as_str().unwrap_or_default().into();
                    }
                }
                OF_CURSOR => {
                    known.cursor = match result["result"]["value"].as_str().unwrap_or_default() {
                        "pointer" | "grab" | "grabbing" => Shape::Hand,
                        "text" | "vertical-text" => Shape::Text,
                        _ => Shape::Arrow,
                    };
                }
                OF_SELECTION => {
                    let text = result["result"]["value"].as_str().filter(|t| !t.is_empty());
                    *shared.selection.lock().unwrap() = text.map(Into::into);
                }
                _ => {}
            }
            continue;
        }
        if message["sessionId"] != page.as_str() {
            continue;
        }
        let params = &message["params"];
        let of_main = params["frameId"] == main.as_str();
        match message["method"].as_str().unwrap_or_default() {
            "Page.screencastFrame" => {
                let ack = json!({ "sessionId": params["sessionId"] });
                shared.send(IGNORED, &page, "Page.screencastFrameAck", ack);
                let data = BASE64.decode(params["data"].as_str().unwrap_or_default());
                if let Some(picture) = data.ok().and_then(|d| image::load_from_memory(&d).ok()) {
                    *shared.picture.lock().unwrap() = Some(picture.to_rgba8());
                }
            }
            "Page.frameStartedLoading" if of_main => shared.page.lock().unwrap().loading = true,
            "Page.frameStoppedLoading" if of_main => {
                shared.page.lock().unwrap().loading = false;
                if shared.watched.load(Ordering::SeqCst) {
                    shared.watch();
                }
                shared.send(OF_HISTORY, &page, "Page.getNavigationHistory", json!({}));
            }
            "Page.frameNavigated" | "Page.navigatedWithinDocument" => {
                // (another site is another process, which has to be told again)
                if params["frame"]["id"] == main.as_str() && shared.watched.load(Ordering::SeqCst) {
                    shared.watch();
                }
                shared.send(OF_HISTORY, &page, "Page.getNavigationHistory", json!({}));
            }
            // (they would stop the page for ever)
            "Page.javascriptDialogOpening" => {
                let accept = params["type"] == "alert" || params["type"] == "beforeunload";
                shared.send(IGNORED, &page, "Page.handleJavaScriptDialog", json!({ "accept": accept }));
            }
            _ => {}
        }
    }
}

pub struct Browser {
    shared: Arc<Shared>,
}

/// What an address bar makes of what is typed: a page, or words to look for
pub fn address_of(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let lower = typed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(typed.to_string());
    }
    let host = lower.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let port =
        lower[host.len()..].strip_prefix(':').is_none_or(|p| p.starts_with(|c: char| c.is_ascii_digit()));
    let dotted = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    if (dotted || host == "localhost") && port && !typed.contains(char::is_whitespace) {
        return Some(format!("https://{typed}"));
    }
    let mut out = SEARCH.to_string();
    for byte in typed.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out += &format!("%{byte:02X}"),
        }
    }
    Some(out)
}

/// Shift, Ctrl and Alt as the protocol has them
pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 8;

impl Browser {
    /// Start it in the background, with a page to begin with
    pub fn open(home: &str) -> Browser {
        let shared = Arc::new(Shared { first: Mutex::new(home.into()), ..Default::default() });
        let ours = shared.clone();
        thread::spawn(move || {
            let why = run(&ours).err();
            ours.stop();
            let mut page = ours.page.lock().unwrap();
            page.ready = false;
            page.problem = why;
        });
        Browser { shared }
    }

    pub fn page(&self) -> Page {
        self.shared.page.lock().unwrap().clone()
    }

    /// The latest picture of the page, once
    pub fn picture(&self) -> Option<RgbaImage> {
        self.shared.picture.lock().unwrap().take()
    }

    /// Have pictures sent, or no more of them
    pub fn watch(&self, on: bool) {
        if self.shared.watched.swap(on, Ordering::SeqCst) != on {
            self.shared.watch();
        }
    }

    pub fn go(&self, address: &str) {
        // (while it starts, this is where it goes then)
        *self.shared.first.lock().unwrap() = address.into();
        self.shared.to_page(IGNORED, "Page.navigate", json!({ "url": address }));
    }

    pub fn back(&self) {
        self.to_entry(self.page().back);
    }

    pub fn forward(&self) {
        self.to_entry(self.page().forward);
    }

    fn to_entry(&self, entry: Option<i64>) {
        if let Some(id) = entry {
            self.shared.to_page(IGNORED, "Page.navigateToHistoryEntry", json!({ "entryId": id }));
        }
    }

    pub fn reload(&self) {
        self.shared.to_page(IGNORED, "Page.reload", json!({}));
    }

    pub fn stop_loading(&self) {
        self.shared.to_page(IGNORED, "Page.stopLoading", json!({}));
    }

    /// The mouse: "kind" is mouseMoved, mousePressed or mouseReleased, and "held" the
    /// buttons that are down (1 left, 2 right)
    pub fn mouse(&self, kind: &str, [x, y]: [f32; 2], button: &str, held: u32, clicks: u32) {
        let how = json!({
            "type": kind, "x": x, "y": y, "button": button, "buttons": held, "clickCount": clicks,
        });
        self.shared.to_page(IGNORED, "Input.dispatchMouseEvent", how);
    }

    pub fn wheel(&self, [x, y]: [f32; 2], across: f32, down: f32) {
        let how = json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": across, "deltaY": down });
        self.shared.to_page(IGNORED, "Input.dispatchMouseEvent", how);
    }

    /// Ask what the cursor looks like there
    pub fn ask_cursor(&self, [x, y]: [f32; 2]) {
        let script = CURSOR.replace('X', &(x as i32).to_string()).replace('Y', &(y as i32).to_string());
        self.shared.to_page(
            OF_CURSOR,
            "Runtime.evaluate",
            json!({ "expression": script, "returnByValue": true }),
        );
    }

    /// Ask what is selected on the page, for "selection" to have a little later
    pub fn ask_selection(&self) {
        let script = "(e => e && typeof e.selectionStart === 'number' && e.type !== 'password' ? e.value.slice(e.selectionStart, e.selectionEnd) : String(getSelection()))(document.activeElement)";
        self.shared.to_page(
            OF_SELECTION,
            "Runtime.evaluate",
            json!({ "expression": script, "returnByValue": true }),
        );
    }

    pub fn selection(&self) -> Option<String> {
        self.shared.selection.lock().unwrap().take()
    }

    /// A key, by its names and number in a browser, and what it types
    pub fn key(&self, down: bool, key: &str, code: &str, number: u32, text: &str, held: u32) {
        let mut how = json!({
            "type": if !down { "keyUp" } else if text.is_empty() { "rawKeyDown" } else { "keyDown" },
            "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": held,
        });
        if down && !text.is_empty() {
            how["text"] = text.into();
        }
        // (without a system under it, it does not know these by itself)
        if down && held & CTRL != 0 {
            let command = match code {
                "KeyA" => Some("selectAll"),
                "KeyC" => Some("copy"),
                "KeyX" => Some("cut"),
                "KeyZ" => Some(if held & SHIFT != 0 { "redo" } else { "undo" }),
                _ => None,
            };
            if let Some(command) = command {
                how["commands"] = json!([command]);
            }
        }
        self.shared.to_page(IGNORED, "Input.dispatchKeyEvent", how);
    }

    /// Put some text in where one types
    pub fn insert(&self, text: &str) {
        self.shared.to_page(IGNORED, "Input.insertText", json!({ "text": text }));
    }

    /// How loud it is right in front of one, and how loud and from which way in the
    /// world
    pub fn hear(&self, near: f32, far: f32, way: [f32; 3]) {
        let ears = self.shared.sessions.lock().unwrap()[1].clone();
        if !ears.is_empty() {
            let [x, y, z] = way;
            let script = format!("hear({near:.4},{far:.4},{x:.3},{y:.3},{z:.3})");
            self.shared.send(IGNORED, &ears, "Runtime.evaluate", json!({ "expression": script }));
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_bar_tells_pages_from_words() {
        let is = |typed: &str, address: &str| assert_eq!(address_of(typed).as_deref(), Some(address));
        is("youtube.com", "https://youtube.com");
        is(" https://example.org/a?b=c ", "https://example.org/a?b=c");
        is("example.org:8080/x", "https://example.org:8080/x");
        is("cats and dogs", "https://duckduckgo.com/?q=cats+and+dogs");
        is("what is 1.5?", "https://duckduckgo.com/?q=what+is+1.5%3F");
        is("żółw", "https://duckduckgo.com/?q=%C5%BC%C3%B3%C5%82w");
        // nothing but the web
        is("file:///etc/passwd", "https://duckduckgo.com/?q=file%3A%2F%2F%2Fetc%2Fpasswd");
        is("javascript:alert(1.5)", "https://duckduckgo.com/?q=javascript%3Aalert%281.5%29");
        assert_eq!(address_of("  "), None);
    }

    #[test]
    fn messages_of_every_length_come_through() {
        for length in [0, 5, 125, 126, 70000] {
            let text = vec![b'x'; length];
            let mut sent = frame(&text);
            // (a server does not mask, and can split a message and ask in between)
            let start = sent.len() - length - 4;
            sent.drain(start..start + 4);
            sent[1] &= 127;
            let mut all = vec![0x01, 2, b'a', b'b', 0x89, 1, b'?'];
            sent[0] = 0x80;
            all.extend(sent);
            let got = read_message(&mut &all[..]).unwrap();
            assert!(got.len() == length + 2 && got.starts_with(b"ab"));
        }
        assert!(read_message(&mut &[0x81, 127, 255, 0, 0, 0, 0, 0, 0, 0][..]).is_err());
    }

    /// Needs a browser, and starts it: cargo test -- --ignored a_real_browser
    #[test]
    #[ignore]
    fn a_real_browser_works() {
        let wait = |what: &str, done: &mut dyn FnMut() -> bool| {
            for _ in 0..120 {
                if done() {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            panic!("never: {what}");
        };
        let page = |body: &str| format!("data:text/html,<title>{}</title>{body}", body.len());
        let first = page("<button style='position:fixed;left:0;top:0;width:200px;height:99px' onclick='const a=new AudioContext(),o=a.createOscillator();o.connect(a.destination);o.start();document.title=`on`'>x</button>");
        let mut seen = 0;
        let browser = Browser::open(HOME);
        // (before it is ready)
        browser.watch(true);
        browser.go(&first);
        wait("ready", &mut || browser.page().ready || browser.page().problem.is_some());
        println!("{:?}", browser.page());
        assert!(browser.page().heard);
        wait("a picture", &mut || browser.picture().is_some_and(|p| p.dimensions() == (PAGE[0], PAGE[1])));
        wait("loaded", &mut || !browser.page().loading && browser.page().url == first);
        // a click, which starts a sound
        browser.ask_cursor([50.0, 50.0]);
        browser.mouse("mousePressed", [50.0, 50.0], "left", 1, 1);
        browser.mouse("mouseReleased", [50.0, 50.0], "left", 0, 1);
        browser.hear(0.0, 0.02, [1.0, 0.0, 0.0]);
        thread::sleep(Duration::from_millis(700));
        let second = page("<input id=i autofocus oninput='document.title=i.value'>");
        browser.go(&second);
        wait("the second", &mut || browser.page().url == second && browser.page().back.is_some());
        let mut new = |what: &str| {
            browser.picture();
            wait(what, &mut || browser.picture().is_some());
            seen += 1;
        };
        new("its picture");
        browser.back();
        wait("back", &mut || browser.page().url == first && browser.page().forward.is_some());
        browser.forward();
        wait("forward", &mut || browser.page().url == second && browser.page().back.is_some());
        new("its picture again");
        // to another site, which is another process
        browser.go("http://127.0.0.1:9/");
        wait("elsewhere", &mut || !browser.page().loading && browser.page().url.contains("127.0.0.1"));
        new("that it is not there");
        browser.watch(false);
        thread::sleep(Duration::from_millis(200));
        browser.picture();
        browser.watch(true);
        new("a picture after looking away");
        assert_eq!(seen, 4);
        let began = std::time::Instant::now();
        drop(browser);
        assert!(began.elapsed() < Duration::from_secs(3));
    }
}
