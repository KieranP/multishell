use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// ssrf_filter's IPv4 list (github.com/arkadiyt/ssrf_filter), as of 2026-12-03.
const REFUSED_IPV4: [(Ipv4Addr, u32); 14] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// ssrf_filter's IPv6 list inside global unicast; outside it nothing is public.
const REFUSED_IPV6: [(Ipv6Addr, u32); 7] = [
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2001, 0x2, 0, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0x2001, 0x10, 0, 0, 0, 0, 0, 0), 28),
    (Ipv6Addr::new(0x2001, 0x20, 0, 0, 0, 0, 0, 0), 28),
    (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
];
const GLOBAL_UNICAST: (Ipv6Addr, u32) = (Ipv6Addr::new(0x2000, 0, 0, 0, 0, 0, 0, 0), 3);
const NAT64: (Ipv6Addr, u32) = (Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, 0, 0), 96);

/// Not this machine, its networks, a carrier's shared range, multicast or a reserved block.
pub(super) fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_ipv4(address),
        IpAddr::V6(address) => match carried_ipv4(address) {
            Some(carried) => is_public_ipv4(carried),
            None => {
                holds_ipv6(GLOBAL_UNICAST, address)
                    && !REFUSED_IPV6.iter().any(|block| holds_ipv6(*block, address))
            }
        },
    }
}

fn is_public_ipv4(address: Ipv4Addr) -> bool {
    !REFUSED_IPV4.iter().any(|(start, prefix_length)| {
        let mask = u32::MAX << (u32::BITS - prefix_length);
        address.to_bits() & mask == start.to_bits()
    })
}

/// The IPv4 address a mapped or NAT64 one leads to.
fn carried_ipv4(address: Ipv6Addr) -> Option<Ipv4Addr> {
    address.to_ipv4_mapped().or_else(|| {
        let [.., a, b, c, d] = address.octets();
        holds_ipv6(NAT64, address).then(|| Ipv4Addr::new(a, b, c, d))
    })
}

fn holds_ipv6((start, prefix_length): (Ipv6Addr, u32), address: Ipv6Addr) -> bool {
    let mask = u128::MAX << (u128::BITS - prefix_length);
    address.to_bits() & mask == start.to_bits()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_public(addresses: &[&str], expected: bool) {
        for address in addresses {
            assert_eq!(is_public(address.parse().unwrap()), expected, "{address}");
        }
    }

    #[test]
    fn only_an_internet_address_is_public() {
        assert_public(
            &[
                "140.82.112.3",
                "172.15.0.1",
                "172.32.0.1",
                "100.63.0.1",
                "100.128.0.1",
                "198.20.0.1",
                "223.255.255.255",
            ],
            true,
        );
        assert_public(
            &[
                "127.0.0.1",
                "0.0.0.0",
                "10.1.2.3",
                "172.16.0.1",
                "172.31.255.1",
                "192.168.1.1",
                "169.254.0.1",
                "100.64.0.1",
                "100.127.255.255",
                "224.0.0.1",
                "255.255.255.255",
                "198.18.0.1",
                "198.19.255.255",
                "192.0.0.1",
            ],
            false,
        );
    }

    #[test]
    fn an_ipv6_address_is_public_only_in_global_unicast_or_where_the_ipv4_it_carries_is() {
        assert_public(
            &[
                "2606:4700::1111",
                "::ffff:140.82.112.3",
                "64:ff9b::140.82.112.3",
            ],
            true,
        );
        assert_public(
            &[
                "::1",
                "::",
                "::140.82.112.3",
                "fd00::1",
                "fe80::1",
                "ff02::1",
                "2001:db8::1",
                "::ffff:127.0.0.1",
                "64:ff9b::10.0.0.1",
                "64:ff9b:1::140.82.112.3",
            ],
            false,
        );
    }

    #[test]
    fn a_block_ssrf_filter_refuses_is_not_public() {
        assert_public(
            &[
                "192.0.2.1",
                "198.51.100.1",
                "203.0.113.1",
                "240.0.0.1",
                "2001::1",
                "2001:2::1",
                "2001:10::1",
                "2001:20::1",
                "2002:7f00:1::1",
                "3fff::1",
                "5f00::1",
            ],
            false,
        );
    }
}
