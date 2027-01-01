use crossbeam_channel::{Receiver, unbounded};
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::io::Write;
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcCommand {
    TriggerWheel,
    ReloadConfig,
    OpenStudio,
    SuspendHooks(bool),
    Quit,
}

impl IpcCommand {
    pub fn serialize(&self) -> String {
        match self {
            Self::TriggerWheel => "trigger".to_string(),
            Self::ReloadConfig => "reload".to_string(),
            Self::OpenStudio => "studio".to_string(),
            Self::SuspendHooks(true) => "suspend_hooks".to_string(),
            Self::SuspendHooks(false) => "resume_hooks".to_string(),
            Self::Quit => "quit".to_string(),
        }
    }

    pub fn parse(line: &str) -> Option<Self> {
        let s = line.trim();
        match s {
            "trigger" => Some(Self::TriggerWheel),
            "reload" => Some(Self::ReloadConfig),
            "studio" => Some(Self::OpenStudio),
            "suspend_hooks" => Some(Self::SuspendHooks(true)),
            "resume_hooks" => Some(Self::SuspendHooks(false)),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// Process-lifetime guard ensuring only ONE Orbitz Studio window can run at a time.
pub struct StudioInstanceGuard {
    #[cfg(windows)]
    handle: usize,
    #[cfg(unix)]
    lock_path: std::path::PathBuf,
}

impl Drop for StudioInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            let h = windows::Win32::Foundation::HANDLE(self.handle as *mut std::ffi::c_void);
            let _ = windows::Win32::System::Threading::ReleaseMutex(h);
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.lock_path);
        }
    }
}

/// Acquires the single-instance lock for Orbitz Studio. Returns `None` if another Studio
/// instance is already open (after attempting to focus it!).
pub fn try_acquire_studio_instance() -> Option<StudioInstanceGuard> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::core::PCWSTR;

        let raw_user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
        let safe_user: String = raw_user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let name = format!("Local\\OrbitzStudioSingleInstance-{safe_user}");
        let wide: Vec<u16> = OsStr::new(&name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let Ok(h) = CreateMutexW(None, true, PCWSTR(wide.as_ptr())) else {
                return None;
            };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                let _ = crate::focus_existing_studio_window();
                return None;
            }
            Some(StudioInstanceGuard {
                handle: h.0 as usize,
            })
        }
    }

    #[cfg(unix)]
    {
        let path = socket_path().with_extension("studio.lock");
        if path.exists() {
            if let Ok(pid_str) = std::fs::read_to_string(&path)
                && let Ok(pid) = pid_str.trim().parse::<u32>()
                && std::path::Path::new(&format!("/proc/{pid}")).exists()
            {
                let _ = crate::focus_existing_studio_window();
                return None;
            }
            let _ = std::fs::remove_file(&path);
        }
        let _ = std::fs::write(&path, std::process::id().to_string());
        Some(StudioInstanceGuard { lock_path: path })
    }
}

#[cfg(unix)]
fn socket_path() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.trim().is_empty()
    {
        std::path::PathBuf::from(dir).join("orbitz.sock")
    } else {
        let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
        std::path::PathBuf::from(format!("/tmp/orbitz-{user}.sock"))
    }
}

#[cfg(windows)]
fn windows_pipe_name() -> String {
    let raw_user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
    let safe_user: String = raw_user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let suffix = if safe_user.is_empty() {
        "user"
    } else {
        &safe_user
    };
    format!(r"\\.\pipe\orbitz-ipc-{suffix}")
}

/// Starts the single-instance IPC server. Returns `Err` if another Orbitz daemon
/// is already bound and listening.
pub fn start_ipc_server() -> Result<Receiver<IpcCommand>, String> {
    let (tx, rx) = unbounded::<IpcCommand>();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::{UnixListener, UnixStream};
        let path = socket_path();
        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Err("Orbitz daemon is already running".to_string());
            }
            let _ = std::fs::remove_file(&path);
        }
        let listener = UnixListener::bind(&path)
            .map_err(|e| format!("Failed to bind IPC socket {}: {e}", path.display()))?;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        thread::Builder::new()
            .name("orbitz-ipc".to_string())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok()
                        && let Some(cmd) = IpcCommand::parse(&line)
                    {
                        let _ = tx.send(cmd);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(rx)
    }

    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
        use windows::Win32::Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile,
        };
        use windows::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_TYPE_BYTE, PIPE_WAIT,
        };
        use windows::core::PCWSTR;

        let pipe_str = windows_pipe_name();
        let wide: Vec<u16> = OsStr::new(&pipe_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let first_pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                0,
                512,
                0,
                None,
            )
        };
        if first_pipe == INVALID_HANDLE_VALUE || first_pipe.is_invalid() {
            return Err("Orbitz daemon is already running".to_string());
        }
        let pipe_raw = first_pipe.0 as usize;

        thread::Builder::new()
            .name("orbitz-ipc".to_string())
            .spawn(move || {
                let handle = windows::Win32::Foundation::HANDLE(pipe_raw as *mut std::ffi::c_void);
                let mut buf = [0u8; 256];
                loop {
                    let connected = unsafe {
                        match ConnectNamedPipe(handle, None) {
                            Ok(()) => true,
                            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                        }
                    };
                    if !connected {
                        break;
                    }
                    let mut read_bytes: u32 = 0;
                    let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut read_bytes), None) };
                    if ok.is_ok() && read_bytes > 0 {
                        let line = String::from_utf8_lossy(&buf[..read_bytes as usize]);
                        for sub in line.lines() {
                            if let Some(cmd) = IpcCommand::parse(sub) {
                                let _ = tx.send(cmd);
                            }
                        }
                    }
                    unsafe {
                        let _ = DisconnectNamedPipe(handle);
                    }
                }
                unsafe {
                    let _ = CloseHandle(handle);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(rx)
    }
}

/// Sends an IPC command from CLI subcommands or Studio to the running Orbitz daemon.
pub fn send_ipc_command(cmd: &IpcCommand) -> Result<(), String> {
    let payload = format!("{}\n", cmd.serialize());

    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let path = socket_path();
        let mut stream = UnixStream::connect(&path)
            .map_err(|e| format!("Could not connect to Orbitz daemon ({}): {e}", path.display()))?;
        stream
            .write_all(payload.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(windows)]
    {
        use std::fs::OpenOptions;
        let pipe_name = windows_pipe_name();
        let mut pipe = OpenOptions::new()
            .write(true)
            .open(&pipe_name)
            .map_err(|e| format!("Could not connect to running Orbitz daemon: {e}"))?;
        pipe.write_all(payload.as_bytes())
            .map_err(|e| e.to_string())?;
        pipe.flush().map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_commands_roundtrip() {
        for cmd in [
            IpcCommand::TriggerWheel,
            IpcCommand::ReloadConfig,
            IpcCommand::OpenStudio,
            IpcCommand::SuspendHooks(true),
            IpcCommand::SuspendHooks(false),
            IpcCommand::Quit,
        ] {
            assert_eq!(IpcCommand::parse(&cmd.serialize()), Some(cmd));
        }
    }
}
