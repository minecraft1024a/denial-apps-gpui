//! Wi-Fi for the wizard, through whichever manager the device runs:
//! NetworkManager when its name is on the system bus (it may drive iwd
//! itself), else iwd directly — the choice Denial's shell and Settings make.
//!
//! This is the subset a first start needs: what is in range, a scan, and
//! joining once with a password, then learning how it went. Settings' Wi-Fi
//! (`denial-apps/apps/settings/src/wifi`) also keeps saved networks,
//! hotspots, metering and addresses; none of that belongs here.
//!
//! The `greeter` user is allowed NetworkManager's and iwd's calls by their
//! own rules on a Denial image, as every greeter is; nothing here asks for
//! a password, because before the first user there is no polkit agent.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_lite::{FutureExt, StreamExt};
use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::MessageStream;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule};

use crate::platform::{JoinFault, Network, Wireless, WirelessState};

/// Joining, and waiting for a scan, give up after this long without an
/// answer; both finish within about half a minute.
pub const LIMIT: Duration = Duration::from_secs(45);

/// After asking NetworkManager for a scan, how long to wait for the
/// access point to show up in the refreshed object tree.
const SCAN_POLL: Duration = Duration::from_millis(200);
const SCAN_POLLS: usize = 15;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_ROOT: &str = "/org/freedesktop/NetworkManager";
const NM_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const NM_WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const NM_ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const NM_CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";

const IWD: &str = "net.connman.iwd";
const IWD_DEVICE: &str = "net.connman.iwd.Device";
const IWD_STATION: &str = "net.connman.iwd.Station";
const IWD_NETWORK: &str = "net.connman.iwd.Network";
const IWD_AGENT_PATH: &str = "/org/denialwm/oobe/agent";

/// NMDeviceState values.
const NM_DISCONNECTED: u32 = 30;
const NM_PREPARE: u32 = 40;
const NM_ACTIVATED: u32 = 100;
const NM_FAILED: u32 = 120;
/// NMDeviceStateReason values that say why joining failed.
const NM_IP_CONFIG_UNAVAILABLE: u32 = 5;
const NM_NO_SECRETS: u32 = 7;
const NM_SUPPLICANT_DISCONNECT: u32 = 8;
const NM_SUPPLICANT_TIMEOUT: u32 = 11;
const NM_SSID_NOT_FOUND: u32 = 53;

type Props = HashMap<String, OwnedValue>;
type Interfaces = HashMap<String, Props>;
type Objects = BTreeMap<String, Interfaces>;

/// The iwd agent's one answer, shared with the join that set it.
type Pending = Arc<Mutex<Option<String>>>;

/// Which manager answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    NetworkManager,
    Iwd,
}

impl Manager {
    /// The manager's name, as Settings shows it.
    pub fn label(self) -> &'static str {
        match self {
            Manager::NetworkManager => "NetworkManager",
            Manager::Iwd => "iwd",
        }
    }
}

/// Everything read at one moment, by either manager.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The manager's object for the Wi-Fi device; empty without one.
    pub device: String,
    pub enabled: bool,
    /// The network joined, by name.
    pub connected: Option<String>,
    /// A connected wired interface's name.
    pub wired: Option<String>,
    /// In range, strongest first.
    pub networks: Vec<Network>,
}

impl From<Snapshot> for WirelessState {
    fn from(snapshot: Snapshot) -> Self {
        Self {
            available: !snapshot.device.is_empty(),
            scanning: false,
            connected: snapshot.connected,
            wired: snapshot.wired,
            networks: snapshot.networks,
        }
    }
}

/// The two managers behind one [`Wireless`].
#[derive(Clone)]
pub struct Wifi {
    bus: Connection,
    nm: Option<Nm>,
    iwd: Option<Iwd>,
}

impl Wifi {
    /// Opens the system bus and takes whichever manager is there. Neither
    /// being there is not an error: the step says Wi-Fi is unavailable.
    pub async fn open() -> zbus::Result<Self> {
        let bus = Connection::system().await?;
        let nm = if owned(&bus, NM).await? {
            Some(Nm { bus: bus.clone() })
        } else {
            None
        };
        let iwd = if nm.is_none() && owned(&bus, IWD).await? {
            match Iwd::new(bus.clone()).await {
                Ok(iwd) => Some(iwd),
                Err(error) => {
                    log::warn!("oobe: iwd: {error}");
                    None
                }
            }
        } else {
            None
        };
        Ok(Self { bus, nm, iwd })
    }

    /// Which manager is in use, for the step's label.
    pub fn manager(&self) -> Option<Manager> {
        if self.nm.is_some() {
            Some(Manager::NetworkManager)
        } else if self.iwd.is_some() {
            Some(Manager::Iwd)
        } else {
            None
        }
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let mut snapshot = match (&self.nm, &self.iwd) {
            (Some(nm), _) => nm.read().await?,
            (None, Some(iwd)) => iwd.read().await?,
            _ => Snapshot::default(),
        };
        if snapshot.wired.is_none() {
            snapshot.wired = crate::platform::ethernet::wired();
        }
        Ok(snapshot)
    }

    /// A future that finishes when the manager says the scan is done, set
    /// up before the scan is asked for so the answer is not missed.
    /// A future that finishes when iwd says its scan is done, set up before
    /// the scan is asked for so the answer is not missed. NetworkManager
    /// does not need this: its `RequestScan` answers when the scan is over.
    async fn scan_done(
        &self,
        device: &str,
    ) -> Result<impl Future<Output = Result<(), String>>, String> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(IWD)
            .map_err(|error| error.to_string())?
            .path(device)
            .map_err(|error| error.to_string())?
            .interface(IWD_STATION)
            .map_err(|error| error.to_string())?
            .member("Scanning")
            .map_err(|error| error.to_string())?
            .build();
        let bus = self.bus.clone();
        Ok(async move {
            let mut stream = MessageStream::for_match_rule(rule, &bus, Some(64))
                .await
                .map_err(|error| error.to_string())?;
            futures_lite::future::race(
                async {
                    loop {
                        let Some(Ok(message)) = stream.next().await else {
                            return Err("iwd stopped".to_owned());
                        };
                        // Scanning carries the new value; false means the
                        // scan is over.
                        match message.body().deserialize::<bool>() {
                            Ok(true) => continue,
                            _ => return Ok(()),
                        }
                    }
                },
                async {
                    async_io::Timer::after(LIMIT).await;
                    Err("the scan did not finish".to_owned())
                },
            )
            .await
        })
    }

    async fn ask_scan(&self, device: &str) -> zbus::Result<()> {
        if let Some(nm) = &self.nm {
            return nm.request_scan(device).await;
        }
        if let Some(iwd) = &self.iwd {
            return iwd.call(device, IWD_STATION, "Scan", &()).await;
        }
        Ok(())
    }
}

impl Wireless for Wifi {
    fn state(&self) -> futures_lite::future::Boxed<WirelessState> {
        let this = self.clone();
        Box::pin(async move {
            let snapshot = this.read().await.unwrap_or_default();
            WirelessState::from(snapshot)
        })
    }

    fn scan(&self) -> futures_lite::future::Boxed<Result<WirelessState, String>> {
        let this = self.clone();
        Box::pin(async move {
            let before = this.read().await.map_err(|error| error.to_string())?;
            if before.device.is_empty() {
                return Ok(WirelessState::from(before));
            }
            let done = if this.nm.is_none() {
                Some(this.scan_done(&before.device).await?)
            } else {
                None
            };
            this.ask_scan(&before.device)
                .await
                .map_err(|error| error.to_string())?;
            if let Some(done) = done {
                done.await?;
            }
            let after = this.read().await.map_err(|error| error.to_string())?;
            Ok(WirelessState::from(after))
        })
    }

    fn join(
        &self,
        network: Network,
        password: Option<String>,
    ) -> futures_lite::future::Boxed<Result<(), JoinFault>> {
        let this = self.clone();
        Box::pin(async move {
            let snapshot = this.read().await.map_err(failed)?;
            if snapshot.device.is_empty() {
                return Err(JoinFault::Other(
                    "Wi-Fi is not available on this device".into(),
                ));
            }
            if let Some(nm) = &this.nm {
                return nm.join(&snapshot.device, &network, password).await;
            }
            if let Some(iwd) = &this.iwd {
                return iwd.join(&snapshot.device, &network, password).await;
            }
            Err(JoinFault::Other(
                "Wi-Fi is not available on this device".into(),
            ))
        })
    }
}

/// Whether `service` has a owner on the bus.
async fn owned(bus: &Connection, service: &str) -> zbus::Result<bool> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let name = service.try_into().map_err(zbus::Error::from)?;
    dbus.name_has_owner(name).await.map_err(zbus::Error::from)
}

/// Every object `service` manages, read with `GetManagedObjects` at `root`.
async fn objects(bus: &Connection, service: &str, root: &str) -> zbus::Result<Objects> {
    let reply = bus
        .call_method(
            Some(service),
            root,
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?;
    let objects: HashMap<OwnedObjectPath, Interfaces> = reply.body().deserialize()?;
    Ok(objects
        .into_iter()
        .map(|(path, interfaces)| (path.to_string(), interfaces))
        .collect())
}

/// One call, with the reply read as `R`.
async fn call<B, R>(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: Serialize + DynamicType,
    R: DeserializeOwned + zbus::zvariant::Type,
{
    let reply = bus
        .call_method(Some(service), path, Some(interface), method, body)
        .await?;
    reply.body().deserialize()
}

/// Property `name` as `T`, if it is there and is one.
fn get<T>(props: Option<&Props>, name: &str) -> Option<T>
where
    T: TryFrom<Value<'static>>,
{
    let value = props?.get(name)?.try_clone().ok()?;
    T::try_from(Value::from(value)).ok()
}

/// A D-Bus failure as a sentence, naming a refusal as such.
fn failed(error: zbus::Error) -> JoinFault {
    match error {
        zbus::Error::MethodError(name, ..) if name.ends_with("PermissionDenied") => {
            JoinFault::Other("Not allowed to change Wi-Fi".into())
        }
        _ => JoinFault::Other("Wi-Fi could not be reached".into()),
    }
}

/// Why a NetworkManager join ended at `state` for `reason`.
fn nm_failure(reason: u32, secured: bool) -> JoinFault {
    match reason {
        NM_NO_SECRETS | NM_SUPPLICANT_DISCONNECT if secured => JoinFault::WrongPassword,
        NM_SUPPLICANT_TIMEOUT => JoinFault::Other("The network did not answer".into()),
        NM_IP_CONFIG_UNAVAILABLE => JoinFault::Other("The network gave no address".into()),
        NM_SSID_NOT_FOUND => JoinFault::NotInRange,
        _ => JoinFault::Other("Could not connect".into()),
    }
}

/// NetworkManager's part.
#[derive(Clone)]
pub struct Nm {
    bus: Connection,
}

impl Nm {
    async fn call<B, R>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: DeserializeOwned + zbus::zvariant::Type,
    {
        call(&self.bus, NM, path, interface, method, body).await
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let objects = objects(&self.bus, NM, "/org/freedesktop").await?;
        let manager = objects.get(NM_ROOT).and_then(|object| object.get(NM));
        let Some((device_path, interfaces)) = objects
            .iter()
            .find(|(_, interfaces)| interfaces.contains_key(NM_WIRELESS))
        else {
            return Ok(Snapshot::default());
        };
        let device = interfaces.get(NM_DEVICE);
        let wireless = interfaces.get(NM_WIRELESS);
        let mut snapshot = Snapshot {
            device: device_path.clone(),
            enabled: get::<bool>(manager, "WirelessEnabled").unwrap_or(false),
            ..Default::default()
        };
        if !snapshot.enabled {
            return Ok(snapshot);
        }
        snapshot.networks = sorted_unique(
            objects
                .iter()
                .filter_map(|(path, interfaces)| {
                    access_point(path, interfaces.get(NM_ACCESS_POINT)?)
                })
                .collect(),
        );
        if get::<u32>(device, "State") == Some(NM_ACTIVATED) {
            snapshot.connected = get::<OwnedObjectPath>(wireless, "ActiveAccessPoint")
                .filter(|path| path.as_str() != "/")
                .and_then(|active| objects.get(active.as_str()).cloned())
                .and_then(|interfaces| interfaces.get(NM_ACCESS_POINT).cloned())
                .and_then(|point| get::<Vec<u8>>(Some(&point), "Ssid"))
                .map(|ssid| String::from_utf8_lossy(&ssid).into_owned());
        }
        Ok(snapshot)
    }

    async fn join(
        &self,
        device: &str,
        network: &Network,
        password: Option<String>,
    ) -> Result<(), JoinFault> {
        let device =
            ObjectPath::try_from(device).map_err(|_| JoinFault::Other("Wi-Fi device".into()))?;
        let mut retried = false;
        loop {
            // Resolve the access point again for every attempt: the path
            // cached from the scan can be gone by the time the password is
            // typed, and NetworkManager rejects an access point that is not
            // in its current scan list.
            let point = self
                .resolve_access_point(device.as_str(), &network.ssid, retried)
                .await?;
            let point = ObjectPath::try_from(point.as_str()).map_err(|_| JoinFault::NotInRange)?;
            let states = self.states(device.as_str()).await.map_err(failed)?;
            let options: HashMap<&str, Value> = HashMap::from([("persist", Value::from("disk"))]);
            let added: Result<
                (
                    OwnedObjectPath,
                    OwnedObjectPath,
                    HashMap<String, OwnedValue>,
                ),
                zbus::Error,
            > = self
                .call(
                    NM_ROOT,
                    NM,
                    "AddAndActivateConnection2",
                    &(
                        connection_settings(network, password.clone()),
                        device.clone(),
                        point,
                        options,
                    ),
                )
                .await;
            let (connection, _, _) = match added {
                Ok(added) => added,
                Err(error) if not_in_scan_list(&error) => {
                    if retried {
                        return Err(JoinFault::NotInRange);
                    }
                    retried = true;
                    // The access point list moved between resolving and
                    // activating; the next turn scans again and resolves it
                    // once more.
                    continue;
                }
                Err(error) => return Err(failed(error)),
            };
            let joined = nm_outcome(states, network.secured).await;
            if joined.is_err() {
                // A connection that did not join is deleted again, so a wrong
                // password is never kept on disk.
                let _: zbus::Result<()> = self
                    .call(connection.as_str(), NM_CONNECTION, "Delete", &())
                    .await;
            }
            return joined;
        }
    }

    /// The current object path of the strongest access point for `ssid`.
    /// With `refresh`, or when it is not in the current objects, asks for a
    /// scan and waits briefly for the refreshed list.
    async fn resolve_access_point(
        &self,
        device: &str,
        ssid: &[u8],
        refresh: bool,
    ) -> Result<String, JoinFault> {
        if !refresh && let Some(path) = self.current_access_point(ssid).await? {
            return Ok(path);
        }
        self.request_scan(device).await.map_err(failed)?;
        for poll in 0..SCAN_POLLS {
            if let Some(path) = self.current_access_point(ssid).await? {
                return Ok(path);
            }
            if poll + 1 < SCAN_POLLS {
                async_io::Timer::after(SCAN_POLL).await;
            }
        }
        Err(JoinFault::NotInRange)
    }

    async fn current_access_point(&self, ssid: &[u8]) -> Result<Option<String>, JoinFault> {
        let objects = objects(&self.bus, NM, "/org/freedesktop")
            .await
            .map_err(failed)?;
        Ok(find_access_point(&objects, ssid))
    }

    async fn request_scan(&self, device: &str) -> zbus::Result<()> {
        let options: HashMap<&str, Value> = HashMap::new();
        self.call(device, NM_WIRELESS, "RequestScan", &(options,))
            .await
    }

    /// The device's state changes from now on.
    async fn states(&self, device: &str) -> zbus::Result<MessageStream> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(NM)?
            .path(device)?
            .interface(NM_DEVICE)?
            .member("StateChanged")?
            .build();
        MessageStream::for_match_rule(rule, &self.bus, Some(64)).await
    }
}

/// The manager's object for an access point, as a network in range. Hidden
/// networks with an empty SSID are left out.
fn access_point(path: &str, point: &Props) -> Option<Network> {
    let ssid = get::<Vec<u8>>(Some(point), "Ssid")?;
    let name = String::from_utf8_lossy(&ssid).into_owned();
    if !usable_name(&name) {
        return None;
    }
    let keys = get::<u32>(Some(point), "WpaFlags").unwrap_or(0)
        | get::<u32>(Some(point), "RsnFlags").unwrap_or(0);
    Some(Network {
        name,
        ssid,
        secured: keys != 0,
        strength: get::<u8>(Some(point), "Strength").unwrap_or(0),
        path: Some(path.to_owned()),
    })
}

/// Whether an SSID has a visible name rather than being hidden or blank.
fn usable_name(name: &str) -> bool {
    !name
        .trim_matches(|c: char| c.is_whitespace() || c.is_control())
        .is_empty()
}

/// Networks strongest first, with one entry per SSID: NetworkManager has an
/// access point object per BSSID, so the same network can appear several
/// times. The strongest access point is kept.
fn sorted_unique(mut networks: Vec<Network>) -> Vec<Network> {
    networks.sort_by_key(|network| std::cmp::Reverse(network.strength));
    let mut seen = HashSet::new();
    networks
        .into_iter()
        .filter(|network| seen.insert(network.ssid.clone()))
        .collect()
}

/// The strongest current access point whose SSID is `ssid`.
fn find_access_point(objects: &Objects, ssid: &[u8]) -> Option<String> {
    objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let point = interfaces.get(NM_ACCESS_POINT)?;
            if get::<Vec<u8>>(Some(point), "Ssid").as_deref() != Some(ssid) {
                return None;
            }
            Some((get::<u8>(Some(point), "Strength").unwrap_or(0), path))
        })
        .max_by_key(|(strength, _)| *strength)
        .map(|(_, path)| path.clone())
}

/// Whether NetworkManager refused an access point because it was no longer
/// in its scan list.
fn not_in_scan_list(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::MethodError(_, detail, _) => {
            detail.as_deref().is_some_and(scan_list_fault) || scan_list_fault(&error.to_string())
        }
        _ => scan_list_fault(&error.to_string()),
    }
}

fn scan_list_fault(text: &str) -> bool {
    text.contains("not in the scan list")
}

/// The settings of a new connection to `network`.
fn connection_settings(
    network: &Network,
    password: Option<String>,
) -> HashMap<&'static str, HashMap<&'static str, Value<'static>>> {
    let mut settings = HashMap::from([
        (
            "connection",
            HashMap::from([
                ("id", Value::from(network.name.clone())),
                ("type", Value::from("802-11-wireless")),
            ]),
        ),
        (
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(network.ssid.clone())),
                ("mode", Value::from("infrastructure")),
            ]),
        ),
    ]);
    if network.secured {
        let mut section = HashMap::from([("key-mgmt", Value::from("wpa-psk"))]);
        if let Some(password) = password {
            section.insert("psk", Value::from(password));
        }
        settings.insert("802-11-wireless-security", section);
    }
    settings
}

/// Waits for NetworkManager to say how the join went.
async fn nm_outcome(mut states: MessageStream, secured: bool) -> Result<(), JoinFault> {
    async {
        let mut started = false;
        while let Some(Ok(message)) = states.next().await {
            let Ok((new, _, why)) = message.body().deserialize::<(u32, u32, u32)>() else {
                continue;
            };
            started |= (NM_PREPARE..=NM_ACTIVATED).contains(&new);
            match new {
                NM_ACTIVATED => return Ok(()),
                NM_FAILED => return Err(nm_failure(why, secured)),
                NM_DISCONNECTED if started => return Err(nm_failure(why, secured)),
                _ => {}
            }
        }
        Err(JoinFault::Other("NetworkManager stopped".into()))
    }
    .or(async {
        async_io::Timer::after(LIMIT).await;
        Err(JoinFault::Other("The network did not answer".into()))
    })
    .await
}

/// iwd's part, with the agent that answers its one question.
#[derive(Clone)]
pub struct Iwd {
    bus: Connection,
    password: Pending,
}

impl Iwd {
    /// Serves the agent on the bus and registers it with iwd.
    async fn new(bus: Connection) -> zbus::Result<Self> {
        let password: Pending = Arc::new(Mutex::new(None));
        bus.object_server()
            .at(
                IWD_AGENT_PATH,
                Agent {
                    password: password.clone(),
                },
            )
            .await?;
        let iwd = Self { bus, password };
        let agent = OwnedObjectPath::try_from(IWD_AGENT_PATH)?;
        let _: () = iwd
            .call(
                "/net/connman/iwd",
                "net.connman.iwd.AgentManager",
                "RegisterAgent",
                &(agent,),
            )
            .await?;
        Ok(iwd)
    }

    async fn call<B, R>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: DeserializeOwned + zbus::zvariant::Type,
    {
        call(&self.bus, IWD, path, interface, method, body).await
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let objects = objects(&self.bus, IWD, "/").await?;
        let Some((device_path, interfaces)) = objects.iter().find(|(_, interfaces)| {
            get::<String>(interfaces.get(IWD_DEVICE), "Mode").as_deref() == Some("station")
        }) else {
            return Ok(Snapshot::default());
        };
        let device = interfaces.get(IWD_DEVICE);
        let station = interfaces.get(IWD_STATION);
        let mut snapshot = Snapshot {
            device: device_path.clone(),
            enabled: get::<bool>(device, "Powered").unwrap_or(false),
            ..Default::default()
        };
        if !snapshot.enabled || station.is_none() {
            return Ok(snapshot);
        }
        // Strongest first: iwd's order already is, signal in hundredths of
        // a dBm.
        let ordered: Vec<(OwnedObjectPath, i16)> = self
            .call(device_path, IWD_STATION, "GetOrderedNetworks", &())
            .await
            .unwrap_or_default();
        snapshot.networks = sorted_unique(
            ordered
                .iter()
                .filter_map(|(path, signal)| {
                    let props = objects.get(path.as_str())?.get(IWD_NETWORK)?;
                    let name = get::<String>(Some(props), "Name")?;
                    if !usable_name(&name) {
                        return None;
                    }
                    Some(Network {
                        name: name.clone(),
                        ssid: name.into_bytes(),
                        secured: matches!(
                            get::<String>(Some(props), "Type").as_deref(),
                            Some("psk" | "wep" | "8021x" | "sae")
                        ),
                        strength: strength(*signal),
                        path: Some(path.to_string()),
                    })
                })
                .collect(),
        );
        snapshot.connected = match get::<String>(station, "State").as_deref() {
            Some("connected") => snapshot
                .networks
                .iter()
                .find(|network| {
                    get::<bool>(
                        objects
                            .get(network.path.as_deref().unwrap_or_default())
                            .and_then(|interfaces| interfaces.get(IWD_NETWORK)),
                        "Connected",
                    )
                    .unwrap_or(false)
                })
                .map(|network| network.name.clone()),
            _ => None,
        };
        Ok(snapshot)
    }

    async fn join(
        &self,
        _device: &str,
        network: &Network,
        password: Option<String>,
    ) -> Result<(), JoinFault> {
        let path = network.path.clone().ok_or(JoinFault::NotInRange)?;
        // iwd asks the agent for the password during Connect; it takes a new
        // one only for a network it does not know, which is the case here.
        *self.password.lock().unwrap() = password;
        let joined = self.call::<_, ()>(&path, IWD_NETWORK, "Connect", &()).await;
        // Take back a password iwd never asked for.
        self.password.lock().unwrap().take();
        match joined {
            Ok(()) => Ok(()),
            Err(zbus::Error::MethodError(name, Some(why), _))
                if name.ends_with("Failed")
                    && why.contains("net.connman.iwd.Agent.Error.Canceled") =>
            {
                Err(JoinFault::WrongPassword)
            }
            Err(zbus::Error::MethodError(_, Some(why), _))
                if why.contains("Agent.Error.Canceled") =>
            {
                Err(JoinFault::WrongPassword)
            }
            Err(error) => Err(failed(error)),
        }
    }
}

/// iwd's signal, in hundredths of a dBm, as a percentage.
fn strength(signal: i16) -> u8 {
    ((i32::from(signal) / 100 + 100) * 2).clamp(0, 100) as u8
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "net.connman.iwd.Agent.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Canceled(String),
}

/// `net.connman.iwd.Agent`: answers `RequestPassphrase` with the password
/// the user typed, and refuses the enterprise questions, which a first
/// start does not take on.
#[zbus::interface(name = "net.connman.iwd.Agent")]
impl Agent {
    fn release(&self) {}

    fn request_passphrase(&self, _network: OwnedObjectPath) -> Result<String, AgentError> {
        self.password
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| AgentError::Canceled("No password was typed".into()))
    }

    fn request_private_key_passphrase(
        &self,
        _network: OwnedObjectPath,
    ) -> Result<String, AgentError> {
        Err(AgentError::Canceled(
            "Enterprise networks are not supported".into(),
        ))
    }

    fn request_user_name_and_password(
        &self,
        _network: OwnedObjectPath,
    ) -> Result<(String, String), AgentError> {
        Err(AgentError::Canceled(
            "Enterprise networks are not supported".into(),
        ))
    }

    fn request_user_password(
        &self,
        _network: OwnedObjectPath,
        _user: String,
    ) -> Result<String, AgentError> {
        Err(AgentError::Canceled(
            "Enterprise networks are not supported".into(),
        ))
    }

    fn cancel(&self, _reason: String) {
        self.password.lock().unwrap().take();
    }
}

struct Agent {
    password: Pending,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(secured: bool) -> Network {
        Network {
            name: "Cafe".into(),
            ssid: b"Cafe".to_vec(),
            secured,
            strength: 70,
            path: Some("/org/freedesktop/NetworkManager/AccessPoint/1".into()),
        }
    }

    #[test]
    fn a_snapshot_becomes_the_state() {
        let snapshot = Snapshot {
            device: "/dev".into(),
            enabled: true,
            connected: Some("Cafe".into()),
            wired: Some("enp5s0".into()),
            networks: vec![network(true)],
        };
        let state = WirelessState::from(snapshot.clone());
        assert!(state.available);
        assert_eq!(state.connected.as_deref(), Some("Cafe"));
        assert_eq!(state.wired.as_deref(), Some("enp5s0"));
        assert_eq!(state.networks, snapshot.networks);
        assert!(!WirelessState::from(Snapshot::default()).available);
    }

    fn owned_bytes(value: &[u8]) -> OwnedValue {
        OwnedValue::try_from(Value::from(value.to_vec())).unwrap()
    }

    fn access_point_props(ssid: &[u8], strength: u8) -> Props {
        HashMap::from([
            ("Ssid".to_owned(), owned_bytes(ssid)),
            (
                "Strength".to_owned(),
                OwnedValue::try_from(Value::U8(strength)).unwrap(),
            ),
        ])
    }

    #[test]
    fn duplicate_ssids_keep_the_strongest_and_hidden_networks_are_left_out() {
        let mut weak = network(true);
        weak.strength = 30;
        weak.path = Some("/org/freedesktop/NetworkManager/AccessPoint/1".into());
        let mut strong = network(true);
        strong.strength = 80;
        strong.path = Some("/org/freedesktop/NetworkManager/AccessPoint/2".into());
        let home = Network {
            name: "Home".into(),
            ssid: b"Home".to_vec(),
            secured: false,
            strength: 60,
            path: Some("/org/freedesktop/NetworkManager/AccessPoint/3".into()),
        };
        let networks = sorted_unique(vec![weak, home.clone(), strong.clone()]);
        assert_eq!(networks, vec![strong, home]);

        let hidden = access_point_props(b"", 90);
        assert!(access_point("/ap/hidden", &hidden).is_none());
        let blank = access_point_props(b"\0\0\0", 90);
        assert!(access_point("/ap/blank", &blank).is_none());
        let named = access_point_props(b"Cafe", 70);
        assert_eq!(
            access_point("/ap/cafe", &named).map(|network| network.name),
            Some("Cafe".into())
        );
    }

    #[test]
    fn the_current_access_point_is_resolved_by_ssid() {
        let objects: Objects = BTreeMap::from([
            (
                "/ap/old".into(),
                HashMap::from([(NM_ACCESS_POINT.to_owned(), access_point_props(b"Cafe", 40))]),
            ),
            (
                "/ap/new".into(),
                HashMap::from([(NM_ACCESS_POINT.to_owned(), access_point_props(b"Cafe", 80))]),
            ),
            (
                "/ap/home".into(),
                HashMap::from([(NM_ACCESS_POINT.to_owned(), access_point_props(b"Home", 95))]),
            ),
        ]);
        assert_eq!(
            find_access_point(&objects, b"Cafe").as_deref(),
            Some("/ap/new")
        );
        assert_eq!(find_access_point(&objects, b"Missing"), None);
    }

    #[test]
    fn a_stale_access_point_error_is_recognised() {
        assert!(scan_list_fault(
            "The access point /org/freedesktop/NetworkManager/AccessPoint/74 was not in the scan list."
        ));
        assert!(!scan_list_fault("No secrets were provided"));
    }

    #[test]
    fn networkmanager_reasons_name_the_fault() {
        assert_eq!(nm_failure(NM_NO_SECRETS, true), JoinFault::WrongPassword);
        assert_eq!(
            nm_failure(NM_SUPPLICANT_DISCONNECT, true),
            JoinFault::WrongPassword
        );
        // An open network has no password to get wrong.
        assert_eq!(
            nm_failure(NM_NO_SECRETS, false),
            JoinFault::Other("Could not connect".into())
        );
        assert_eq!(nm_failure(NM_SSID_NOT_FOUND, true), JoinFault::NotInRange);
        assert_eq!(
            nm_failure(NM_SUPPLICANT_TIMEOUT, true),
            JoinFault::Other("The network did not answer".into())
        );
        assert_eq!(
            nm_failure(NM_IP_CONFIG_UNAVAILABLE, true),
            JoinFault::Other("The network gave no address".into())
        );
        assert_eq!(
            nm_failure(99, true),
            JoinFault::Other("Could not connect".into())
        );
    }

    #[test]
    fn connection_settings_carry_the_password_only_when_secured() {
        let open = connection_settings(&network(false), Some("no".into()));
        assert!(!open.contains_key("802-11-wireless-security"));
        let secured = connection_settings(&network(true), Some("hunter2".into()));
        let security = &secured["802-11-wireless-security"];
        assert_eq!(security["psk"], Value::from("hunter2"));
        assert_eq!(security["key-mgmt"], Value::from("wpa-psk"));
        assert_eq!(secured["connection"]["id"], Value::from("Cafe"));
        assert_eq!(
            secured["802-11-wireless"]["ssid"],
            Value::from(b"Cafe".to_vec())
        );
    }

    #[test]
    fn iwd_signal_is_a_percentage() {
        assert_eq!(strength(-10_000), 0);
        assert_eq!(strength(-7_500), 50);
        assert_eq!(strength(-4_000), 100);
        assert_eq!(strength(0), 100);
        assert_eq!(strength(-20_000), 0);
    }

    #[test]
    fn a_refusal_is_named() {
        let message = zbus::Message::signal("/", "org.denialwm.Test", "Signal")
            .unwrap()
            .build(&())
            .unwrap();
        let error = zbus::Error::MethodError(
            "org.freedesktop.NetworkManager.PermissionDenied"
                .try_into()
                .unwrap(),
            Some("no".into()),
            message.clone(),
        );
        assert_eq!(
            failed(error),
            JoinFault::Other("Not allowed to change Wi-Fi".into())
        );
        let error = zbus::Error::MethodError(
            "org.freedesktop.DBus.Error.ServiceUnknown"
                .try_into()
                .unwrap(),
            None,
            message,
        );
        assert_eq!(
            failed(error),
            JoinFault::Other("Wi-Fi could not be reached".into())
        );
    }
}
