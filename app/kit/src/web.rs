//! The internet, with the encryption that comes with Windows. Needs the
//! feature `web`. Everything here waits for the answer, so call it in a
//! [`Job`](crate::jobs::Jobs), never in `frame`.
//!
//! ```no_run
//! # use glass_kit::{jobs::Jobs, web};
//! # enum News { Page(String), Failed(String) }
//! # fn f(jobs: &Jobs<News>) {
//! jobs.run(|| match web::text("https://example.com/") {
//!     Ok(text) => News::Page(text),
//!     Err(why) => News::Failed(why),
//! });
//! # }
//! ```

use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::tls::{TlsConfig, TlsProvider};
pub use ureq::{self, Agent, Error};

/// For everything [`text`], [`json`] and [`download`] can't do. It is set up to
/// give up after a while, and to keep connections open for the next request.
///
/// ```no_run
/// # use glass_kit::web;
/// # #[derive(serde::Serialize)] struct Question { q: String }
/// # #[derive(serde::Deserialize)] struct Answer { a: String }
/// # fn f(key: &str) -> Result<Answer, web::Error> {
/// let answer = web::agent()
///     .post("https://example.com/api")
///     .header("Authorization", format!("Bearer {key}"))
///     .send_json(&Question { q: "Hi".into() })?
///     .body_mut()
///     .read_json::<Answer>()?;
/// # Ok(answer) }
/// ```
pub fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // Without this line it asks for another kind of encryption, which is
        // not built in, and the thread ends with a panic.
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).build();
        Agent::config_builder()
            .tls_config(tls)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build()
            .into()
    })
}

/// A page or file as text.
pub fn text(url: &str) -> Result<String, String> {
    let mut r = agent().get(url).call().map_err(why)?;
    r.body_mut().read_to_string().map_err(why)
}

/// An answer in JSON, read into a type with `#[derive(Deserialize)]`.
pub fn json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    let mut r = agent().get(url).call().map_err(why)?;
    r.body_mut().read_json().map_err(why)
}

/// Saves a file of any size. `step` gets the bytes so far and the bytes in
/// all, if the server says so, and returns `false` to stop. The file is only
/// there once it is complete.
pub fn download(url: &str, file: &Path, mut step: impl FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
    let r = agent().get(url).call().map_err(why)?;
    let all = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok());
    let part = file.with_extension("part");
    let result = (|| {
        let mut from = r.into_body().into_reader();
        let mut to = std::fs::File::create(&part).map_err(|e| format!("Can't write {}: {e}", part.display()))?;
        let (mut piece, mut done) = (vec![0; 1 << 16], 0);
        loop {
            let n = from.read(&mut piece).map_err(|e| format!("The download stopped: {e}"))?;
            if n == 0 {
                break;
            }
            to.write_all(&piece[..n]).map_err(|e| format!("Can't write {}: {e}", part.display()))?;
            done += n as u64;
            if !step(done, all) {
                return Err("The download was stopped".to_string());
            }
        }
        drop(to);
        std::fs::rename(&part, file).map_err(|e| format!("Can't write {}: {e}", file.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// What to tell the user.
pub fn why(e: Error) -> String {
    match e {
        Error::StatusCode(401 | 403) => "The server does not allow this. Is the key right?".into(),
        Error::StatusCode(404) => "The server does not know this address".into(),
        Error::StatusCode(429) => "The server wants us to wait before asking again".into(),
        Error::StatusCode(n) if n >= 500 => format!("The server has a problem ({n})"),
        Error::HostNotFound | Error::ConnectionFailed => "No connection to the internet".into(),
        e => format!("No connection: {e}"),
    }
}
