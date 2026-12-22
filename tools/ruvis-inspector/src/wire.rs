//! One bounded loopback session per target. No UI calls from the socket worker.
use ruvis::desktop::Wake;
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, String>;
pub struct Client {
    io: BufReader<TcpStream>,
    hello: V,
    tables: [Table; 2],
    since: Option<u64>,
    serial: Option<(u64, u64, u64)>,
    provider: Option<u64>,
    pub report: V,
}
#[derive(Default)]
struct Table {
    rows: HashMap<String, V>,
    order: Vec<String>,
}
impl Table {
    fn apply(&mut self, reset: bool, patch: &V) -> Result<V> {
        if reset {
            *self = Self::default();
        }
        for k in array(&patch["remove"])? {
            self.rows.remove(string(k)?);
        }
        for row in array(&patch["put"])? {
            self.rows
                .insert(string(&row["id"])?.to_owned(), row.clone());
        }
        if let Some(list) = patch.get("order") {
            self.order = array(list)?
                .iter()
                .map(|v| string(v).map(str::to_owned))
                .collect::<Result<_>>()?;
        }
        let rows = self
            .order
            .iter()
            .map(|k| {
                self.rows
                    .get(k)
                    .cloned()
                    .ok_or_else(|| "Missing delta row".into())
            })
            .collect::<Result<_>>()?;
        Ok(V::Array(rows))
    }
}
fn array(v: &V) -> Result<&Vec<V>> {
    v.as_array().ok_or_else(|| "Expected array".into())
}
fn string(v: &V) -> Result<&str> {
    v.as_str().ok_or_else(|| "Expected string".into())
}

impl Client {
    pub fn open(key: &str) -> Result<Self> {
        let (port, token) = key.trim().split_once(':').ok_or("Enter PORT:TOKEN")?;
        let addr = SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            port.parse().map_err(|_| "Invalid port")?,
        ));
        let sock = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .map_err(|_| "Connection refused")?;
        let timeout = Some(Duration::from_secs(8));
        sock.set_read_timeout(timeout)
            .and_then(|_| sock.set_write_timeout(timeout))
            .map_err(|_| "Socket options")?;
        let mut client = Self {
            io: BufReader::new(sock),
            hello: V::Null,
            tables: Default::default(),
            since: None,
            serial: None,
            provider: None,
            report: json!({"providers":{},"frames":[]}),
        };
        client.hello = client.ask(json!({"op":"hello","token":token}))?;
        client.report["edits"] = json!(client.hello["edits"] == true);
        Ok(client)
    }
    pub fn exchange(&mut self, request: &V) -> Result<V> {
        let mut line = serde_json::to_vec(request).map_err(|_| "Invalid command")?;
        line.push(b'\n');
        if line.len() > 4096 {
            return Err("Request too large".into());
        }
        self.io
            .get_mut()
            .write_all(&line)
            .map_err(|_| "Disconnected")?;
        line.clear();
        (&mut self.io)
            .take(128 * 1024 * 1024)
            .read_until(b'\n', &mut line)
            .map_err(|_| "Connection timed out")?;
        if line.last() != Some(&b'\n') {
            return Err("Disconnected or oversized response".into());
        }
        let reply: V = serde_json::from_slice(&line).map_err(|_| "Invalid JSON")?;
        if reply["version"] != 1 {
            return Err("Unsupported protocol".into());
        }
        Ok(reply)
    }
    pub fn ask(&mut self, mut request: V) -> Result<V> {
        request["version"] = json!(1);
        let mut reply = self.exchange(&request)?;
        if let Some(code) = reply["error"].as_str() {
            return Err(code.to_owned());
        }
        Ok(reply["result"].take())
    }
    fn snapshot(&mut self) -> Result<V> {
        if self.hello["depth"] != 1 {
            return self.ask(json!({"op":"snapshot"}));
        }
        let mut d = self.ask(json!({"op":"delta","since":self.since}))?;
        let mut state = d["state"].take();
        if !state.is_object() {
            return Err("Invalid delta".into());
        }
        for (i, k) in ["nodes", "draw"].iter().enumerate() {
            state[*k] = self.tables[i].apply(d["reset"] == true, &d[*k])?;
        }
        self.since = d["revision"].as_u64();
        Ok(state)
    }
    pub fn refresh(&mut self) -> Result<bool> {
        let after = self
            .serial
            .filter(|_| self.hello["depth"] == 1)
            .map(|s| s.0);
        let mut t = self.ask(json!({"op":"timeline","after":after}))?;
        let next = (
            t["serial"].as_u64().unwrap_or(0),
            t["eventSerial"].as_u64().unwrap_or(0),
            t["metadataSerial"].as_u64().unwrap_or(0),
        );
        let revision = t["providerSerial"].as_u64();
        if t["serial"].is_number() && Some(next) == self.serial && self.provider == revision {
            return Ok(false);
        }
        let snap = self.snapshot()?;
        if self.hello["provider"] == 1 && (self.provider != revision || self.serial.is_none()) {
            let mut result = self.ask(json!({"op":"providers"}))?;
            self.provider = result["revision"].as_u64();
            self.report["providers"] = result["providers"].take();
        }
        self.report["snapshot"] = snap;
        let frames = self.report["frames"].as_array_mut().unwrap();
        if after.is_none() || t["serial"].is_null() {
            frames.clear();
        }
        frames.append(t["frames"].as_array_mut().ok_or("Missing frames")?);
        frames.drain(..frames.len().saturating_sub(180));
        self.serial = Some(next);
        Ok(true)
    }
    pub fn dump(mut self) -> Result<V> {
        for _ in 0..100 {
            match self.refresh() {
                Ok(_) => return Ok(self.report),
                Err(e) if e == "pending" => thread::sleep(Duration::from_millis(30)),
                Err(e) => return Err(e),
            }
        }
        Err("Scene pending".into())
    }
}

type Mailbox = Arc<Mutex<Option<Result<Arc<V>>>>>;
pub struct Target {
    pub name: String,
    pub report: Arc<V>,
    pub status: String,
    send: mpsc::Sender<V>,
    inbox: Mailbox,
}
impl Target {
    pub fn offline(name: String, report: V) -> Self {
        Self {
            name,
            report: Arc::new(report),
            status: "Offline".into(),
            send: mpsc::channel().0,
            inbox: Default::default(),
        }
    }
    pub fn start(name: String, key: String, wake: Wake) -> Self {
        let mut target = Self::offline(name, V::Null);
        let (send, rx) = mpsc::channel();
        let inbox = target.inbox.clone();
        target.send = send;
        target.status = "Connecting".into();
        thread::spawn(move || {
            let post = |r| {
                *inbox.lock().unwrap() = Some(r);
                wake.request_redraw()
            };
            let run = || -> Result<()> {
                let mut c = Client::open(&key)?;
                loop {
                    match c.refresh() {
                        Ok(true) => {
                            c.report["flash"] = json!(true);
                            if !post(Ok(Arc::new(c.report.clone()))) {
                                return Ok(());
                            }
                        }
                        Ok(false) => {
                            if c.report["flash"] == true {
                                c.report["flash"] = json!(false);
                                if !post(Ok(Arc::new(c.report.clone()))) {
                                    return Ok(());
                                }
                            }
                        }
                        Err(e) if e == "pending" => {}
                        Err(e) => return Err(e),
                    }
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(command) if command["op"] == "capture" => {
                            let capture = (|| -> Result<V> {
                                c.ask(command)?;
                                for _ in 0..60 {
                                    thread::sleep(Duration::from_millis(35));
                                    match c.ask(json!({"op":"pixels"})) {
                                        Err(e) if e == "pending" => continue,
                                        other => return other,
                                    }
                                }
                                Err("Capture timeout".into())
                            })();
                            match capture {
                                Ok(image) => {
                                    c.report["preview"] = image;
                                    c.report["feedback"] = json!("Captured");
                                }
                                Err(e) => {
                                    c.report["preview"] = V::Null;
                                    c.report["feedback"] = json!(e);
                                }
                            }
                            c.serial = None;
                        }
                        Ok(command) => match c.ask(command) {
                            Ok(v) => {
                                c.report["feedback"] = v
                                    .get("undo")
                                    .map_or(V::Null, |n| json!(format!("Undo depth {n}")));
                                c.serial = None;
                            }
                            Err(e)
                                if matches!(
                                    e.as_str(),
                                    "notDrawn"
                                        | "editDenied"
                                        | "historyFull"
                                        | "node"
                                        | "unsupported"
                                        | "operation"
                                        | "value"
                                ) =>
                            {
                                c.report["feedback"] = json!(e);
                                c.serial = None;
                            }
                            Err(e) => return Err(e),
                        },
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => return Ok(()),
                    }
                }
            };
            if let Err(e) = run() {
                post(Err(e));
            }
        });
        target
    }
    pub fn poll(&mut self) -> bool {
        let Some(reply) = self.inbox.lock().unwrap().take() else {
            return false;
        };
        match reply {
            Ok(report) => {
                self.report = report;
                self.status = "Live".into();
            }
            Err(e) => self.status = e,
        }
        true
    }
    pub fn send(&self, cmd: V) {
        let _ = self.send.send(cmd);
    }
}
