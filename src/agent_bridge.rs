//! Opt-in desktop MCP transport. A Windows named pipe is scoped to the current logon.
use crate::{agent_api::DesignOperation, parametric::Document, persistence};
use serde::{Deserialize, Serialize};
#[cfg(not(windows))]
use serde_json::Value;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub expected_desktop_revision: Option<String>,
    pub operation: DesignOperation,
}

#[cfg(windows)]
pub use windows::{Bridge, call};

#[cfg(windows)]
mod windows {
    use super::Request;
    use serde_json::{Value, json};
    use std::{
        ffi::c_void,
        fs::{File, OpenOptions},
        io::{self, Read, Write},
        os::windows::{
            fs::OpenOptionsExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        ptr::{null, null_mut},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{
            ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING,
            INVALID_HANDLE_VALUE, LocalFree,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
            GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_GROUPS, TOKEN_QUERY, TokenLogonSid,
        },
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_GENERIC_READ, FILE_WRITE_ATTRIBUTES,
            FILE_WRITE_DATA, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
        },
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_NOWAIT,
                PIPE_REJECT_REMOTE_CLIENTS, PeekNamedPipe, SetNamedPipeHandleState,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };

    const PREFIX: &str = r"\\.\pipe\GemCraft-";
    const MAX_REQUEST: usize = 256 * 1024;
    const MAX_RESPONSE: usize = 16 * 1024 * 1024;
    const CHUNK: usize = 64 * 1024;
    const TIMEOUT: Duration = Duration::from_secs(10);

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Message {
        key: String,
        request: Request,
    }

    fn valid_key(key: &str) -> bool {
        key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
    }

    struct LocalAllocation(*mut c_void);

    impl Drop for LocalAllocation {
        fn drop(&mut self) {
            // The descriptor or SID string was allocated by a Win32 LocalAlloc API.
            unsafe { LocalFree(self.0) };
        }
    }

    fn logon_descriptor() -> io::Result<LocalAllocation> {
        let mut token = null_mut();
        // The returned handle is owned by this process.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut needed = 0;
        // Query the required size, then use pointer-aligned storage for TOKEN_GROUPS.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenLogonSid,
                null_mut(),
                0,
                &mut needed,
            )
        };
        if needed < size_of::<TOKEN_GROUPS>() as u32 || needed > 4096 {
            return Err(io::Error::other(
                "Cannot determine the current Windows logon.",
            ));
        }
        let mut data = vec![0_usize; (needed as usize).div_ceil(size_of::<usize>())];
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenLogonSid,
                data.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // The SID pointer refers into data, which stays alive through the conversion.
        let groups = unsafe { &*data.as_ptr().cast::<TOKEN_GROUPS>() };
        if groups.GroupCount != 1 {
            return Err(io::Error::other("Windows did not identify a unique logon."));
        }
        let mut sid = null_mut();
        if unsafe { ConvertSidToStringSidW(groups.Groups[0].Sid, &mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _sid_owner = LocalAllocation(sid.cast());
        // ConvertSidToStringSidW returns a NUL-terminated UTF-16 string.
        let len = (0..).take_while(|n| unsafe { *sid.add(*n) } != 0).count();
        let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid, len) });
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(LocalAllocation(descriptor.cast()))
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn is_error(error: &io::Error, code: u32) -> bool {
        error.raw_os_error() == Some(code as i32)
    }

    fn available(pipe: &File) -> io::Result<u32> {
        let mut bytes = 0;
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut bytes,
                null_mut(),
            )
        } != 0
        {
            return Ok(bytes);
        }
        let error = io::Error::last_os_error();
        if is_error(&error, ERROR_PIPE_LISTENING) {
            return Ok(0);
        }
        Err(error)
    }

    fn receive(pipe: &mut File, buffer: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
        let available = available(pipe)? as usize;
        if available == 0 {
            return Ok(false);
        }
        let mut chunk = [0; CHUNK];
        match pipe.read(&mut chunk[..available.min(CHUNK)]) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(size) if buffer.len() + size <= limit => {
                buffer.extend_from_slice(&chunk[..size]);
                Ok(buffer.last() == Some(&b'\n'))
            }
            Ok(_) => Err(io::Error::other("Desktop message exceeds the size limit.")),
            Err(error) if is_error(&error, ERROR_NO_DATA) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn send(pipe: &mut File, bytes: &[u8], sent: &mut usize) -> io::Result<()> {
        let end = (*sent + CHUNK).min(bytes.len());
        match pipe.write(&bytes[*sent..end]) {
            Ok(size) => {
                *sent += size;
                Ok(())
            }
            Err(error) if is_error(&error, ERROR_NO_DATA) => Ok(()),
            Err(error) => Err(error),
        }
    }

    enum Phase {
        Read(Vec<u8>),
        Write { bytes: Vec<u8>, sent: usize },
        WaitForClose,
    }

    pub struct Bridge {
        connection_code: String,
        key: String,
        pipe: File,
        connection: Option<(Instant, Phase)>,
    }

    impl Bridge {
        pub fn enable() -> Result<Self, String> {
            let mut random = [[0_u8; 16]; 2];
            // The pipe name and access key are independently random.
            if unsafe {
                BCryptGenRandom(
                    null_mut(),
                    random.as_mut_ptr().cast(),
                    size_of_val(&random) as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            } != 0
            {
                return Err("Windows could not generate a private desktop endpoint.".into());
            }
            let endpoint = format!("{PREFIX}{:032x}", u128::from_ne_bytes(random[0]));
            let key = format!("{:032x}", u128::from_ne_bytes(random[1]));
            let name = wide(&endpoint);
            let descriptor = logon_descriptor().map_err(|e| e.to_string())?;
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: 0,
            };
            // No other server instance, remote clients, or inherited handles.
            let pipe = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                    PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    1,
                    CHUNK as u32,
                    CHUNK as u32,
                    0,
                    &attributes,
                )
            };
            if pipe == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error().to_string());
            }
            Ok(Self {
                connection_code: format!("{endpoint}#{key}"),
                key,
                pipe: unsafe { File::from_raw_handle(pipe) },
                connection: None,
            })
        }

        pub fn connection_code(&self) -> &str {
            &self.connection_code
        }

        pub fn poll(&mut self, run: impl FnOnce(Request) -> Result<Value, String>) {
            let (deadline, phase) = match self.connection.take() {
                Some(connection) => connection,
                None => {
                    let connected =
                        unsafe { ConnectNamedPipe(self.pipe.as_raw_handle(), null_mut()) };
                    if connected == 0
                        && !is_error(&io::Error::last_os_error(), ERROR_PIPE_CONNECTED)
                    {
                        return;
                    }
                    (Instant::now() + TIMEOUT, Phase::Read(Vec::new()))
                }
            };
            if Instant::now() < deadline {
                let next = match phase {
                    Phase::Read(mut buffer) => {
                        match receive(&mut self.pipe, &mut buffer, MAX_REQUEST) {
                            Ok(false) => Some(Phase::Read(buffer)),
                            Ok(true) => {
                                let result = serde_json::from_slice::<Message>(&buffer)
                                    .map_err(|_| "Invalid desktop request.".to_owned())
                                    .and_then(|message| {
                                        let difference = message
                                            .key
                                            .bytes()
                                            .zip(self.key.bytes())
                                            .fold(0u8, |difference, (a, b)| difference | (a ^ b));
                                        if message.key.len() != self.key.len() || difference != 0 {
                                            Err("Invalid desktop connection code.".into())
                                        } else {
                                            Ok(message.request)
                                        }
                                    })
                                    .and_then(run);
                                let response = match result {
                                    Ok(value) => json!({"value": value}),
                                    Err(error) => json!({"error": error}),
                                };
                                let mut bytes = serde_json::to_vec(&response).unwrap_or_default();
                                if bytes.len() >= MAX_RESPONSE {
                                    bytes =
                                        br#"{"error":"Desktop response exceeds the size limit."}"#
                                            .to_vec();
                                }
                                bytes.push(b'\n');
                                Some(Phase::Write { bytes, sent: 0 })
                            }
                            Err(_) => None,
                        }
                    }
                    Phase::Write { bytes, mut sent } => {
                        send(&mut self.pipe, &bytes, &mut sent).ok().map(|()| {
                            if sent == bytes.len() {
                                Phase::WaitForClose
                            } else {
                                Phase::Write { bytes, sent }
                            }
                        })
                    }
                    // Disconnect only after the client consumes the response and closes.
                    Phase::WaitForClose => match available(&self.pipe) {
                        Ok(0) => Some(Phase::WaitForClose),
                        _ => None,
                    },
                };
                if let Some(phase) = next {
                    self.connection = Some((deadline, phase));
                    return;
                }
            }
            unsafe { DisconnectNamedPipe(self.pipe.as_raw_handle()) };
        }
    }

    pub fn call(connection_code: &str, request: &Request) -> Result<Value, String> {
        let (endpoint, key) = connection_code
            .split_once('#')
            .filter(|(name, key)| {
                name.strip_prefix(PREFIX).is_some_and(valid_key) && valid_key(key)
            })
            .ok_or("Use the desktop connection code copied from GemCraft.")?;
        let mut bytes = serde_json::to_vec(&json!({"key": key, "request": request}))
            .map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        if bytes.len() > MAX_REQUEST {
            return Err("Desktop request exceeds the size limit.".into());
        }
        let deadline = Instant::now() + TIMEOUT;
        let pause = Duration::from_millis(10);
        let mut pipe = loop {
            match OpenOptions::new()
                .access_mode(FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES)
                .security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
                .open(endpoint)
            {
                Ok(pipe) => break pipe,
                Err(error)
                    if Instant::now() < deadline
                        && (is_error(&error, ERROR_PIPE_BUSY)
                            || is_error(&error, ERROR_PIPE_LISTENING)) =>
                {
                    std::thread::sleep(pause)
                }
                Err(error) => {
                    return Err(format!("Cannot connect to the GemCraft desktop: {error}"));
                }
            }
        };
        if unsafe { SetNamedPipeHandleState(pipe.as_raw_handle(), &PIPE_NOWAIT, null(), null()) }
            == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        let mut sent = 0;
        let mut response = Vec::new();
        while Instant::now() < deadline {
            if sent < bytes.len() {
                send(&mut pipe, &bytes, &mut sent).map_err(|e| e.to_string())?;
            } else if receive(&mut pipe, &mut response, MAX_RESPONSE).map_err(|e| e.to_string())? {
                let mut message: Value =
                    serde_json::from_slice(&response).map_err(|e| e.to_string())?;
                if let Some(error) = message.get("error").and_then(Value::as_str) {
                    return Err(error.to_owned());
                }
                return message
                    .get_mut("value")
                    .map(Value::take)
                    .ok_or("Malformed desktop response.".into());
            }
            std::thread::sleep(pause);
        }
        Err(
            "Desktop response timed out. Inspect the active design before retrying a change."
                .into(),
        )
    }
}

#[cfg(not(windows))]
pub struct Bridge;

#[cfg(not(windows))]
impl Bridge {
    pub fn enable() -> Result<Self, String> {
        Err("The desktop connection requires Windows.".into())
    }
    pub fn connection_code(&self) -> &str {
        ""
    }
    pub fn poll(&mut self, _run: impl FnOnce(Request) -> Result<Value, String>) {}
}

#[cfg(not(windows))]
pub fn call(_endpoint: &str, _request: &Request) -> Result<Value, String> {
    Err("The desktop connection requires Windows.".into())
}

/// Include authoring state so replacing the document invalidates the previous token.
pub fn revision(doc: &Document) -> Result<String, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    persistence::encode(doc)?.hash(&mut hash);
    doc.revision.hash(&mut hash);
    Ok(format!("{:016x}", hash.finish()))
}
