use crossbeam_channel::{Receiver, unbounded};
use std::io::{BufRead, BufReader, Write};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcCommand {
    TriggerWheel,
    ReloadConfig,
    OpenStudio,
    Quit,
}

impl IpcCommand {
    pub fn serialize(&self) -> String {
        match self {
            Self::TriggerWheel => "trigger".to_string(),
            Self::ReloadConfig => "reload".to_string(),
            Self::OpenStudio => "studio".to_string(),
            Self::Quit => "quit".to_string(),
        }
    }

    pub fn parse(line: &str) -> Option<Self> {
        let s = line.trim();
        match s {
            "trigger" => Some(Self::TriggerWheel),
            "reload" => Some(Self::ReloadConfig),
            "studio" => Some(Self::OpenStudio),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

#[cfg(unix)]
fn socket_path() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        std::path::PathBuf::from(dir).join("orbitz.sock")
    } else {
        let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
        std::path::PathBuf::from(format!("/tmp/orbitz-{user}.sock"))
    }
}

#[cfg(windows)]
const WINDOWS_IPC_ADDR: &str = "127.0.0.1:47821";

/// Starts the single-instance IPC server. Returns `Err` if another Orbitz daemon
/// is already bound and listening.
pub fn start_ipc_server() -> Result<Receiver<IpcCommand>, String> {
    let (tx, rx) = unbounded::<IpcCommand>();

    #[cfg(unix)]
    {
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
        use std::net::TcpListener;
        let listener = TcpListener::bind(WINDOWS_IPC_ADDR)
            .map_err(|_| "Orbitz daemon is already running on local IPC port".to_string())?;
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
}

/// Sends an IPC command from CLI subcommands (`orbitz trigger`, `orbitz reload`, `orbitz quit`)
/// to the running Orbitz daemon.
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
        use std::net::TcpStream;
        let mut stream = TcpStream::connect(WINDOWS_IPC_ADDR)
            .map_err(|e| format!("Could not connect to running Orbitz daemon: {e}"))?;
        stream
            .write_all(payload.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
