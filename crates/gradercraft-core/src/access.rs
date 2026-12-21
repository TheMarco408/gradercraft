//! Who a request comes from, for the rules that only the person sitting at
//! this computer may follow (quit the server, open folders, change settings).
//!
//! This module knows nothing about HTTP libraries: the server fills in
//! [`RequestFacts`] from the request it received.

use std::net::IpAddr;

/// What the access rules need to know about one request.
#[derive(Debug, Clone, Default)]
pub struct RequestFacts {
    /// The address the connection came from.
    pub peer: Option<IpAddr>,
    /// The `Host` header as sent, for example `127.0.0.1:8100` or `[::1]:8100`.
    pub host: Option<String>,
    /// The HTTP method, upper case.
    pub method: String,
    pub sec_fetch_site: Option<String>,
    pub sec_fetch_mode: Option<String>,
    pub sec_fetch_dest: Option<String>,
    pub origin: Option<String>,
    /// Whether an `X-Forwarded-For` or `X-Forwarded-Proto` header is present:
    /// a proxy stands between the browser and the server.
    pub forwarded: bool,
    /// Whether someone is signed in on this request.
    pub signed_in: bool,
    /// Whether the request carries a valid owner cookie: proof that the
    /// browser got it from the owner's app or the link the owner was shown.
    /// See `crate::owner`.
    pub owner_cookie: bool,
    /// Whether the request comes from another account on this computer that
    /// joined a shared course.
    pub shared_account: bool,
}

impl RequestFacts {
    /// The host name from the `Host` header, without the port or IPv6 brackets.
    pub fn hostname(&self) -> Option<&str> {
        let host = self.host.as_deref()?;
        if let Some(rest) = host.strip_prefix('[') {
            return rest.split(']').next();
        }
        Some(host.split(':').next().unwrap_or(host))
    }

    /// This server's own origin as the browser sees it, for example
    /// `http://127.0.0.1:8100`.
    pub fn own_origin(&self) -> Option<String> {
        self.host.as_ref().map(|host| format!("http://{host}"))
    }
}

/// The request comes from this computer, straight to a loopback address,
/// with no proxy in between.
pub fn is_local(request: &RequestFacts) -> bool {
    let peer_is_loopback = matches!(
        request.peer,
        Some(ip) if ip == IpAddr::from([127, 0, 0, 1]) || ip == IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])
    );
    peer_is_loopback
        && matches!(request.hostname(), Some("localhost" | "127.0.0.1" | "::1"))
        && !request.forwarded
}

/// The request was started by a page on another site, not by GraderCraft's
/// own pages or by the person typing the address.
pub fn is_untrusted_browser_request(request: &RequestFacts) -> bool {
    let site = request.sec_fetch_site.as_deref();
    if site == Some("same-origin") {
        return false;
    }
    if matches!(request.method.as_str(), "GET" | "HEAD")
        && request.sec_fetch_mode.as_deref() == Some("navigate")
        && request.sec_fetch_dest.as_deref() == Some("document")
    {
        return false;
    }
    if !matches!(site, None | Some("none")) {
        return true;
    }
    match &request.origin {
        None => false,
        Some(origin) => Some(origin.as_str()) != request.own_origin().as_deref(),
    }
}

/// Whether the request comes from the owner: from this computer (see
/// [`is_local`]) and with the owner cookie. Being on this computer alone is
/// not enough, because another account on it, or a proxy on it, connects
/// from here too.
pub fn is_owner(request: &RequestFacts) -> bool {
    is_local(request) && request.owner_cookie
}

/// Whether this request may change settings of the computer the server runs
/// on (AI providers, keys, Canvas, quitting): the owner (see [`is_owner`]),
/// in their own browser, not someone signed in, a page on another site, or
/// another account on this computer that joined a shared course.
pub fn may_configure_computer(request: &RequestFacts) -> bool {
    is_owner(request)
        && !request.signed_in
        && !request.shared_account
        && !is_untrusted_browser_request(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request from this computer that carries the owner cookie.
    fn local(host: &str) -> RequestFacts {
        RequestFacts {
            peer: Some("127.0.0.1".parse().unwrap()),
            host: Some(host.to_string()),
            method: "GET".to_string(),
            owner_cookie: true,
            ..Default::default()
        }
    }

    #[test]
    fn loopback_with_a_local_host_name_is_local() {
        assert!(is_local(&local("127.0.0.1:8100")));
        assert!(is_local(&local("localhost:8100")));
        let mut v6 = local("[::1]:8100");
        v6.peer = Some("::1".parse().unwrap());
        assert!(is_local(&v6));
    }

    #[test]
    fn another_host_name_or_peer_or_a_proxy_is_not_local() {
        assert!(!is_local(&local("grader.example.edu")));
        let mut remote = local("127.0.0.1:8100");
        remote.peer = Some("192.168.1.20".parse().unwrap());
        assert!(!is_local(&remote));
        let mut proxied = local("127.0.0.1:8100");
        proxied.forwarded = true;
        assert!(!is_local(&proxied));
        let mut no_peer = local("127.0.0.1:8100");
        no_peer.peer = None;
        assert!(!is_local(&no_peer));
    }

    #[test]
    fn own_pages_and_typed_addresses_are_trusted() {
        let mut same = local("127.0.0.1:8100");
        same.sec_fetch_site = Some("same-origin".into());
        assert!(!is_untrusted_browser_request(&same));

        let mut typed = local("127.0.0.1:8100");
        typed.sec_fetch_site = Some("cross-site".into());
        typed.sec_fetch_mode = Some("navigate".into());
        typed.sec_fetch_dest = Some("document".into());
        assert!(!is_untrusted_browser_request(&typed));

        // A tool such as curl sends neither header nor origin.
        assert!(!is_untrusted_browser_request(&local("127.0.0.1:8100")));
    }

    #[test]
    fn another_site_is_untrusted() {
        let mut cross = local("127.0.0.1:8100");
        cross.method = "POST".into();
        cross.sec_fetch_site = Some("cross-site".into());
        assert!(is_untrusted_browser_request(&cross));

        let mut navigate_post = cross.clone();
        navigate_post.sec_fetch_mode = Some("navigate".into());
        navigate_post.sec_fetch_dest = Some("document".into());
        assert!(is_untrusted_browser_request(&navigate_post));

        let mut foreign_origin = local("127.0.0.1:8100");
        foreign_origin.origin = Some("https://evil.example".into());
        assert!(is_untrusted_browser_request(&foreign_origin));

        let mut own_origin = local("127.0.0.1:8100");
        own_origin.origin = Some("http://127.0.0.1:8100".into());
        assert!(!is_untrusted_browser_request(&own_origin));
    }

    #[test]
    fn only_the_person_at_this_computer_may_configure_it() {
        assert!(may_configure_computer(&local("127.0.0.1:8100")));
        let mut signed = local("127.0.0.1:8100");
        signed.signed_in = true;
        assert!(!may_configure_computer(&signed));
        let mut shared = local("127.0.0.1:8100");
        shared.shared_account = true;
        assert!(!may_configure_computer(&shared));
    }

    #[test]
    fn this_computer_without_the_owner_cookie_is_not_the_owner() {
        let mut no_cookie = local("127.0.0.1:8100");
        no_cookie.owner_cookie = false;
        assert!(is_local(&no_cookie));
        assert!(!is_owner(&no_cookie));
        assert!(!may_configure_computer(&no_cookie));
        // The cookie from elsewhere, or through a proxy, is not enough.
        let mut remote = local("127.0.0.1:8100");
        remote.peer = Some("192.168.1.20".parse().unwrap());
        assert!(!is_owner(&remote));
        let mut proxied = local("127.0.0.1:8100");
        proxied.forwarded = true;
        assert!(!is_owner(&proxied));
        assert!(is_owner(&local("localhost:8100")));
    }
}
