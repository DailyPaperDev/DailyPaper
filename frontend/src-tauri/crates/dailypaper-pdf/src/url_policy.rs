use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

pub const MAX_REDIRECTS: u8 = 3;
pub const MAX_URL_LENGTH: usize = 2000;

/// Accept only http(s) URLs without credentials or obvious local/private hosts.
pub fn is_safe_url(value: &str) -> bool {
    if value.len() > MAX_URL_LENGTH {
        return false;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    match parsed.host() {
        Some(Host::Ipv4(ip)) => is_public_ipv4(ip),
        Some(Host::Ipv6(ip)) => is_public_ipv6(ip),
        Some(Host::Domain(domain)) => {
            let host = domain.trim_end_matches('.').to_ascii_lowercase();
            !host.is_empty() && host != "localhost" && !host.ends_with(".local")
        }
        None => false,
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || octets[0] == 0)
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || first & 0xfe00 == 0xfc00
        || first & 0xffc0 == 0xfe80)
}

#[cfg(test)]
mod tests;
