# Security & Verification Policy

## Privacy & Offline Guarantee

**Orbitz** is designed as a **100% local, offline desktop utility**:
- **Zero telemetry & zero analytics:** Orbitz never makes outbound network requests, never phones home, and never collects usage data or crash dumps.
- **Zero WebView / browser runtime:** Built in Pure Rust with native OS APIs (`Win32`, `AppKit`/`CoreGraphics`, `X11`/`Wayland`), eliminating browser engine attack surfaces.
- **Per-user local IPC only:**
  - **Windows:** Uses a per-user Windows Named Pipe (`\\.\pipe\orbitz-ipc-<user>`) with `FILE_FLAG_FIRST_PIPE_INSTANCE` (no listening TCP ports).
  - **Linux / macOS:** Uses a per-user Unix domain socket (`$XDG_RUNTIME_DIR/orbitz.sock` or `/tmp/orbitz-$USER.sock`) restricted to `0600` permissions.
- **Open-source reproducible CI builds:** Every official release package is compiled directly from this repository via GitHub Actions (`.github/workflows/release.yml`).

---

## Verifying Download Integrity (SHA-256)

Every GitHub Release includes a **`SHA256SUMS.txt`** manifest covering all 20 Windows, Linux, and macOS release packages. Always verify your downloaded file before running it:

### Windows (PowerShell)
```powershell
Get-FileHash .\Orbitz_0.1.0_windows-x64-setup.exe -Algorithm SHA256
# Compare the hash against the matching entry in SHA256SUMS.txt
```

### Linux
```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

### macOS
```bash
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
```

---

## OS Security Prompts (SmartScreen & macOS Gatekeeper)

Because Orbitz is a free, open-source community project without paid commercial Authenticode or Apple Developer notarization certificates:
- **Windows SmartScreen:** Click **More info → Run anyway** after verifying the SHA-256 hash against `SHA256SUMS.txt`.
- **macOS Gatekeeper:** Community builds are ad-hoc signed (`codesign --sign -`). On first launch, right-click `Orbitz.app` → **Open**, or run:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Orbitz.app
  ```
- **Permissions Used:**
  - **Windows:** Standard user-level `WH_MOUSE_LL` / `WH_KEYBOARD_LL` hooks (no Administrator elevation required).
  - **macOS:** Requires **Accessibility** permission (*System Settings → Privacy & Security → Accessibility*) solely so `CGEventTap` can listen for your configured global wheel trigger (`Mouse4` / `Option+Q`).
  - **Linux:** Passive XInput2 on X11 or compositor-bound `orbitz trigger` IPC on Wayland (no root privileges required).

---

## Reporting a Vulnerability

If you discover a security issue (for example, in IPC parsing, action launching, or OS hook handling):
1. Please **do not** disclose exploitable details publicly before a fix is available.
2. Open a [GitHub Security Advisory](https://github.com/SusantiYanto/Orbitz/security/advisories/new) or report it via [GitHub Issues](https://github.com/SusantiYanto/Orbitz/issues) (without sensitive exploit payloads).
3. Include your OS version, Orbitz version, and minimal reproduction steps.

## Supported Versions

| Version | Supported |
| :--- | :---: |
| `0.1.x` (Latest) | ✅ |
