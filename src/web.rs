//! Downloads through WinHTTP, which follows the proxy and the certificates of Windows.
use std::ffi::c_void;

type Handle = *mut c_void;

const AUTOMATIC_PROXY: u32 = 4;
const FLAG_SECURE: u32 = 0x0080_0000;
const QUERY_STATUS: u32 = 19;
const QUERY_LOCATION: u32 = 33;
const QUERY_LENGTH: u32 = 5;
const QUERY_NUMBER: u32 = 0x2000_0000;
const OPTION_DISABLE_FEATURE: u32 = 63;
const DISABLE_REDIRECTS: u32 = 2;
const TIMEOUT: i32 = 15_000;
const SHA256_ALGORITHM: Handle = 0x41 as Handle;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetTimeouts(
        session: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connection: Handle,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accepted: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetOption(handle: Handle, option: u32, value: *const c_void, length: u32) -> i32;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_length: u32,
        body: *const c_void,
        body_length: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        what: u32,
        name: *const u16,
        value: *mut c_void,
        length: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, length: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}
#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptHash(
        algorithm: Handle,
        secret: *const u8,
        secret_length: u32,
        data: *const u8,
        length: u32,
        hash: *mut u8,
        hash_length: u32,
    ) -> i32;
}

struct Owned(Handle);
impl Owned {
    fn new(handle: Handle) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle came from WinHTTP and is closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Answer {
    // Closed in this order.
    request: Owned,
    _connection: Owned,
    _session: Owned,
}

/// Whether the address is encrypted, its server and port, and the rest.
fn parts(address: &str) -> Option<(bool, &str, u16, &str)> {
    let (secure, rest) = match address.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => (false, address.strip_prefix("http://")?),
    };
    let (server, path) = rest.split_at(rest.find('/')?);
    match server.split_once(':') {
        Some((server, port)) => Some((secure, server, port.parse().ok()?, path)),
        None => Some((secure, server, if secure { 443 } else { 80 }, path)),
    }
}

fn ask(address: &str, follow: bool) -> Option<Answer> {
    let (secure, server, port, path) = parts(address)?;
    let (agent, server, path) = (wide("Glissade"), wide(server), wide(path));
    let none = std::ptr::null();
    // SAFETY: all texts end with NUL and outlive the calls, and every handle is checked.
    unsafe {
        let session = Owned::new(WinHttpOpen(agent.as_ptr(), AUTOMATIC_PROXY, none, none, 0))?;
        WinHttpSetTimeouts(session.0, TIMEOUT, TIMEOUT, TIMEOUT, TIMEOUT);
        let connection = Owned::new(WinHttpConnect(session.0, server.as_ptr(), port, 0))?;
        let flags = if secure { FLAG_SECURE } else { 0 };
        let request = Owned::new(WinHttpOpenRequest(
            connection.0,
            none,
            path.as_ptr(),
            none,
            none,
            std::ptr::null(),
            flags,
        ))?;
        if !follow {
            let feature = DISABLE_REDIRECTS;
            let value = (&raw const feature).cast();
            if WinHttpSetOption(request.0, OPTION_DISABLE_FEATURE, value, 4) == 0 {
                return None;
            }
        }
        let sent = WinHttpSendRequest(request.0, none, 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request.0, std::ptr::null_mut()) != 0;
        sent.then_some(Answer {
            request,
            _connection: connection,
            _session: session,
        })
    }
}

impl Answer {
    fn number(&self, what: u32) -> Option<u32> {
        let (mut value, mut length) = (0_u32, 4_u32);
        // SAFETY: Windows writes at most `length` bytes to `value`.
        let found = unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                what | QUERY_NUMBER,
                std::ptr::null(),
                (&raw mut value).cast(),
                &mut length,
                std::ptr::null_mut(),
            )
        };
        (found != 0).then_some(value)
    }
}

/// Where the address leads on to.
pub fn redirect(address: &str) -> Option<String> {
    let answer = ask(address, false)?;
    let mut text = [0_u16; 2048];
    let mut length = size_of_val(&text) as u32;
    // SAFETY: Windows writes at most `length` bytes to `text`, and then says how many.
    let found = unsafe {
        WinHttpQueryHeaders(
            answer.request.0,
            QUERY_LOCATION,
            std::ptr::null(),
            text.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
        )
    };
    (found != 0).then(|| String::from_utf16_lossy(&text[..length as usize / 2]))
}

/// The whole file, unless it is longer than `most` or `step` says no. That gets the part so far.
pub fn download(address: &str, most: usize, mut step: impl FnMut(f32) -> bool) -> Option<Vec<u8>> {
    let answer = ask(address, true)?;
    if answer.number(QUERY_STATUS)? != 200 {
        return None;
    }
    let total = answer.number(QUERY_LENGTH).map(|total| total as usize);
    if total.is_some_and(|total| total > most) {
        return None;
    }
    let mut file = Vec::with_capacity(total.unwrap_or(0));
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let mut read = 0;
        // SAFETY: Windows writes at most the length of the buffer.
        let going = unsafe {
            WinHttpReadData(
                answer.request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
        };
        if going == 0 || file.len() + read as usize > most {
            return None;
        }
        if read == 0 {
            return total
                .is_none_or(|total| total == file.len())
                .then_some(file);
        }
        file.extend_from_slice(&buffer[..read as usize]);
        if !step(total.map_or(0., |total| file.len() as f32 / total.max(1) as f32)) {
            return None;
        }
    }
}

/// The SHA-256 of the data, in small hexadecimal letters.
pub fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0_u8; 32];
    // SAFETY: Windows reads the data and writes 32 bytes. The algorithm is a constant of its own.
    let result = unsafe {
        BCryptHash(
            SHA256_ALGORITHM,
            std::ptr::null(),
            0,
            data.as_ptr(),
            u32::try_from(data.len()).ok()?,
            hash.as_mut_ptr(),
            32,
        )
    };
    (result == 0).then(|| hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_taken_apart() {
        assert_eq!(
            parts("https://github.com/a/b"),
            Some((true, "github.com", 443, "/a/b"))
        );
        assert_eq!(
            parts("http://127.0.0.1:81/x"),
            Some((false, "127.0.0.1", 81, "/x"))
        );
        assert_eq!(parts("file:///x"), None);
    }

    #[test]
    fn hashes_are_the_usual_ones() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256(b"").as_deref(), Some(empty));
    }
}
