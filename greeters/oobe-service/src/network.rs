//! Whether the machine has a network connection, checked before the package
//! manager is started so a disconnected machine does not waste a run (and
//! its failure output) on a download it cannot do.
//!
//! A default route in `/proc/net/route` (IPv4) or `/proc/net/ipv6_route`
//! (IPv6) on a non-loopback interface means the kernel has somewhere to
//! send traffic. A machine with only a link-local address or no carrier has
//! no such route. The check is deliberately about routing rather than DNS
//! or a probe: the package manager still reports its own failures if the
//! route exists but the mirror is unreachable.

/// Whether a non-loopback default route is present.
pub fn available() -> bool {
    let v4 = std::fs::read_to_string("/proc/net/route")
        .map(|table| has_default_v4(&table))
        .unwrap_or(false);
    let v6 = std::fs::read_to_string("/proc/net/ipv6_route")
        .map(|table| has_default_v6(&table))
        .unwrap_or(false);
    v4 || v6
}

/// Parses `/proc/net/route`: a line with destination and mask `00000000`,
/// the `RTF_UP` flag set, and an interface other than `lo`.
pub fn has_default_v4(table: &str) -> bool {
    table.lines().skip(1).any(|line| {
        let mut columns = line.split_whitespace();
        let Some(iface) = columns.next() else {
            return false;
        };
        let Some(destination) = columns.next() else {
            return false;
        };
        let _gateway = columns.next();
        let Some(flags) = columns.next() else {
            return false;
        };
        // Skip RefCnt, Use, Metric.
        if columns.nth(2).is_none() {
            return false;
        }
        let Some(mask) = columns.next() else {
            return false;
        };
        iface != "lo"
            && destination == "00000000"
            && mask == "00000000"
            && u16::from_str_radix(flags, 16).is_ok_and(|flags| flags & 0x1 != 0)
    })
}

/// Parses `/proc/net/ipv6_route`: destination and prefix length both zero,
/// the `RTF_UP` flag set, and an interface other than `lo`.
pub fn has_default_v6(table: &str) -> bool {
    table.lines().any(|line| {
        let mut columns = line.split_whitespace();
        let Some(destination) = columns.next() else {
            return false;
        };
        let Some(prefix) = columns.next() else {
            return false;
        };
        // Skip source and source prefix.
        if columns.nth(1).is_none() {
            return false;
        }
        let Some(_next_hop) = columns.next() else {
            return false;
        };
        let Some(_metric) = columns.next() else {
            return false;
        };
        let Some(_ref_count) = columns.next() else {
            return false;
        };
        let Some(_use_count) = columns.next() else {
            return false;
        };
        let Some(flags) = columns.next() else {
            return false;
        };
        let Some(iface) = columns.next() else {
            return false;
        };
        destination == "00000000000000000000000000000000"
            && prefix == "00"
            && iface != "lo"
            && u32::from_str_radix(flags, 16).is_ok_and(|flags| flags & 0x1 != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_default_routes_are_recognized() {
        let with_default = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";
        assert!(has_default_v4(with_default));
        let only_local = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";
        assert!(!has_default_v4(only_local));
        let loopback = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
lo\t00000000\t00000000\t0001\t0\t0\t0\t00000000\t0\t0\t0\n";
        assert!(!has_default_v4(loopback));
        let down = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
wlan0\t00000000\t0101A8C0\t0002\t0\t0\t600\t00000000\t0\t0\t0\n";
        assert!(!has_default_v4(down));
        assert!(!has_default_v4(""));
    }

    #[test]
    fn ipv6_default_routes_are_recognized() {
        let with_default = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000001 wlan0\n\
fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000001 wlan0\n";
        assert!(has_default_v6(with_default));
        let only_link_local = "fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000001 wlan0\n";
        assert!(!has_default_v6(only_link_local));
        let loopback = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000001 lo\n";
        assert!(!has_default_v6(loopback));
        assert!(!has_default_v6(""));
    }
}
