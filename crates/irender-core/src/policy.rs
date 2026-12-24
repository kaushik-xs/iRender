use std::collections::BTreeSet;

/// Attributes whose value is a URL and must pass [`Policy::url_allowed`].
pub const URL_ATTRIBUTES: &[&str] =
    &["href", "src", "action", "formaction", "poster", "cite", "data", "xlink:href"];

/// What a document is allowed to do.
///
/// Use [`Policy::trusted`] for configs written by your own team and
/// [`Policy::untrusted`] for anything written by users, tenants or an LLM.
/// Some checks (valid tag/attribute names, CSS values that could break out of a
/// declaration) are always on, whatever the policy.
#[derive(Debug, Clone)]
pub struct Policy {
    /// Allow `onclick`-style attributes. Interactivity should go through `on` actions.
    pub allow_event_attributes: bool,
    /// Allow `data:`, `blob:` and other non-http(s) URLs.
    pub allow_unsafe_urls: bool,
    /// With `allow_unsafe_urls`, allow `javascript:` and `vbscript:` URLs and CSS
    /// `expression()` too. Off in both policies: one from render data (a user's own link,
    /// say) would run as the page. The browser never lets a bound one through either.
    pub allow_script_urls: bool,
    pub blocked_tags: BTreeSet<String>,
    pub blocked_attributes: BTreeSet<String>,
    /// When set, only these CSS properties may be used (custom properties `--*` always may).
    pub allowed_css_properties: Option<BTreeSet<String>>,
    pub blocked_css_properties: BTreeSet<String>,
    /// With `iframe` blocked, still let components that police their frames (the UI
    /// kit's `ui-iframe`) embed fixed `https:` pages in a sandbox the document can't widen.
    /// Off in [`Policy::untrusted`]; see [`Policy::with_sandboxed_frames`].
    pub allow_sandboxed_frames: bool,
    /// With sandboxed frames: the only sites they may show, as hosts (`maps.example.com`)
    /// or every host under one (`*.example.com`). `None`: any `https:` one. See
    /// [`Policy::with_frame_sites`].
    pub frame_sites: Option<BTreeSet<String>>,
    /// The request headers a `submit` may set, lower case. `None`: any a browser lets a
    /// page set. [`Policy::untrusted`] allows none, since a header is how a server tells
    /// its own pages' requests apart (a CSRF check, say); see [`Policy::with_submit_headers`].
    pub submit_headers: Option<BTreeSet<String>>,
}

/// The host of an `https:` address, lower case and without its port; `None` for any
/// other address, or one with a user name (`https://a.com@b.com`) that reads as another site.
pub fn https_host(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = u.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &u[8..])?;
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    let host = match authority.rsplit_once(':') {
        // A port, not a part of an IPv6 address (`[::1]`).
        Some((h, port)) if (h.ends_with(']') || !h.contains(':')) && port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => authority,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let valid = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '[' | ']' | ':'));
    valid.then_some(host)
}

/// `example.com` matches only itself; `*.example.com` any host under it.
fn site_matches(site: &str, host: &str) -> bool {
    match site.strip_prefix("*.") {
        Some(base) => host.len() > base.len() + 1 && host.ends_with(base) && host.as_bytes()[host.len() - base.len() - 1] == b'.',
        None => site.trim_end_matches('.') == host,
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self::trusted()
    }
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

impl Policy {
    pub fn trusted() -> Self {
        Self {
            allow_event_attributes: true,
            allow_unsafe_urls: true,
            allow_script_urls: false,
            blocked_tags: BTreeSet::new(),
            blocked_attributes: BTreeSet::new(),
            allowed_css_properties: None,
            blocked_css_properties: BTreeSet::new(),
            allow_sandboxed_frames: true,
            frame_sites: None,
            submit_headers: None,
        }
    }

    pub fn untrusted() -> Self {
        Self {
            allow_event_attributes: false,
            allow_unsafe_urls: false,
            allow_script_urls: false,
            blocked_tags: set(&[
                "script", "style", "iframe", "frame", "frameset", "object", "embed", "applet",
                "link", "meta", "base", "template",
            ]),
            blocked_attributes: set(&["srcdoc"]),
            allowed_css_properties: None,
            blocked_css_properties: set(&["behavior", "-moz-binding"]),
            allow_sandboxed_frames: false,
            frame_sites: None,
            submit_headers: Some(BTreeSet::new()),
        }
    }

    /// The same, letting `ui-iframe` embed `https:` pages: its address fixed in the
    /// document, a sandbox without `same-origin` or ways out, and only a few features.
    pub fn with_sandboxed_frames(mut self) -> Self {
        self.allow_sandboxed_frames = true;
        self
    }

    /// With sandboxed frames, only these sites: hosts (`maps.example.com`) or every host
    /// under one (`*.example.com`, not `example.com` itself). Turns sandboxed frames on.
    pub fn with_frame_sites<I: IntoIterator<Item = S>, S: Into<String>>(mut self, sites: I) -> Self {
        self.allow_sandboxed_frames = true;
        self.frame_sites = Some(sites.into_iter().map(|s| s.into().trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect());
        self
    }

    /// Lets a `submit` set these request headers (and no others): for an untrusted
    /// document, those the host is happy for it to send, e.g. `["accept-language"]`.
    pub fn with_submit_headers<I: IntoIterator<Item = S>, S: Into<String>>(mut self, names: I) -> Self {
        self.submit_headers = Some(names.into_iter().map(|s| s.into().trim().to_ascii_lowercase()).collect());
        self
    }

    /// Whether a `submit` may set the header `name`.
    pub fn submit_header_allowed(&self, name: &str) -> bool {
        self.submit_headers.as_ref().is_none_or(|h| h.contains(&name.to_ascii_lowercase()))
    }

    /// Whether a sandboxed frame may show `url`: an `https:` address, on a site of
    /// [`Policy::frame_sites`] when there's a list. The runtime checks one from state the same way.
    pub fn frame_src_allowed(&self, url: &str) -> bool {
        let Some(host) = https_host(url) else { return false };
        match &self.frame_sites {
            None => true,
            Some(sites) => sites.iter().any(|s| site_matches(s, &host)),
        }
    }

    /// Whether frames go through [`Policy::allow_sandboxed_frames`]'s rules: `iframe` is
    /// blocked, and they're allowed.
    pub fn frames_policed(&self) -> bool {
        self.blocked_tags.contains("iframe") && self.allow_sandboxed_frames
    }

    pub fn check_tag(&self, tag: &str) -> Result<(), String> {
        let valid = tag.starts_with(|c: char| c.is_ascii_alphabetic())
            && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !valid {
            return Err(format!("`{tag}` is not a valid tag name"));
        }
        if self.blocked_tags.contains(&tag.to_ascii_lowercase()) {
            return Err(format!("tag `{tag}` is not allowed by the policy"));
        }
        Ok(())
    }

    pub fn check_attr_name(&self, name: &str) -> Result<(), String> {
        let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == ':')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
        if !valid {
            return Err(format!("`{name}` is not a valid attribute name"));
        }
        let lower = name.to_ascii_lowercase();
        if !self.allow_event_attributes && lower.starts_with("on") {
            return Err(format!("event attribute `{name}` is not allowed; use `on` actions"));
        }
        if self.blocked_attributes.contains(&lower) {
            return Err(format!("attribute `{name}` is not allowed by the policy"));
        }
        // The runtime reads its bindings and actions from these; a document that wrote
        // them could forge actions that skip validation.
        if lower.starts_with("data-i-") {
            return Err(format!("`{name}` is reserved for the iRender runtime"));
        }
        Ok(())
    }

    pub fn is_url_attr(name: &str) -> bool {
        URL_ATTRIBUTES.contains(&name.to_ascii_lowercase().as_str())
    }

    pub fn url_allowed(&self, url: &str) -> bool {
        is_safe_url(url) || (self.allow_unsafe_urls && (self.allow_script_urls || !is_script_url(url)))
    }

    pub fn check_url_attr(&self, name: &str, value: &str) -> Result<(), String> {
        if Self::is_url_attr(name) && !self.url_allowed(value) {
            return Err(format!("URL `{value}` is not allowed by the policy"));
        }
        Ok(())
    }

    pub fn check_css_property(&self, property: &str) -> Result<(), String> {
        if property.starts_with("--") {
            return Ok(());
        }
        if self.blocked_css_properties.contains(property)
            || self.allowed_css_properties.as_ref().is_some_and(|a| !a.contains(property))
        {
            return Err(format!("CSS property `{property}` is not allowed by the policy"));
        }
        Ok(())
    }

    pub fn check_css_value(&self, value: &str) -> Result<(), String> {
        css_value_is_contained(value)?;
        if !(self.allow_unsafe_urls && self.allow_script_urls) {
            let lower = value.to_ascii_lowercase();
            if ["javascript:", "vbscript:", "expression("].iter().any(|bad| lower.contains(bad)) {
                return Err(format!("CSS value `{value}` is not allowed by the policy"));
            }
        }
        Ok(())
    }
}

/// Always enforced: a CSS value must not be able to end its declaration or rule.
pub fn css_value_is_contained(value: &str) -> Result<(), String> {
    if value.contains(['{', '}', ';']) || value.contains("</") {
        return Err(format!("CSS value `{value}` must not contain `{{`, `}}`, `;` or `</`"));
    }
    Ok(())
}

/// A `javascript:` or `vbscript:` URL, which runs as the page when followed.
pub fn is_script_url(url: &str) -> bool {
    // As a browser reads it: leading spaces and control characters gone, and tabs and
    // line breaks anywhere (`java\tscript:` is `javascript:`).
    let u: String = url.trim_start_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).take(11).collect();
    ["javascript:", "vbscript:"].iter().any(|s| u.get(..s.len()).is_some_and(|p| p.eq_ignore_ascii_case(s)))
}

/// Relative URLs and http(s), mailto and tel URLs.
pub fn is_safe_url(url: &str) -> bool {
    let url = url.trim_start();
    let scheme_end = url.find(':');
    let path_start = url.find(['/', '?', '#']);
    match (scheme_end, path_start) {
        (Some(c), Some(p)) if p < c => true,
        (Some(c), _) => {
            let scheme = url[..c].to_ascii_lowercase();
            matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel")
        }
        (None, _) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_urls_are_refused_even_when_trusted() {
        let trusted = Policy::trusted();
        assert!(trusted.url_allowed("data:image/png;base64,AA"));
        assert!(trusted.url_allowed("blob:https://x.dev/1"));
        for bad in ["javascript:alert(1)", " JavaScript:x", "java\tscript:x", "\u{1}vbscript:x", "jav\nascript:x"] {
            assert!(is_script_url(bad), "{bad:?}");
            assert!(!trusted.url_allowed(bad), "{bad:?}");
        }
        assert!(trusted.check_css_value("url(javascript:x)").is_err());
        let anything = Policy { allow_script_urls: true, ..Policy::trusted() };
        assert!(anything.url_allowed("javascript:void(0)"));
        assert!(!is_script_url("/javascript:x") && !is_script_url("https://x.dev/javascript:"));
    }

    #[test]
    fn urls() {
        assert!(is_safe_url("/a/b?x=1:2"));
        assert!(is_safe_url("https://x.dev"));
        assert!(is_safe_url("mailto:a@b.c"));
        assert!(!is_safe_url("javascript:alert(1)"));
        assert!(!is_safe_url("  JavaScript:alert(1)"));
        assert!(!is_safe_url("data:text/html,hi"));
    }

    #[test]
    fn untrusted_blocks_dangerous_things() {
        let p = Policy::untrusted();
        assert!(p.check_tag("script").is_err());
        assert!(p.check_attr_name("onclick").is_err());
        assert!(p.check_url_attr("href", "javascript:x").is_err());
        assert!(p.check_css_value("url(javascript:x)").is_err());
        assert!(Policy::trusted().check_css_value("red; position: fixed").is_err());
    }

    #[test]
    fn sandboxed_frames_are_opt_in() {
        // Off by default; on, `iframe` is still blocked as a tag, and only policed frames pass.
        assert!(!Policy::untrusted().frames_policed());
        let p = Policy::untrusted().with_sandboxed_frames();
        assert!(p.frames_policed() && p.check_tag("iframe").is_err());
        // Trusted documents don't need it: their frames aren't blocked at all.
        assert!(!Policy::trusted().frames_policed());
    }

    #[test]
    fn frame_sites_are_hosts_or_their_subdomains() {
        let any = Policy::untrusted().with_sandboxed_frames();
        assert!(any.frame_src_allowed("https://anything.org/x") && !any.frame_src_allowed("http://a.org") && !any.frame_src_allowed("javascript:x"));
        let p = Policy::untrusted().with_frame_sites(["maps.example.com", "*.video.org"]);
        assert!(p.frames_policed());
        for ok in ["https://maps.example.com/", "HTTPS://Maps.Example.COM:8443/a?b", "https://a.video.org", "https://x.y.video.org/p#h", "https://maps.example.com."] {
            assert!(p.frame_src_allowed(ok), "{ok}");
        }
        for bad in ["https://example.com", "https://video.org", "https://evilvideo.org", "https://maps.example.com@evil.com/", "https://evil.com/maps.example.com", "http://maps.example.com", "https://evil.com\\@maps.example.com", "https://"] {
            assert!(!p.frame_src_allowed(bad), "{bad}");
        }
        assert_eq!(https_host("https://[::1]:80/"), Some("[::1]".into()));
    }
}
