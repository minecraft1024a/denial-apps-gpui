//! Wired connections, read from `/sys/class/net` so the wizard can show a
//! connected Ethernet link even when no Wi-Fi manager is present (or when
//! the device has no Wi-Fi hardware at all).
//!
//! Only physical Ethernet interfaces with carrier up count: loopback,
//! wireless devices, virtual interfaces (bridges, tunnels, containers), and
//! USB gadget links (the device side of a USB connection, such as `usb0`)
//! are left out. Reading sysfs needs no privileges and changes nothing.

use std::path::Path;

/// The name of a connected wired interface, if there is one.
pub fn wired() -> Option<String> {
    wired_in(Path::new("/sys/class/net"))
}

/// [`wired`] against a given sysfs `net` directory, for tests.
pub fn wired_in(root: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names.into_iter().find(|name| is_wired(root, name))
}

fn is_wired(root: &Path, name: &str) -> bool {
    if name == "lo" {
        return false;
    }
    let dir = root.join(name);
    // A physical device has a `device` link; wireless devices have a
    // `wireless` directory. This leaves out docker0, tun0, bridges, etc.
    if dir.join("wireless").exists() || !dir.join("device").exists() {
        return false;
    }
    // A USB gadget interface (usb0) has a device link too, but it is the
    // device side of a USB connection, not a wired network port.
    if is_gadget(&dir) {
        return false;
    }
    // ARPHRD_ETHER.
    if read(&dir.join("type")).as_deref() != Some("1") {
        return false;
    }
    if !matches!(
        read(&dir.join("operstate")).as_deref(),
        Some("up" | "unknown")
    ) {
        return false;
    }
    match read(&dir.join("carrier")) {
        Some(carrier) => carrier == "1",
        None => true,
    }
}

/// Whether the interface is a USB gadget link rather than a network port.
fn is_gadget(dir: &Path) -> bool {
    let uevent = read(&dir.join("uevent")).unwrap_or_default();
    let device_uevent = read(&dir.join("device").join("uevent")).unwrap_or_default();
    if has_gadget_devtype(&uevent) || has_gadget_devtype(&device_uevent) {
        return true;
    }
    std::fs::read_link(dir.join("device"))
        .ok()
        .is_some_and(|target| {
            target.components().any(|component| {
                component
                    .as_os_str()
                    .to_string_lossy()
                    .starts_with("gadget")
            })
        })
}

fn has_gadget_devtype(uevent: &str) -> bool {
    uevent.lines().any(|line| line.trim() == "DEVTYPE=gadget")
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Net(PathBuf);

    impl Net {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "denial-oobe-ethernet-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn interface(
            &self,
            name: &str,
            wireless: bool,
            physical: bool,
            kind: &str,
            state: &str,
            carrier: Option<&str>,
        ) {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            if wireless {
                std::fs::create_dir_all(dir.join("wireless")).unwrap();
            }
            if physical {
                std::fs::create_dir_all(dir.join("device")).unwrap();
            }
            std::fs::write(dir.join("type"), kind).unwrap();
            std::fs::write(dir.join("operstate"), state).unwrap();
            if let Some(carrier) = carrier {
                std::fs::write(dir.join("carrier"), carrier).unwrap();
            }
        }

        fn uevent(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name).join("uevent"), text).unwrap();
        }

        fn gadget_device_link(&self, name: &str, target: &str) {
            let device = self.0.join(name).join("device");
            let _ = std::fs::remove_dir_all(&device);
            let _ = std::fs::remove_file(&device);
            std::os::unix::fs::symlink(target, device).unwrap();
        }
    }

    impl Drop for Net {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_connected_physical_ethernet_interface_is_found() {
        let net = Net::new();
        net.interface("lo", false, false, "772", "unknown", Some("1"));
        net.interface("wlan0", true, true, "1", "up", Some("1"));
        net.interface("docker0", false, false, "1", "up", Some("1"));
        net.interface("eth0", false, true, "1", "down", Some("0"));
        net.interface("enp5s0", false, true, "1", "up", Some("1"));
        assert_eq!(wired_in(&net.0).as_deref(), Some("enp5s0"));
    }

    #[test]
    fn unknown_state_with_carrier_counts_and_missing_carrier_is_tolerated() {
        let net = Net::new();
        net.interface("enp1s0", false, true, "1", "unknown", Some("1"));
        assert_eq!(wired_in(&net.0).as_deref(), Some("enp1s0"));

        let net = Net::new();
        net.interface("enp2s0", false, true, "1", "up", None);
        assert_eq!(wired_in(&net.0).as_deref(), Some("enp2s0"));
    }

    #[test]
    fn a_usb_gadget_link_is_not_a_wired_interface() {
        let net = Net::new();
        net.interface("usb0", false, true, "1", "up", Some("1"));
        net.uevent("usb0", "DEVTYPE=gadget\nINTERFACE=usb0\n");
        net.interface("enp5s0", false, true, "1", "up", Some("1"));
        assert_eq!(wired_in(&net.0).as_deref(), Some("enp5s0"));

        let net = Net::new();
        net.interface("usb0", false, true, "1", "up", Some("1"));
        net.gadget_device_link("usb0", "../../../devices/platform/gadget.0");
        assert_eq!(wired_in(&net.0), None);
    }

    #[test]
    fn no_wired_interface_is_none() {
        let net = Net::new();
        net.interface("lo", false, false, "772", "unknown", Some("1"));
        net.interface("wlan0", true, true, "1", "up", Some("1"));
        net.interface("enp5s0", false, true, "1", "down", Some("0"));
        assert_eq!(wired_in(&net.0), None);
        assert_eq!(wired_in(&net.0.join("missing")), None);
    }
}
