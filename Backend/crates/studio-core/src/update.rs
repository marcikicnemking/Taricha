//! Help > Check for updates: asks GitHub for the newest version, only when the
//! user clicks. Nothing is downloaded or installed here.

use anyhow::{Context, Result};
use serde::Serialize;

/// Where Taricha is published, as "owner/name" on GitHub. Empty: nowhere,
/// so nothing is asked.
const PUBLISHED_AT: &str = "marcikicnemking/Taricha";

#[derive(Debug, Serialize, PartialEq)]
pub struct Update {
    pub version: String,
    /// The newest published version, or None when there is none.
    pub newest: Option<String>,
    /// True when `newest` is newer than the one that runs.
    pub newer: bool,
}

pub async fn check(version: &str) -> Result<Update> {
    let newest = if PUBLISHED_AT.is_empty() { None } else { newest("https://api.github.com").await? };
    let newer = newest.as_deref().is_some_and(|n| numbers(n) > numbers(version));
    Ok(Update { version: version.into(), newest, newer })
}

/// Open the page with the downloads. The address never comes from an answer.
pub fn open_page() -> Result<()> {
    anyhow::ensure!(!PUBLISHED_AT.is_empty(), "Taricha has no download page yet");
    crate::files::hand_to_system(&format!("https://github.com/{PUBLISHED_AT}/releases/latest"))
}

async fn newest(server: &str) -> Result<Option<String>> {
    // GitHub refuses a request without a name.
    let ask = crate::reqwest_client()?.get(format!("{server}/repos/{PUBLISHED_AT}/releases/latest")).header("User-Agent", "Taricha");
    let answer = ask.send().await.context("Couldn't reach GitHub. Are you online?")?;
    if answer.status().as_u16() == 404 {
        return Ok(None); // no release yet
    }
    anyhow::ensure!(answer.status().is_success(), "GitHub didn't answer the question ({}). Try again later.", answer.status());
    let text = ai_client::read_text(answer).await.context("GitHub's answer broke off")?;
    let said: serde_json::Value = serde_json::from_str(&text).context("GitHub gave an answer that Taricha can't read")?;
    let tag = said["tag_name"].as_str().unwrap_or_default();
    let version = numbers(tag).context("The newest version has no number that Taricha can read")?;
    Ok(Some(version.map(|n| n.to_string()).join(".")))
}

/// 1.2.3 out of "v1.2.3" or "1.2.3-beta".
fn numbers(tag: &str) -> Option<[u32; 3]> {
    let tag = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = tag.split(['-', '+']).next()?.split('.').map(|p| p.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn versions_compare_as_numbers() {
        assert!(numbers("v0.10.0") > numbers("0.9.9"));
        assert_eq!(numbers("v1.2.3-beta"), Some([1, 2, 3]));
        for odd in ["", "latest", "1.2", "1.2.3.4", "1.2.x", "99999999999.0.0"] {
            assert_eq!(numbers(odd), None, "{odd}");
        }
    }

    /// One answer from a stand-in for GitHub.
    async fn answered(status: &str, body: &str) -> Result<Option<String>> {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", l.local_addr().unwrap());
        let answer = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nLocation: http://127.0.0.1:1/\r\n\r\n{body}", body.len());
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.read(&mut [0; 4096]).await;
            let _ = s.write_all(answer.as_bytes()).await; // it may hang up on a long one
        });
        newest(&server).await
    }

    #[tokio::test]
    async fn reads_only_a_version_from_the_answer() {
        assert_eq!(answered("200 OK", r#"{"tag_name":"v0.2.0","html_url":"https://bad.example"}"#).await.unwrap().as_deref(), Some("0.2.0"));
        assert_eq!(answered("404 Not Found", "{}").await.unwrap(), None);
        let endless = " ".repeat(5 << 20) + r#"{"tag_name":"v9.9.9"}"#;
        for (status, body) in [("200 OK", "<html>"), ("200 OK", r#"{"tag_name":"<b>9.9.9</b>"}"#), ("302 Found", ""), ("403 Forbidden", "{}"), ("200 OK", &endless)] {
            assert!(answered(status, body).await.is_err(), "{status} {:.40}", body.trim());
        }
    }
}
