//! Asks where a page leads, with curl or wget, which follow the proxy and the certificates of the
//! system. Nothing is downloaded: a new version is taken from its page by hand.
use std::process::Command;

fn with_curl(address: &str) -> std::io::Result<Option<String>> {
    let answer = Command::new("curl")
        .args(["--silent", "--head", "--no-location", "--max-time", "15"])
        .args(["--output", "/dev/null", "--write-out", "%{redirect_url}"])
        .arg(address)
        .output()?;
    let page = String::from_utf8_lossy(&answer.stdout).trim().to_owned();
    Ok((!page.is_empty()).then_some(page))
}

/// It writes the headers among its messages.
fn with_wget(address: &str) -> std::io::Result<Option<String>> {
    let answer = Command::new("wget")
        .args(["--spider", "--server-response", "--max-redirect=0"])
        .args(["--timeout=15", "--tries=1"])
        .arg(address)
        .output()?;
    Ok(String::from_utf8_lossy(&answer.stderr)
        .lines()
        .find_map(|line| {
            let (name, page) = line.trim().split_once(": ")?;
            name.eq_ignore_ascii_case("location")
                .then(|| page.trim().to_owned())
        }))
}

/// Not every system has curl.
pub fn redirect(address: &str) -> Option<String> {
    with_curl(address)
        .or_else(|_| with_wget(address))
        .ok()
        .flatten()
}

pub fn download(_address: &str, _most: usize, _step: impl FnMut(f32) -> bool) -> Option<Vec<u8>> {
    None
}

pub fn sha256(_data: &[u8]) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// The address of a server that gives this one answer.
    fn answering(answer: &'static str) -> String {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/latest", server.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut asked, _) = server.accept().unwrap();
            let _ = asked.read(&mut [0; 4096]);
            asked.write_all(answer.as_bytes()).unwrap();
        });
        address
    }

    #[test]
    fn finds_where_a_page_leads() {
        const MOVED: &str = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/tag/v1.2.3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        const HERE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        for ask in [with_curl, with_wget] {
            // Either may be missing.
            if let Ok(page) = ask(&answering(MOVED)) {
                assert_eq!(page.as_deref(), Some("http://127.0.0.1/tag/v1.2.3"));
                assert_eq!(ask(&answering(HERE)).unwrap(), None);
            }
        }
    }
}
