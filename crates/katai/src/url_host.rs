//! The one form of a host, whether it comes from a URL, a `Host` header, the
//! settings or a remote repository, so that two spellings of one host are
//! equal.

use url::Host;

/// A host name, an IPv4 address or an IPv6 address in brackets. It is in lower
/// case and has no dot at its end, so two spellings of one host are equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlHost(String);

impl UrlHost {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Parses `text` as the host of a URL, or returns `None` where it is none,
/// as for a text with a scheme, a port or a path.
pub fn parse_url_host(text: &str) -> Option<UrlHost> {
    // The crate lowers the case and writes a name outside ASCII as punycode.
    let name = Host::parse(text).ok()?.to_string();
    // `katai.lan.`, the full form in DNS, names the same host as
    // `katai.lan`. The crate also takes more than one dot at the end. A text
    // of dots alone names no host.
    let name = name.trim_end_matches('.');
    (!name.is_empty()).then(|| UrlHost(name.to_owned()))
}
