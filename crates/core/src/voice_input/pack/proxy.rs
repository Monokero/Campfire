//! Only called on a user-requested network transfer. Never run a PAC script,
//! provide credentials, print the route, or retry around a failed proxy.
use super::{Result, Task};
use std::{
    env,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use url::Url;
use windows_sys::Win32::{
    Foundation::{GetLastError, GlobalFree},
    Networking::WinHttp::{
        ERROR_WINHTTP_AUTODETECTION_FAILED, WINHTTP_AUTO_DETECT_TYPE_DHCP,
        WINHTTP_AUTO_DETECT_TYPE_DNS_A, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG,
        WinHttpDetectAutoProxyConfigUrl, WinHttpGetIEProxyConfigForCurrentUser,
    },
};

const ROUTE: &str = "无法安全使用当前代理。请检查 HTTPS 静态代理或使用离线包。 [V-PROXY]";
const AUTO: &str = "当前只支持静态代理，未执行自动配置。请使用离线包。 [V-AUTO]";
const DISCOVERY: &str = "暂时无法确认 Windows 自动代理设置。请稍后重试或使用离线包。 [V-WPAD]";

fn discovery_result(code: u32) -> Result<bool> {
    if code == ERROR_WINHTTP_AUTODETECTION_FAILED {
        Ok(false)
    } else {
        Err(DISCOVERY)
    }
}

fn discover() -> Result<bool> {
    let mut address = std::ptr::null_mut();
    // SAFETY: WinHTTP writes a GlobalAlloc string on success. Discovery
    // uses DHCP/DNS only. No requested URL, cookies or credentials are
    // supplied. This API neither fetches nor evaluates a PAC script.
    unsafe {
        if WinHttpDetectAutoProxyConfigUrl(
            WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A,
            &mut address,
        ) == 0
        {
            return discovery_result(GetLastError());
        }
        if address.is_null() {
            return Err(DISCOVERY);
        }
        GlobalFree(address.cast());
    }
    Ok(true)
}

// The system discovery call itself is synchronous. Let a single bounded
// worker finish independently if the installation is cancelled. Never fall
// back to DIRECT when a resolver is slow, already busy or unavailable.
struct ResolverGuard;
static RUNNING: AtomicBool = AtomicBool::new(false);
impl Drop for ResolverGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release)
    }
}

pub(super) fn resolve(task: &Task) -> Result<Route> {
    resolve_with(task, Duration::from_secs(20), Route::current)
}

fn resolve_with(
    task: &Task,
    limit: Duration,
    lookup: impl FnOnce() -> Result<Route> + Send + 'static,
) -> Result<Route> {
    task.check()?;
    if RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(DISCOVERY);
    }
    let guard = ResolverGuard;
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("campfire-voice-route".into())
        .spawn(move || {
            let result = lookup();
            drop(guard);
            let _ = tx.send(result);
        })
        .map_err(|_| DISCOVERY)?;
    let start = Instant::now();
    loop {
        task.check()?;
        let wait = limit
            .saturating_sub(start.elapsed())
            .min(Duration::from_millis(100));
        if wait.is_zero() {
            return Err(DISCOVERY);
        }
        match rx.recv_timeout(wait) {
            Ok(result) => {
                task.check()?;
                return result;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(DISCOVERY),
        }
    }
}

struct Settings(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG);
impl Drop for Settings {
    fn drop(&mut self) {
        for p in [
            self.0.lpszProxy,
            self.0.lpszProxyBypass,
            self.0.lpszAutoConfigUrl,
        ] {
            // SAFETY: Each non-null string belongs to this WinHTTP result.
            if !p.is_null() {
                unsafe {
                    GlobalFree(p.cast());
                }
            }
        }
    }
}
pub(super) struct Route {
    proxy: Option<String>,
    except: Option<String>,
    bypass: Vec<String>,
}
impl Route {
    pub fn current() -> Result<Self> {
        let var = |k: &str| {
            env::var_os(k)
                .map(|v| v.into_string().map_err(|_| ROUTE))
                .transpose()
        };
        let except = var("NO_PROXY")?;
        let mut configured = var("HTTPS_PROXY")?.filter(|x| !x.trim().is_empty());
        if configured.is_none() {
            configured = var("ALL_PROXY")?.filter(|x| !x.trim().is_empty());
        }
        if let Some(s) = configured {
            return Ok(Self {
                proxy: Some(normalize(&s)?),
                except,
                bypass: vec![],
            });
        }
        let mut route = Self::windows()?;
        route.except = except;
        Ok(route)
    }
    fn windows() -> Result<Self> {
        let mut settings = Settings(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default());
        // SAFETY: writable, zeroed output structure. This reads configuration
        // only; it does not invoke proxy discovery or evaluate JavaScript.
        if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut settings.0) } == 0 {
            return Err(ROUTE);
        }
        let cfg = &settings.0;
        // SAFETY: WinHTTP documents both strings as NUL terminated and valid
        // until GlobalFree. The borrowed pointers never escape this function.
        let read = |p: *mut u16| -> Result<String> {
            if p.is_null() {
                return Ok(String::new());
            }
            unsafe { windows::core::PCWSTR(p).to_string() }.map_err(|_| ROUTE)
        };
        Self::choose_windows(
            cfg.fAutoDetect != 0,
            &read(cfg.lpszAutoConfigUrl)?,
            &read(cfg.lpszProxy)?,
            &read(cfg.lpszProxyBypass)?,
            discover,
        )
    }
    fn choose_windows(
        auto_detect: bool,
        auto_url: &str,
        raw: &str,
        bypass: &str,
        probe: impl FnOnce() -> Result<bool>,
    ) -> Result<Self> {
        // "Automatically detect settings" is separate from the explicit
        // script URL. Only an unconfigured connection needs WPAD discovery.
        if !auto_url.trim().is_empty() || (raw.trim().is_empty() && auto_detect && probe()?) {
            return Err(AUTO);
        }
        Self::static_route(raw, bypass)
    }
    fn static_route(raw: &str, bypass: &str) -> Result<Self> {
        let mut route = Self {
            proxy: None,
            except: None,
            bypass: vec![],
        };
        if raw.trim().is_empty() {
            return Ok(route);
        }
        let proxy = if raw.contains('=') {
            let mut entries = raw
                .split([';', ' '])
                .filter_map(|field| field.split_once('='))
                .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("https"));
            let selected = entries.next().ok_or(ROUTE)?.1;
            if entries.next().is_some() {
                return Err(ROUTE);
            }
            selected
        } else {
            raw.trim()
        };
        route.proxy = Some(normalize(proxy)?);
        for rule in bypass.split([';', ' ', ',']).filter(|s| !s.is_empty()) {
            // All allowed destinations are remote FQDNs on HTTPS port 443.
            let rule = rule.to_ascii_lowercase();
            if rule == "<local>" || rule.starts_with("http://") {
                continue;
            }
            let pattern = rule.strip_prefix("https://").unwrap_or(&rule);
            if pattern.starts_with('[') && pattern.contains(']') {
                continue;
            }
            let host = if let Some((name, port)) = pattern.rsplit_once(':') {
                if port.parse::<u16>().map_err(|_| ROUTE)? != 443 {
                    continue;
                }
                name
            } else {
                pattern
            };
            if !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".*-_?".contains(&b))
            {
                return Err(ROUTE);
            }
            route.bypass.push(host.to_owned());
        }
        Ok(route)
    }
    fn bypassed(&self, host: &str) -> bool {
        self.bypass
            .iter()
            .any(|rule| wildcard(rule.as_bytes(), host.as_bytes()))
    }
    pub fn apply(&self, cmd: &mut Command, host: &str) {
        if let Some(p) = self.proxy.as_ref().filter(|_| !self.bypassed(host)) {
            cmd.env("HTTPS_PROXY", p);
        }
        if let Some(except) = self.except.as_ref() {
            cmd.env("NO_PROXY", except);
        }
    }
}
fn normalize(proxy: &str) -> Result<String> {
    if proxy.contains(['@', ';', '?', '#', '\\']) || proxy.chars().any(char::is_whitespace) {
        return Err(ROUTE);
    }
    let raw = if proxy.contains("://") {
        proxy.to_owned()
    } else {
        format!("http://{proxy}")
    };
    let url = Url::parse(&raw).map_err(|_| ROUTE)?;
    if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "" | "/")
        || url.port() == Some(0)
    {
        return Err(ROUTE);
    }
    Ok(raw)
}
fn wildcard(pattern: &[u8], host: &[u8]) -> bool {
    let (mut i, mut j, mut star) = (0usize, 0usize, None);
    while j < host.len() {
        if pattern.get(i) == Some(&b'*') {
            i += 1;
            star = Some((i, j))
        } else if pattern.get(i).is_some_and(|&c| c == b'?' || c == host[j]) {
            i += 1;
            j += 1
        } else if let Some((index, matched)) = star {
            i = index;
            j = matched + 1;
            star = Some((i, j))
        } else {
            return false;
        }
    }
    pattern[i..].iter().all(|&c| c == b'*')
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_detection_checkbox_does_not_imply_a_proxy_or_script() {
        let home = Route::choose_windows(true, "", "", "", || discovery_result(12180)).unwrap();
        assert!(home.proxy.is_none());
        assert!(
            Route::choose_windows(false, "", "", "", || panic!("no discovery"))
                .unwrap()
                .proxy
                .is_none()
        );
        let named = Route::choose_windows(true, "", "https=localhost:8080", "github.com", || {
            panic!("static route")
        })
        .unwrap();
        assert!(named.bypassed("github.com"));
        assert!(named.proxy.is_some());
        for auto in [false, true] {
            let pac = Route::choose_windows(
                auto,
                "https://example.invalid/script.pac",
                "localhost:8080",
                "",
                || panic!("no script"),
            );
            assert_eq!(pac.err(), Some(AUTO));
        }
        assert_eq!(
            Route::choose_windows(true, "", "", "", || Ok(true)).err(),
            Some(AUTO)
        );
        for error in [0, 5, 12002, 12004, 12167, 12178] {
            assert_eq!(
                Route::choose_windows(true, "", "", "", || discovery_result(error)).err(),
                Some(DISCOVERY)
            );
        }
    }
    #[test]
    fn cancellation_and_bounded_discovery_do_not_start_more_resolvers() {
        use std::sync::Arc;
        let task = Arc::new(Task::new());
        let cancelled = Arc::clone(&task);
        let (tx, rx) = mpsc::channel::<()>();
        let result = resolve_with(&task, Duration::from_secs(2), move || {
            cancelled.cancel();
            let _ = rx.recv_timeout(Duration::from_secs(3));
            Err(AUTO)
        });
        assert_eq!(result.err(), Some(super::super::CANCELLED));
        let other = Task::new();
        let limit = Duration::from_millis(100);
        assert_eq!(
            resolve_with(&other, limit, || panic!("second discovery")).err(),
            Some(DISCOVERY)
        );
        tx.send(()).unwrap();
        for _ in 0..200 {
            if !RUNNING.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!RUNNING.load(Ordering::Acquire));
        let (tx, rx) = mpsc::channel::<()>();
        assert_eq!(
            resolve_with(&other, limit, move || {
                let _ = rx.recv_timeout(Duration::from_secs(3));
                Err(AUTO)
            })
            .err(),
            Some(DISCOVERY)
        );
        tx.send(()).unwrap();
    }
    #[test]
    #[ignore = "explicit metadata-only comparison of local proxy settings"]
    fn compare_desktop_route() {
        let active = Route::current().unwrap();
        let windows = Route::windows().unwrap();
        let matched = windows.proxy.as_ref().is_some_and(|s| {
            active
                .proxy
                .as_ref()
                .is_some_and(|a| Url::parse(a).ok() == Url::parse(s).ok())
        }) && [
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
            "github-releases.githubusercontent.com",
        ]
        .iter()
        .all(|h| !windows.bypassed(h));
        eprintln!(
            "active proxy present={} static present={} same targets and route={matched}",
            active.proxy.is_some(),
            windows.proxy.is_some()
        );
    }
    #[test]
    fn static_https_and_bypass_do_not_leak_to_other_hops() {
        let route = Route::static_route(
            "http=x:80;https=127.0.0.1:1080",
            "<local>;192.168.*;*.githubusercontent.com;github.com:8443",
        )
        .unwrap();
        assert_eq!(route.proxy.as_deref(), Some("http://127.0.0.1:1080"));
        assert!(!route.bypassed("github.com"));
        assert!(route.bypassed("release-assets.githubusercontent.com"));
        assert!(!route.bypassed("githubusercontent.com"));
        assert!(Route::static_route("http=localhost:80", "").is_err());
        assert!(
            Route::static_route("127.0.0.1:8888", "https://github.com:443")
                .unwrap()
                .bypassed("github.com")
        );
        for bad in [
            "user:password@127.0.0.1",
            "file:///fake",
            "https://bad.com/script",
            "x;foo",
            "https=bad:3;https=ok:4",
        ] {
            assert!(Route::static_route(bad, "").is_err())
        }
    }
}
