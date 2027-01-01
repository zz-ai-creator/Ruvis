//! Explicit, per-scene desktop inspection. Only owned messages cross threads.
use super::{inspector::id, *};
use crate::desktop::Wake;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    format,
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

mod depth;
mod patch;
mod provider;
const LIMIT: usize = 180;
const TIMEOUT: Duration = Duration::from_secs(8);

pub(super) struct Live {
    patch: patch::Overrides,
    providers: provider::Providers,
    listener: Option<(TcpListener, String)>,
    closed: Arc<AtomicBool>,
    address: SocketAddr,
    pub(super) active: bool,
    previous_timing: bool,
    events: VecDeque<Value>,
    event_seq: u64,
    timed: bool,
    selected: Option<Handle>,
    follow: bool,
    last: Option<Stats>,
    start: Instant,
    frames: VecDeque<Value>,
    seq: u64,
    images: Option<usize>,
    pub(super) depth: depth::Depth,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        // Wake a worker blocked in accept, without joining it on the UI thread.
        if self.listener.is_none() {
            let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(10));
        }
    }
}

fn write(stream: &mut TcpStream, value: Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(&value)?;
    bytes.push(b'\n');
    stream.write_all(&bytes)
}

fn read(stream: &mut BufReader<TcpStream>) -> io::Result<Value> {
    let mut line = Vec::new();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.get_ref().set_read_timeout(Some(left))?;
        let buf = stream.fill_buf()?;
        if buf.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let n = buf
            .iter()
            .position(|&b| b == b'\n')
            .map_or(buf.len(), |i| i + 1);
        if line.len() + n > 4096 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        line.extend_from_slice(&buf[..n]);
        stream.consume(n);
        if line.last() == Some(&b'\n') {
            break;
        }
    }
    Ok(serde_json::from_slice(&line)?)
}

fn connection(
    socket: TcpStream,
    key: &str,
    wake: &Wake,
    closed: &Arc<AtomicBool>,
) -> io::Result<()> {
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    socket.set_nodelay(true)?;
    let mut stream = BufReader::new(socket);
    let hello = read(&mut stream)?;
    if hello["version"] != 1 || hello["op"] != "hello" || hello["token"].as_str() != Some(key) {
        return write(
            stream.get_mut(),
            json!({"version":1,"error":"unauthorized"}),
        );
    }
    let mut baseline = depth::Baseline::default();
    let mut request = json!({"op":"hello","version":1});
    loop {
        if closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let session = closed.clone();
        let delta = request["op"] == "delta";
        let since = request["since"].as_u64();
        if delta {
            request["op"] = json!("snapshot");
        }
        if !wake.inspect(move |scene| {
            if session.load(Ordering::Acquire) {
                return false;
            }
            let start = Instant::now();
            let (mut reply, redraw) = scene.live_request(&request);
            if delta && reply.get("result").is_some() {
                reply["result"]["snapshotUs"] = json!(start.elapsed().as_micros());
            }
            let pixels = if request["op"] == "pixels"
                && request["version"] == 1
                && scene.capture_allowed()
            {
                scene.live.as_mut().and_then(|l| l.depth.image.take())
            } else {
                None
            };
            let _ = tx.send((reply, pixels));
            redraw
        }) {
            return Ok(());
        }
        let Ok((mut reply, pixels)) = rx.recv_timeout(TIMEOUT) else {
            return Ok(());
        };
        if closed.load(Ordering::Acquire) {
            return Ok(());
        }
        if delta && reply.get("result").is_some() {
            reply["result"] = baseline.diff(reply["result"].take(), since);
        }
        if let Some(image) = pixels {
            reply = json!({"version":1,"result":image.encode()});
        }
        if closed.load(Ordering::Acquire) {
            return Ok(());
        }
        write(stream.get_mut(), reply)?;
        request = read(&mut stream)?;
        if request["op"] == "hello" {
            return Ok(());
        }
    }
}

fn listen(listener: TcpListener, key: String, wake: Wake, closed: Arc<AtomicBool>) {
    for socket in listener.incoming() {
        if closed.load(Ordering::Acquire) {
            break;
        }
        let Ok(socket) = socket else { break };
        let _ = connection(socket, &key, &wake, &closed);
        let session = closed.clone();
        if !wake.inspect(move |s| !session.load(Ordering::Acquire) && s.detach_inspector()) {
            break;
        }
    }
}

impl Scene {
    /// Open a one-use local inspector credential sink without allowing a path.
    /// The launcher supplies a restricted application tag and a random 128-bit nonce.
    pub fn inspector_sink(tag: &str, nonce: &str) -> io::Result<std::fs::File> {
        if tag.is_empty()
            || tag.len() > 32
            || !tag.bytes().all(|c| c.is_ascii_alphanumeric())
            || nonce.len() != 32
            || !nonce.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .write(true)
                .security_qos_flags(0)
                .open(format!(r"\\.\pipe\{tag}-inspector-{nonce}"))
        }
        #[cfg(not(windows))]
        {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    #[cfg(any(feature = "text-input", test))]
    pub(super) fn live_active(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.active)
    }
    pub(super) fn live_event(&mut self, make: impl FnOnce(u64) -> Value) {
        let Some(l) = self.live.as_mut().filter(|l| l.active) else {
            return;
        };
        l.event_seq += 1;
        let mut e = make(l.event_seq);
        e["seq"] = json!(l.event_seq);
        e["us"] = json!(l.start.elapsed().as_micros());
        if l.events.len() == 256 {
            l.events.pop_front();
        }
        l.events.push_back(e);
    }

    /// Bind an ephemeral IPv4 loopback port. Returns a private PORT:TOKEN credential.
    /// Attach before opening a desktop window. One client at a time, after first present.
    pub fn start_inspector(&mut self) -> io::Result<String> {
        if self.live.is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|_| io::Error::other("inspector entropy unavailable"))?;
        use std::fmt::Write as _;
        let mut key = String::new();
        for byte in bytes {
            let _ = std::write!(key, "{byte:02x}");
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?;
        let credential = format!("{}:{key}", address.port());
        self.live = Some(Box::new(Live {
            patch: Default::default(),
            providers: Default::default(),
            listener: Some((listener, key)),
            address,
            closed: Arc::new(AtomicBool::new(false)),
            active: false,
            previous_timing: false,
            events: VecDeque::new(),
            event_seq: 0,
            timed: false,
            selected: None,
            follow: false,
            last: None,
            start: Instant::now(),
            frames: VecDeque::new(),
            seq: 0,
            images: None,
            depth: Default::default(),
        }));
        Ok(credential)
    }

    /// Supply the byte count of an application-owned decoded image cache.
    pub fn set_inspector_images(&mut self, cache: Option<&ImageCache>) {
        if let Some(l) = self.live.as_mut() {
            l.images = cache.map(ImageCache::bytes);
            l.depth.revision += 1;
        }
    }

    /// Revoke this endpoint and invalidate any active outline. Schedule a redraw if true.
    pub fn stop_inspector(&mut self) -> bool {
        let redraw = self.detach_inspector();
        self.live = None;
        redraw
    }

    fn detach_inspector(&mut self) -> bool {
        let Some(l) = self.live.as_mut().filter(|l| l.active) else {
            return false;
        };
        l.active = false;
        l.follow = false;
        l.frames.clear();
        l.depth.disconnect();
        self.render_timing = l.previous_timing;
        l.events.clear();
        self.highlight(None) | self.rollback(true)
    }

    fn highlight(&mut self, next: Option<Handle>) -> bool {
        let Some(l) = self.live.as_mut() else {
            return false;
        };
        if l.selected == next {
            return false;
        }
        let old = std::mem::replace(&mut l.selected, next);
        for h in [old, next].into_iter().flatten() {
            if let Ok(Some(clip)) = self.clip_bounds(h) {
                self.damage.invalidate(clip)
            }
        }
        true
    }

    pub(crate) fn inspect_motion(&mut self, position: Option<[f64; 2]>) -> bool {
        if !self.live.as_ref().is_some_and(|l| l.follow) {
            return false;
        }
        self.highlight(position.and_then(|p| self.raw_hit(p)))
    }

    pub(crate) fn inspect_outline(&self) -> Option<[[i32; 4]; 4]> {
        let h = self.live.as_ref()?.selected?;
        let [x, y, r, b] = self
            .bounds(h)
            .ok()??
            .intersection(self.clip_bounds(h).ok()??)?
            .edges();
        let w = (2. * self.scale).round().max(1.) as i32;
        Some([
            [x, y, r, b.min(y + w)],
            [x, y.max(b - w), r, b],
            [x, y, r.min(x + w), b],
            [x.max(r - w), y, r, b],
        ])
    }

    pub(crate) fn inspect_presented(&mut self, frame: &Stats, wake: &Wake, now: Instant) {
        let Some(l) = self.live.as_mut() else { return };
        if let Some((listener, key)) = l.listener.take() {
            let wake = wake.clone();
            let closed = l.closed.clone();
            if let Err(e) = std::thread::Builder::new()
                .name("ruvis-inspector".into())
                .spawn(move || listen(listener, key, wake, closed))
            {
                std::eprintln!("Inspector unavailable: {e}");
                self.live = None;
                return;
            }
        }
        l.timed = self.render_timing;
        l.last = Some(frame.clone());
        if !l.active {
            return;
        }
        let images = l.images;
        let elapsed = now.saturating_duration_since(l.start).as_micros();
        #[cfg(feature = "vulkan")]
        let gpu = frame.gpu_renderer.as_ref().map(|_| {
            (
                frame.gpu_resident_bytes,
                frame.gpu_atlas_bytes,
                frame.gpu_upload_bytes,
                frame.gpu_readback_bytes,
            )
        });
        #[cfg(not(feature = "vulkan"))]
        let gpu: Option<(usize, usize, usize, usize)> = None;
        let sample = json!({"us":elapsed,"layout":frame.layout_time.as_micros(),"paint":frame.paint_time.as_micros(),
            "present":frame.present_time.map(|d|d.as_micros()),"swap":frame.swap_time.as_micros(),
            "pixelBytes":self.pixel_bytes(),"glyphEntries":self.text_cache_entries().1,"textEntries":self.text_entries(),"imageBytes":images,
            "gpuBytes":gpu.map(|v|v.0),"atlasBytes":gpu.map(|v|v.1),"uploadBytes":gpu.map(|v|v.2),
            "readbackBytes":gpu.map(|v|v.3),"focus":self.focused().map(id),"capture":self.captured().map(id),
            "highlight":self.live.as_ref().and_then(|l|l.selected).map(id)});
        let mut sample = sample;
        self.inspect_depth_sample(frame, &mut sample);
        let l = self.live.as_mut().unwrap();
        l.seq += 1;
        if l.frames.len() == LIMIT {
            l.frames.pop_front();
        }
        l.frames.push_back(sample);
    }

    fn live_request(&mut self, request: &Value) -> (Value, bool) {
        let error = |code: &str| (json!({"version":1,"error":code}), false);
        if request["version"] != 1 {
            return error("version");
        }
        let Some(l) = self.live.as_ref() else {
            return error("closed");
        };
        let mut redraw = false;
        let result = match request["op"].as_str() {
            Some("hello") => {
                let l = self.live.as_mut().unwrap();
                l.active = true;
                l.depth.last_event = l.event_seq;

                l.previous_timing = self.render_timing;

                self.set_render_timing(true);
                json!({"edits":self.live.as_ref().unwrap().patch.enabled,"provider":1,"depth":1,"history":LIMIT,"units":"physical","ops":["snapshot","timeline","pick","highlight","follow","clear","delta","locate","capture","pixels","providers","override","undo","restore"]})
            }
            Some("override" | "undo" | "restore") => return self.patch_request(request),
            Some("providers") => self.inspector_providers(),
            Some("snapshot") => {
                let Some(mut data) = l.last.as_ref().and_then(|stats| self.inspect(stats, None))
                else {
                    return error("pending");
                };
                data["resources"]["imageBytes"] = json!(l.images);
                if !l.timed {
                    data["frame"]["timingNs"] = Value::Null;
                    data["frame"]["collected"] = Value::Null;
                }
                data["liveEvents"] = json!(l.events);
                data["selection"] = json!(l.selected.map(id));
                data["serial"] = json!(l.seq);
                data["diagnostics"] = diagnose(&data);
                self.inspect_enrich(&mut data);
                data
            }
            Some("timeline") => {
                if let Some(since) = request["after"].as_u64() {
                    let frames: Vec<_> = l
                        .frames
                        .iter()
                        .filter(|f| f["serial"].as_u64().is_some_and(|v| v > since))
                        .collect();
                    return (
                        json!({"version":1,"result":{"frames":frames,"eventSerial":l.event_seq,"providerSerial":l.providers.revision,"metadataSerial":l.depth.revision,"serial":l.seq,"nowUs":l.start.elapsed().as_micros()}}),
                        false,
                    );
                }
                json!({"frames":l.frames,"eventSerial":l.event_seq,"providerSerial":l.providers.revision,"metadataSerial":l.depth.revision,"serial":l.seq,"nowUs":l.start.elapsed().as_micros()})
            }
            Some("locate") => self.inspect_locate(request),
            Some("capture") => return self.inspect_arm(request),
            Some("pixels") => {
                return error(if l.depth.pending.is_some() {
                    "pending"
                } else {
                    "noCapture"
                });
            }
            Some("pick") => {
                let coord = |v: &Value| i32::try_from(v.as_i64()?).ok();
                let (Some(x), Some(y)) = (coord(&request["x"]), coord(&request["y"])) else {
                    return error("coordinates");
                };
                if self.dirty.pending() || self.damage.pending().is_some() {
                    return error("pending");
                }
                json!(self.inspect_pick(x, y).map(id))
            }
            Some(op @ ("highlight" | "clear" | "follow")) => {
                let next = if op == "highlight" {
                    let Some(key) = request["node"].as_str() else {
                        return error("node");
                    };
                    let Some(h) = self.list.iter().map(|d| d.node).find(|h| id(*h) == key) else {
                        return error("notDrawn");
                    };
                    Some(h)
                } else {
                    None
                };
                self.live.as_mut().unwrap().follow = op == "follow";
                redraw = self.highlight(next);
                json!(next.map(id))
            }
            _ => return error("operation"),
        };
        (json!({"version":1,"result":result}), redraw)
    }
}

fn diagnose(data: &Value) -> Value {
    let draws: HashMap<_, _> = data["draw"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["id"].as_str().unwrap(), d))
        .collect();
    let mut issues = Vec::new();
    for n in data["nodes"].as_array().unwrap() {
        let key = n["id"].as_str().unwrap();
        let mut flag = |code: &str| issues.push(json!({"node":key,"code":code}));
        if n["visible"] == false {
            flag("hidden");
            continue;
        }
        if n["box"]["size"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x.as_f64() == Some(0.)))
        {
            flag("zeroSize")
        }
        if let Some(d) = draws.get(key) {
            let a = &d["bounds"];
            let c = &d["clip"];
            for i in 0..4 {
                let diff = a[i].as_i64().unwrap() - c[i].as_i64().unwrap();
                if (i < 2 && diff < 0) || (i >= 2 && diff > 0) {
                    flag("clipped");
                    break;
                }
            }
            if let Some(parent) = n["parent"].as_str().and_then(|p| draws.get(p)) {
                let b = &parent["bounds"];
                if (0..4).any(|i| {
                    let diff = a[i].as_i64().unwrap() - b[i].as_i64().unwrap();
                    if i < 2 { diff < 0 } else { diff > 0 }
                }) {
                    flag("overflowCandidate")
                }
            }
        } else if !n["box"].is_null() {
            flag("noDraw")
        }
    }
    Value::Array(issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspection_is_opt_in_bounded_and_independent_of_host_trace() {
        let mut s = Scene::new(80, 40, 1.).unwrap();
        assert!(!s.live_active());
        s.trace(2);
        let h = s.root();
        let _credential = s.start_inspector().unwrap();
        assert!(s.start_inspector().is_err());
        assert!(!s.live_active());
        s.live_request(&json!({"version":1,"op":"hello"}));
        for _ in 0..300 {
            s.record(Event::SetText(h));
        }
        assert_eq!(s.records().count(), 2);
        assert_eq!(s.live.as_ref().unwrap().events.len(), 256);
        assert_eq!(s.live.as_ref().unwrap().events[0]["seq"], 45);
        assert_eq!(
            s.live_request(&json!({"version":2,"op":"pick"})).0["error"],
            "version"
        );
        assert_eq!(
            s.live_request(&json!({"version":1,"op":"pick","x":1.1,"y":0}))
                .0["error"],
            "coordinates"
        );
        assert!(!s.stop_inspector());
        assert_eq!(s.records().count(), 2);
        assert!(!s.render_timing);
    }
}
