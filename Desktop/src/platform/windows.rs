pub mod activity;
pub mod codec;
pub mod fonts;
pub mod preferences;
pub mod screen;
pub mod updates;
use std::{net::Ipv4Addr, path::Path, process::Command};

pub const COMMAND_KEY_LABEL: Option<&str> = Some("Ctrl");

#[cfg(not(test))]
pub fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"))
        .join("FishMeeting")
}
#[cfg(not(test))]
pub fn library_dir() -> std::path::PathBuf {
    root().join("Library").join("meetings")
}
#[cfg(not(test))]
pub fn support() -> std::path::PathBuf {
    root()
}
pub(crate) fn clean_windows_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
    };
    stripped.replace('/', r"\")
}
pub fn reveal(path: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let clean = clean_windows_path(path);
    if clean.contains('"') {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid path",
        ));
    }
    let mut command = Command::new("explorer.exe");
    if path.is_dir() {
        command.arg(&clean);
    } else {
        command.raw_arg(format!("/select,\"{clean}\""));
    }
    command.spawn().map(|_| ())
}
pub fn privacy() {
    let _ = Command::new("explorer.exe")
        .arg("ms-settings:privacy-microphone")
        .spawn();
}

fn lan_rank(ip: Ipv4Addr, if_type: u32, has_gateway: bool) -> Option<u8> {
    let o = ip.octets();
    if ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
    {
        return None;
    }
    let physical = matches!(if_type, 6 | 71);
    let virtual_tun = matches!(if_type, 24 | 53 | 131);
    let private = ip.is_private();
    let cgnat = o[0] == 100 && (o[1] & 0xC0) == 64;
    Some(
        (u8::from(physical && has_gateway) << 7)
            | (u8::from(!virtual_tun && has_gateway) << 6)
            | (u8::from(physical && private) << 5)
            | (u8::from(!virtual_tun && private) << 4)
            | (u8::from(physical) << 3)
            | (u8::from(!virtual_tun) << 2)
            | (u8::from(private) << 1)
            | u8::from(!cgnat),
    )
}

pub fn lan_ipv4() -> Option<Ipv4Addr> {
    use windows::Win32::{
        NetworkManagement::{
            IpHelper::{
                GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
                GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
            },
            Ndis::IfOperStatusUp,
        },
        Networking::WinSock::{AF_INET, SOCKADDR_IN},
    };
    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut len = 0u32;
    let first = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, None, &mut len) };
    if first != ERROR_BUFFER_OVERFLOW || len == 0 {
        return None;
    }
    let mut storage = vec![0u64; (len as usize).div_ceil(std::mem::size_of::<u64>())];
    let head = storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    let ok = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(head), &mut len) };
    if ok != 0 {
        return None;
    }
    let mut best: Option<(u8, Ipv4Addr)> = None;
    let mut cur = head as *const IP_ADAPTER_ADDRESSES_LH;
    while !cur.is_null() {
        unsafe {
            let adapter = &*cur;
            if adapter.OperStatus == IfOperStatusUp {
                let has_gateway = !adapter.FirstGatewayAddress.is_null();
                let mut uni = adapter.FirstUnicastAddress;
                while !uni.is_null() {
                    let sa = (*uni).Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET {
                        let sin = &*(sa as *const SOCKADDR_IN);
                        let ip = Ipv4Addr::from(sin.sin_addr.S_un.S_addr.to_ne_bytes());
                        if let Some(rank) = lan_rank(ip, adapter.IfType, has_gateway) {
                            if best.is_none_or(|(b, _)| rank > b) {
                                best = Some((rank, ip));
                            }
                        }
                    }
                    uni = (*uni).Next;
                }
            }
            cur = adapter.Next;
        }
    }
    best.map(|(_, ip)| ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_windows_path_normalizes_slashes_and_verbatim_prefixes() {
        assert_eq!(
            clean_windows_path(Path::new(r"C:\Users\me\FishMeeting\Library/meetings")),
            r"C:\Users\me\FishMeeting\Library\meetings"
        );
        assert_eq!(
            clean_windows_path(Path::new(r"\\?\D:\Notes\a/b.docx")),
            r"D:\Notes\a\b.docx"
        );
        assert_eq!(
            clean_windows_path(Path::new(r"\\?\UNC\server\share/file.md")),
            r"\\server\share\file.md"
        );
    }

    #[test]
    fn lan_rank_prefers_gatewayed_physical_lan_and_rejects_tun_fake_ip() {
        assert!(lan_rank(Ipv4Addr::new(198, 18, 0, 1), 53, true).is_none());
        assert!(lan_rank(Ipv4Addr::new(127, 0, 0, 1), 24, false).is_none());
        assert!(lan_rank(Ipv4Addr::new(169, 254, 1, 2), 6, false).is_none());
        let wifi = lan_rank(Ipv4Addr::new(192, 168, 0, 108), 71, true).unwrap();
        let wsl = lan_rank(Ipv4Addr::new(172, 24, 0, 1), 6, false).unwrap();
        let vpn = lan_rank(Ipv4Addr::new(10, 0, 0, 2), 53, true).unwrap();
        let tailscale = lan_rank(Ipv4Addr::new(100, 64, 0, 5), 53, false).unwrap();
        assert!(wifi > wsl);
        assert!(wifi > vpn);
        assert!(wsl > vpn);
        assert!(vpn > tailscale);
    }
}
