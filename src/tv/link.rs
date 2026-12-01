//! The link to a TV: the one place a request can leave the program. Every request passes the guard (a fixed deny list per
//! brand, the brand's own list in `data/tv.toml`, and a default of "no" for anything that list does not name), then goes to
//! a transport. This build has the dry-run transport only in reach: it opens no socket and answers from a model of a TV,
//! and `Live` (below) is built but nothing in the program makes one yet.
//!
//! Secrets (the LG client key, the Sony pre-shared key, the Samsung access token) never appear in a printed or logged
//! request: `Body::describe` hides them, and they live in their own access file (`Access`).

use super::{
    brands::{self, Vars},
    config::{Brand, Config},
};
use crate::changes::{Refusal, Value};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// What goes to a TV.
#[derive(Debug, Clone)]
pub enum Body {
    /// LG's public socket: `ssap://<uri>`.
    Ssap { uri: String, payload: Json },
    /// LG's internal services, reached only by the settings service's own target (see `Link::send`).
    Luna { target: String, params: Json },
    /// Sony's REST: `POST /sony/<service>`.
    Rest {
        service: String,
        method: String,
        version: String,
        params: Json,
    },
    /// Samsung's JSON-RPC.
    Rpc { method: String, params: Json },
    /// The program's own app, or a key, over ADB.
    Adb { args: Vec<String> },
    /// A remote key (only those of `[keys] allowed`).
    Key { name: String },
}

impl Body {
    /// The request as text for a person or a log: secrets are hidden.
    pub fn describe(&self) -> String {
        redact(&self.raw())
    }

    fn raw(&self) -> String {
        match self {
            Body::Ssap { uri, payload } => format!("ssap://{uri} {payload}"),
            Body::Luna { target, params } => format!("luna://{target} {params}"),
            Body::Rest {
                service,
                method,
                version,
                params,
            } => format!("POST /sony/{service} {method} v{version} {params}"),
            Body::Rpc { method, params } => format!("rpc {method} {params}"),
            Body::Adb { args } => format!("adb {}", args.join(" ")),
            Body::Key { name } => format!("key {name}"),
        }
    }
}

const SECRET_KEYS: [&str; 6] = [
    "client-key",
    "AccessToken",
    "X-Auth-PSK",
    "psk",
    "pin",
    "token",
];

/// Hide the value after any secret's name in text that looks like JSON.
pub fn redact(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    loop {
        let hit = SECRET_KEYS
            .iter()
            .filter_map(|k| {
                let pat = format!("\"{k}\":\"");
                rest.find(&pat).map(|i| i + pat.len())
            })
            .min();
        let Some(from) = hit else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..from]);
        match rest[from..].find('"') {
            Some(len) => {
                out.push_str("hidden");
                rest = &rest[from + len..];
            }
            None => {
                out.push_str(&rest[from..]);
                return out;
            }
        }
    }
}

/// What a request is for. The real transport ignores it; the dry-run TV uses it to answer.
#[derive(Debug, Clone)]
pub enum Intent {
    Read { key: String },
    Write { key: String, value: Value },
    Context(String),
    Info(String),
    Other,
}

pub struct Wire<'a> {
    pub body: &'a Body,
    pub intent: &'a Intent,
}

pub trait Transport {
    /// Send one request and return the TV's answer: for LG the `payload`, for the others the whole reply.
    fn send(&mut self, w: &Wire) -> Result<Json>;
    fn is_live(&self) -> bool {
        false
    }
}

// ---- the guard --------------------------------------------------------------------------------------------------

/// What is never sent to a brand's TV, whatever any data file says (the data file can only add to it). Matched against
/// the whole request in lower case.
pub fn fixed_deny(brand: &str) -> &'static [&'static str] {
    match brand {
        // Service menu, white-balance of the service menu, TPC/GSR, hotel mode, installation menu, IP control, the
        // service flag, config writes, factory reset, reboot and power off.
        "lg" => &[
            "pqcontroller",
            "oledepl",
            "temporalpeak",
            "globalstress",
            "svcmenu",
            "svcmenuflag",
            "servicemenu",
            "setconfigs",
            "devicereset",
            "reboot",
            "hotel",
            "ipcontrol",
            "installation",
            "factory",
            "turnoff",
        ],
        // The factory key, a DDC full reset, power and reboot.
        "samsung" => &[
            "key_factory",
            "factory",
            "fullreset",
            "ddcreset",
            "reset",
            "reboot",
            "poweroff",
        ],
        // ADB settings writes and package grants and removals other than the program's own, a wipe, power.
        "sony" => &[
            "pm grant",
            "pm uninstall",
            "pm clear",
            "pm install",
            "settings put",
            "wipe",
            "factory",
            "reset",
            "reboot",
            "setpowerstatus",
            "uninstallapp",
            "installapp",
        ],
        _ => &["factory", "reset", "reboot"],
    }
}

/// Every request a brand's data names, so a request that is not one of them is refused by default.
fn allowed_set(b: &Brand) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut add = |c: &super::config::Call, key: &str| {
        let v = Vars {
            key: key.to_string(),
            ..Vars::default()
        };
        match c.call.as_str() {
            "ssap" => {
                if let Some(u) = &c.uri {
                    set.insert(format!("ssap:{u}"));
                }
            }
            "rest" => {
                set.insert(format!(
                    "rest:{}/{}",
                    c.service.clone().unwrap_or_default(),
                    c.method.clone().unwrap_or_default()
                ));
            }
            "rpc" => {
                set.insert(format!(
                    "rpc:{}",
                    brands::render(c.method.as_deref().unwrap_or(""), &v, false)
                ));
            }
            _ => {}
        }
    };
    for i in &b.info {
        add(&i.call, "");
    }
    for c in &b.context {
        add(&c.read, "");
    }
    for s in &b.setting {
        for write in [false, true] {
            if let Some(c) = b.call_of(s, write) {
                add(c, &s.key);
            }
        }
    }
    set
}

pub struct Guard {
    brand_id: String,
    brand: Brand,
    keys: BTreeMap<String, String>,
    key_names: Vec<String>,
    allowed: BTreeSet<String>,
}

impl Guard {
    pub fn new(brand_id: &str, cfg: &Config) -> Result<Guard> {
        let brand = cfg
            .brand
            .get(brand_id)
            .with_context(|| format!("no brand {brand_id} in tv.toml"))?
            .clone();
        let keys = match brand_id {
            "sony" => cfg.keys.sony.clone(),
            "samsung" => cfg.keys.samsung.clone(),
            _ => BTreeMap::new(),
        };
        Ok(Guard {
            brand_id: brand_id.to_string(),
            allowed: allowed_set(&brand),
            brand,
            keys,
            key_names: cfg.keys.allowed.clone(),
        })
    }

    pub fn check(&self, body: &Body) -> Result<(), Refusal> {
        let text = body.raw().to_lowercase();
        for t in fixed_deny(&self.brand_id)
            .iter()
            .copied()
            .chain(self.brand.gate.deny.iter().map(String::as_str))
        {
            if text.contains(&t.to_lowercase()) {
                return Err(Refusal(format!(
                    "a request naming {t} is never sent to a {}",
                    self.brand.name
                )));
            }
        }
        let no = |why: &str| Err(Refusal(why.to_string()));
        match body {
            Body::Ssap { uri, payload } => {
                if uri.ends_with("system.notifications/createAlert")
                    || uri.ends_with("system.notifications/closeAlert")
                {
                    return no("the TV's alert calls are reached only by the settings route");
                }
                if !self.allowed.contains(&format!("ssap:{uri}")) {
                    return no(&format!("{uri} is not a request this program makes"));
                }
                if self.brand.gate.calibration_uri.as_deref() == Some(uri.as_str()) {
                    let cmd = payload.get("command").and_then(Json::as_str).unwrap_or("");
                    if !self
                        .brand
                        .gate
                        .calibration_allow_prefix
                        .iter()
                        .any(|p| cmd.starts_with(p.as_str()))
                    {
                        return no(
                            "only the pattern generator may be sent to the calibration endpoint",
                        );
                    }
                }
                Ok(())
            }
            Body::Luna { target, params } => {
                if !self.brand.gate.luna_targets.iter().any(|t| t == target) {
                    return no(&format!("{target} is not a service this program may reach"));
                }
                let cat = params
                    .get("category")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .split('$')
                    .next()
                    .unwrap_or("")
                    .to_string();
                if !self.brand.gate.luna_categories.contains(&cat) {
                    return no(&format!(
                        "the {cat} settings group is not one this program may change"
                    ));
                }
                Ok(())
            }
            Body::Rest {
                service, method, ..
            } => {
                if self.allowed.contains(&format!("rest:{service}/{method}")) {
                    Ok(())
                } else {
                    no(&format!(
                        "{service}/{method} is not a request this program makes"
                    ))
                }
            }
            Body::Rpc { method, .. } => {
                if self.allowed.contains(&format!("rpc:{method}")) {
                    Ok(())
                } else {
                    no(&format!("{method} is not a request this program makes"))
                }
            }
            Body::Key { name } => {
                if self.key_names.iter().any(|k| k == name) {
                    Ok(())
                } else {
                    no(&format!("{name} is not a key this program may press"))
                }
            }
            Body::Adb { args } => self.adb_ok(args),
        }
    }

    fn adb_ok(&self, args: &[String]) -> Result<(), Refusal> {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(app) = &self.brand.app else {
            return Err(Refusal("this brand has no app to put on the TV".into()));
        };
        let ok = match a.as_slice() {
            ["connect" | "disconnect", ..] => true,
            ["install", "-r", apk] => app.apk.as_deref().is_some_and(|x| apk.ends_with(x)),
            ["uninstall", pkg] => *pkg == app.package,
            ["shell", "am", "start", "-n", act] => app.activity.as_deref() == Some(*act),
            ["shell", "am", "force-stop", pkg] => *pkg == app.package,
            ["shell", "input", "keyevent", k] => self.keys.values().any(|v| v == k),
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(Refusal(
                "that is not one of the few ADB commands this program sends".into(),
            ))
        }
    }
}

// ---- the link -----------------------------------------------------------------------------------------------------

pub struct Link {
    guard: Guard,
    brand: Brand,
    transport: Box<dyn Transport>,
    /// Every request that was sent (or, on the dry run, would be), secrets hidden.
    pub sent: Vec<String>,
}

impl Link {
    pub fn new(brand_id: &str, cfg: &Config, transport: Box<dyn Transport>) -> Result<Link> {
        let guard = Guard::new(brand_id, cfg)?;
        Ok(Link {
            brand: guard.brand.clone(),
            guard,
            transport,
            sent: Vec::new(),
        })
    }

    pub fn dry(brand_id: &str, cfg: &Config) -> Result<Link> {
        let brand = cfg
            .brand
            .get(brand_id)
            .with_context(|| format!("no brand {brand_id}"))?
            .clone();
        Link::new(brand_id, cfg, Box::new(DryRun::new(brand)))
    }

    pub fn is_live(&self) -> bool {
        self.transport.is_live()
    }

    fn raw(&mut self, body: &Body, intent: &Intent) -> Result<Json> {
        self.sent.push(body.describe());
        self.transport.send(&Wire { body, intent })
    }

    /// Check a request and send it.
    pub fn send(&mut self, body: Body, intent: Intent) -> Result<Json> {
        self.guard.check(&body)?;
        match &body {
            // LG's internal services go through an alert's button, which the alert calls on close. The alert's own two
            // calls are built here, never accepted from outside.
            Body::Luna { target, params } => {
                let lunauri = format!("luna://{target}");
                let created = self.raw(
                    &Body::Ssap {
                        uri: "system.notifications/createAlert".into(),
                        payload: json!({
                            "message": " ",
                            "buttons": [{"label": "", "onClick": lunauri, "params": params}],
                            "onclose": {"uri": lunauri, "params": params},
                            "onfail": {"uri": lunauri, "params": params},
                        }),
                    },
                    &intent,
                )?;
                let id = created
                    .get("alertId")
                    .cloned()
                    .context("the TV gave no alert to close")?;
                self.raw(
                    &Body::Ssap {
                        uri: "system.notifications/closeAlert".into(),
                        payload: json!({"alertId": id}),
                    },
                    &Intent::Other,
                )
            }
            Body::Key { name } => {
                let key = match self.guard.brand_id.as_str() {
                    "sony" => Body::Adb {
                        args: vec![
                            "shell".into(),
                            "input".into(),
                            "keyevent".into(),
                            self.guard
                                .keys
                                .get(name)
                                .cloned()
                                .context("no such key for this brand")?,
                        ],
                    },
                    "samsung" => Body::Rpc {
                        method: "remoteKeyControl".into(),
                        params: json!({"remoteKey": self.guard.keys.get(name).cloned().context("no such key for this brand")?}),
                    },
                    _ => bail!("this brand has no key route"),
                };
                self.raw(&key, &intent)
            }
            _ => self.raw(&body, &intent),
        }
    }

    pub fn brand(&self) -> &Brand {
        &self.brand
    }
}

// ---- the dry-run TV -------------------------------------------------------------------------------------------------

/// A model of a TV: it keeps settings in memory, answers in the shape the real brand does, and sends nothing anywhere.
pub struct DryRun {
    brand: Brand,
    state: BTreeMap<String, Value>,
    /// Settings whose writes this TV ignores (to try the engine's stop-and-offer-put-back).
    pub ignore_writes: BTreeSet<String>,
    pub input: String,
}

impl DryRun {
    pub fn new(brand: Brand) -> DryRun {
        let mut state = BTreeMap::new();
        for s in &brand.setting {
            if s.shadow {
                continue;
            }
            let v = match s.kind.as_str() {
                "num" => {
                    let (lo, hi) = (s.min.unwrap_or(0), s.max.unwrap_or(100));
                    brands::num_value(s, (lo + hi) / 2)
                }
                // A model TV set up like a showroom: the last choice of each list (the strongest processing).
                "enum" => Value::Text(s.values.last().cloned().unwrap_or_default()),
                "switch" => Value::Switch(false),
                _ => Value::Text("[]".into()),
            };
            state.insert(s.id.clone(), v);
        }
        DryRun {
            brand,
            state,
            ignore_writes: BTreeSet::new(),
            input: "hdmi1".into(),
        }
    }

    pub fn set(&mut self, id: &str, v: Value) {
        self.state.insert(id.to_string(), v);
    }

    fn reply(&self, call_pick: Option<&str>, value: Json, ssap: bool) -> Json {
        let body = match call_pick {
            Some(p) => brands::nest(p, value),
            None => json!({}),
        };
        if ssap {
            let mut b = body;
            if let Some(o) = b.as_object_mut() {
                o.insert("returnValue".into(), Json::Bool(true));
            }
            b
        } else {
            body
        }
    }
}

impl Transport for DryRun {
    fn send(&mut self, w: &Wire) -> Result<Json> {
        let ssap = matches!(w.body, Body::Ssap { .. });
        let ok = |s: &DryRun| s.reply(None, Json::Null, ssap);
        match w.intent {
            Intent::Read { key } => {
                let id = key.split_once(':').map_or(key.as_str(), |x| x.1);
                let s = self
                    .brand
                    .setting(id)
                    .with_context(|| format!("the dry-run TV has no {id}"))?;
                let call = self.brand.call_of(s, false).context("nothing to read")?;
                let v = self.state.get(id).cloned().unwrap_or(Value::None);
                Ok(self.reply(call.pick.as_deref(), brands::json_from(s, &v), ssap))
            }
            Intent::Write { key, value } => {
                let id = key.split_once(':').map_or(key.as_str(), |x| x.1);
                if !self.ignore_writes.contains(id) {
                    self.state.insert(id.to_string(), value.clone());
                }
                if let Body::Ssap { uri, .. } = w.body
                    && uri.ends_with("createAlert")
                {
                    return Ok(json!({"returnValue": true, "alertId": "dry-run"}));
                }
                Ok(ok(self))
            }
            Intent::Context(name) => {
                let c = self
                    .brand
                    .context
                    .iter()
                    .find(|c| &c.id == name)
                    .with_context(|| format!("no context {name}"))?;
                let text = if name == "input" {
                    format!(
                        "{}{}",
                        c.read.strip_prefix.clone().unwrap_or_default(),
                        self.input
                    )
                } else {
                    self.state
                        .iter()
                        .find(|(k, _)| k.ends_with("pictureMode"))
                        .map(|(_, v)| brands::text_of(v))
                        .unwrap_or_default()
                };
                Ok(self.reply(c.read.pick.as_deref(), Json::String(text), ssap))
            }
            Intent::Info(id) => Ok(self.reply(
                Some("info"),
                json!({"id": id, "model": "DRY-RUN TV", "firmware": "0.0", "dryRun": true}),
                ssap,
            )),
            Intent::Other => {
                if let Body::Ssap { uri, .. } = w.body
                    && uri.ends_with("createAlert")
                {
                    return Ok(json!({"returnValue": true, "alertId": "dry-run"}));
                }
                Ok(ok(self))
            }
        }
    }
}

// ---- secrets ---------------------------------------------------------------------------------------------------------

/// What a TV session needs to get in again: the certificate's fingerprint (pinned on first use) and the brand's key,
/// token or pre-shared key. Kept apart from every log, backup and report. Closing marks it closed and blanks the secrets;
/// the file stays.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Access {
    pub ip: String,
    pub pin: Option<String>,
    pub client_key: Option<String>,
    pub token: Option<String>,
    pub psk: Option<String>,
    pub closed_at: Option<String>,
}

impl Access {
    pub fn load(path: &Path) -> Access {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot save {}", path.display()))
    }

    pub fn close(&mut self) {
        self.client_key = None;
        self.token = None;
        self.psk = None;
        self.closed_at = Some(crate::changes::now_text());
    }
}

// ---- the real transport (built, not used by this build) ------------------------------------------------------------

/// A live connection to one TV. Nothing in the program makes one yet: it is here so the real path exists next to the
/// dry run, written from the sources in `data/tv.toml` and never run.
pub struct Live {
    pub brand_id: String,
    pub brand: Brand,
    pub access: Access,
    lg: Option<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>>,
    next_id: u64,
}

fn tls() -> Result<native_tls::TlsConnector> {
    // The TV's certificate is its own; trust is by the pinned fingerprint instead (`pin_check`).
    native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .context("cannot start the system's TLS")
}

/// Open the TLS connection that will carry the traffic and check the certificate it shows against the pin, before a
/// single byte is sent on it. The check is on this very stream: a second connection checked on the side would prove
/// nothing about the one the requests go over.
pub fn pinned_stream(
    ip: &str,
    port: u16,
    access: &mut Access,
) -> Result<native_tls::TlsStream<std::net::TcpStream>> {
    let tcp = std::net::TcpStream::connect((ip, port))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
    let s = tls()?
        .connect(ip, tcp)
        .map_err(|e| anyhow::anyhow!("TLS handshake failed: {e}"))?;
    pin_check(&s, access)?;
    Ok(s)
}

/// The SHA-256 of the certificate the TV shows on this stream, compared with the one stored; stored when there is none
/// (first use).
fn pin_check(s: &native_tls::TlsStream<std::net::TcpStream>, access: &mut Access) -> Result<()> {
    use sha2::{Digest, Sha256};
    let der = s
        .peer_certificate()?
        .context("the TV showed no certificate")?
        .to_der()?;
    let fp: String = Sha256::digest(&der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    match &access.pin {
        None => {
            access.pin = Some(fp);
            Ok(())
        }
        Some(p) if *p == fp => Ok(()),
        Some(_) => bail!("the TV's certificate is not the one that was trusted the first time"),
    }
}

impl Live {
    pub fn new(brand_id: &str, cfg: &Config, access: Access) -> Result<Live> {
        let brand = cfg
            .brand
            .get(brand_id)
            .with_context(|| format!("no brand {brand_id}"))?
            .clone();
        Ok(Live {
            brand_id: brand_id.to_string(),
            brand,
            access,
            lg: None,
            next_id: 0,
        })
    }

    fn lg_socket(
        &mut self,
    ) -> Result<&mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>>
    {
        if self.lg.is_none() {
            let secure = self.brand.port_tls.is_some();
            let port = if secure {
                self.brand.port_tls.unwrap_or(3001)
            } else {
                self.brand.port_plain.unwrap_or(3000)
            };
            let url = format!(
                "{}://{}:{port}",
                if secure { "wss" } else { "ws" },
                self.access.ip
            );
            // Secure: the TLS stream is opened and pinned first, and the web socket is then spoken over that same
            // stream, so the certificate that was checked is the one that carries the traffic.
            let stream = if secure {
                let ip = self.access.ip.clone();
                tungstenite::stream::MaybeTlsStream::NativeTls(pinned_stream(
                    &ip,
                    port,
                    &mut self.access,
                )?)
            } else {
                let tcp = std::net::TcpStream::connect((self.access.ip.as_str(), port))?;
                tcp.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
                tungstenite::stream::MaybeTlsStream::Plain(tcp)
            };
            let (mut ws, _) = tungstenite::client(url.as_str(), stream)
                .map_err(|e| anyhow::anyhow!("cannot open the TV's socket: {e}"))?;
            // Register with the manifest of bscpylgtv; the first time the TV asks the person to accept on screen.
            let manifest_path = crate::paths::data_dir().join(
                self.brand
                    .manifest
                    .clone()
                    .context("the LG manifest is not named in tv.toml")?,
            );
            let manifest: Json = serde_json::from_str(&std::fs::read_to_string(manifest_path)?)?;
            let reg = json!({"type": "register", "id": "register_0", "payload": {
                "client-key": self.access.client_key, "forcePairing": false, "manifest": manifest,
                "pairingType": self.brand.pairing.clone().unwrap_or_else(|| "PROMPT".into())}});
            ws.send(tungstenite::Message::text(reg.to_string()))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            loop {
                let m = ws.read().map_err(|e| anyhow::anyhow!("{e}"))?;
                let tungstenite::Message::Text(t) = m else {
                    continue;
                };
                let j: Json = serde_json::from_str(t.as_str())?;
                if j.get("type").and_then(Json::as_str) == Some("registered") {
                    self.access.client_key = j
                        .pointer("/payload/client-key")
                        .and_then(Json::as_str)
                        .map(str::to_string);
                    break;
                }
            }
            self.lg = Some(ws);
        }
        self.lg.as_mut().context("no socket")
    }

    fn http(
        &mut self,
        tls_on: bool,
        port: u16,
        path: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<Json> {
        use std::io::{Read, Write};
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: {}\r\n",
            self.access.ip,
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        let mut raw = Vec::new();
        if tls_on {
            let ip = self.access.ip.clone();
            let mut s = pinned_stream(&ip, port, &mut self.access)?;
            s.write_all(req.as_bytes())?;
            s.read_to_end(&mut raw)?;
        } else {
            let mut s = std::net::TcpStream::connect((self.access.ip.as_str(), port))?;
            s.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
            s.write_all(req.as_bytes())?;
            s.read_to_end(&mut raw)?;
        }
        let text = String::from_utf8_lossy(&raw);
        let body = text.split_once("\r\n\r\n").map_or("", |x| x.1);
        serde_json::from_str(body.trim()).with_context(|| {
            format!(
                "the TV's answer is not JSON: {}",
                body.chars().take(80).collect::<String>()
            )
        })
    }
}

impl Transport for Live {
    fn is_live(&self) -> bool {
        true
    }

    fn send(&mut self, w: &Wire) -> Result<Json> {
        self.next_id += 1;
        let id = self.next_id;
        match w.body {
            Body::Ssap { uri, payload } => {
                let ws = self.lg_socket()?;
                let req = json!({"id": format!("req_{id}"), "type": "request", "uri": format!("ssap://{uri}"), "payload": payload});
                ws.send(tungstenite::Message::text(req.to_string()))
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                loop {
                    let m = ws.read().map_err(|e| anyhow::anyhow!("{e}"))?;
                    let tungstenite::Message::Text(t) = m else {
                        continue;
                    };
                    let j: Json = serde_json::from_str(t.as_str())?;
                    if j.get("id").and_then(Json::as_str) == Some(&format!("req_{id}")) {
                        let p = j.get("payload").cloned().unwrap_or(Json::Null);
                        if p.get("returnValue") == Some(&Json::Bool(false)) {
                            bail!(
                                "the TV refused: {}",
                                p.get("errorText")
                                    .and_then(Json::as_str)
                                    .unwrap_or("no reason given")
                            );
                        }
                        return Ok(p);
                    }
                }
            }
            Body::Rest {
                service,
                method,
                version,
                params,
            } => {
                let base = self.brand.base.clone().unwrap_or_else(|| "/sony/".into());
                let hdr = self
                    .access
                    .psk
                    .clone()
                    .map(|k| {
                        vec![(
                            self.brand
                                .header_psk
                                .clone()
                                .unwrap_or_else(|| "X-Auth-PSK".into()),
                            k,
                        )]
                    })
                    .unwrap_or_default();
                let body =
                    json!({"method": method, "id": id, "params": params, "version": version});
                let r = self.http(
                    false,
                    self.brand.port_plain.unwrap_or(80),
                    &format!("{base}{service}"),
                    &hdr,
                    &body.to_string(),
                )?;
                if let Some(e) = r.get("error") {
                    bail!("the TV answered with an error: {e}");
                }
                Ok(r)
            }
            Body::Rpc { method, params } => {
                let mut p = params.clone();
                if let (Some(o), Some(t)) = (p.as_object_mut(), &self.access.token) {
                    o.insert("AccessToken".into(), Json::String(t.clone()));
                }
                let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p});
                let r = self.http(
                    true,
                    self.brand.port_tls.unwrap_or(1516),
                    "/",
                    &[],
                    &body.to_string(),
                )?;
                if let Some(e) = r.get("error") {
                    bail!("the TV answered with an error: {e}");
                }
                Ok(r)
            }
            Body::Adb { args } => {
                let target = format!("{}:{}", self.access.ip, self.brand.adb_port.unwrap_or(5555));
                let mut a: Vec<String> = Vec::new();
                if args.first().map(String::as_str) != Some("connect")
                    && args.first().map(String::as_str) != Some("disconnect")
                {
                    a.extend(["-s".to_string(), target.clone()]);
                } else {
                    a.push(args[0].clone());
                    a.push(target);
                    let out = std::process::Command::new("adb")
                        .args(&a)
                        .output()
                        .context("adb is not installed")?;
                    return Ok(json!({"output": String::from_utf8_lossy(&out.stdout)}));
                }
                a.extend(args.iter().cloned());
                let out = std::process::Command::new("adb")
                    .args(&a)
                    .output()
                    .context("adb is not installed")?;
                if !out.status.success() {
                    bail!("adb: {}", String::from_utf8_lossy(&out.stderr).trim());
                }
                Ok(json!({"output": String::from_utf8_lossy(&out.stdout)}))
            }
            Body::Luna { .. } | Body::Key { .. } => {
                bail!("built into other requests before they are sent")
            }
        }
    }
}
