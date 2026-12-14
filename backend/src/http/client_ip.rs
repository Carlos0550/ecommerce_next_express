use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::{Extensions, HeaderMap};

pub fn client_addr(
    headers: &HeaderMap,
    extensions: &Extensions,
    trust_proxy: u32,
) -> Option<IpAddr> {
    if trust_proxy > 0
        && let Some(ip) = forwarded_ip(headers, trust_proxy as usize)
    {
        return Some(ip.to_canonical());
    }
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip().to_canonical())
}

pub fn client_ip(headers: &HeaderMap, extensions: &Extensions, trust_proxy: u32) -> String {
    match client_addr(headers, extensions, trust_proxy) {
        Some(ip) => ip.to_string(),
        None => "unknown".to_string(),
    }
}

pub fn limiter_key(ip: Option<IpAddr>) -> String {
    match ip {
        None => "unknown".to_string(),
        Some(IpAddr::V4(v4)) => v4.to_string(),
        Some(IpAddr::V6(v6)) => {
            let mut octets = v6.octets();
            for byte in octets.iter_mut().skip(7) {
                *byte = 0;
            }
            Ipv6Addr::from(octets).to_string()
        }
    }
}

fn forwarded_ip(headers: &HeaderMap, hops: usize) -> Option<IpAddr> {
    let joined = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect::<Vec<_>>()
        .join(",");
    let parts: Vec<&str> = joined
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let index = parts.len().saturating_sub(hops);
    parts[index].parse::<IpAddr>().ok()
}
