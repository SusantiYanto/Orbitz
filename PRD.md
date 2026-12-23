# Product Requirements Document (PRD) — Orbitz

| Metadata | Detail |
| :--- | :--- |
| **Nama Produk** | **Orbitz** |
| **Versi Target** | `v0.1.0` (Cross-Platform Initial Release) |
| **Platform** | Windows (10/11), Linux (X11 & Wayland), macOS (13+ Apple Silicon & Intel) |
| **Bahasa & Stack Inti** | 100% Pure Rust (Zero Electron, Zero WebView, Zero Heavy Runtime) |
| **Status Dokumen** | Draft Final — Siap Implementasi |
| **Tanggal** | 22 Desember 2026 |

---

## 1. Ringkasan Eksekutif & Visi Produk

### 1.1 Visi Produk
**Orbitz** adalah utilitas desktop *ultra-lightweight* berbasis **Rust** yang menggabungkan **Radial Quick-Menu** bertenaga gestur (*Marking Menu*) bergaya antarmuka game anime modern dengan **Custom Crosshair Overlay** presisi tinggi.

Sesuai namanya, seluruh aksi favorit pengguna—membuka aplikasi, menempel teks template, mengontrol musik, menjalankan makro, hingga menyalakan/mengganti crosshair—**“mengorbit” langsung di sekitar kursor** begitu dipanggil, lalu menghilang tanpa jejak dan tanpa membebani sistem.

### 1.2 Masalah yang Diselesaikan
1. **Utilitas Radial Menu Saat Ini Terlalu Berat:** Solusi modern lintas OS seperti *Kando* dibangun di atas Electron/Chromium sehingga memakan **150–250 MB RAM** hanya untuk standby di background—tidak ideal untuk gamer, developer dengan banyak container, atau pengguna laptop hemat daya.
2. **Fragmentasi Alat:** Pengguna sering harus menginstal 3–4 aplikasi terpisah (app launcher, text expander, media hotkey tool, dan aplikasi crosshair overlay berbayar) yang masing-masing berjalan di background dan bertabrakan secara visual maupun performa.
3. **Desain Utilitas Desktop yang Membosankan atau "AI Slop":** Kebanyakan utilitas desktop tampil terlalu kaku seperti dialog sistem era 2000-an, atau sebaliknya terjebak tren generik *dark purple glassmorphism + neon blur* yang kurang terbaca, lambat, dan terasa murahan.

### 1.3 Nilai Jual Unik & Benchmark Kompetitor

| Aspek | **Orbitz (Target v0.1.0)** | Kando (Electron) | Crosshair X / Overlay Sejenis | App Launcher Konvensional |
| :--- | :--- | :--- | :--- | :--- |
| **Idle RAM (Standby)** | **4–10 MB** | 150–250 MB | 40–120 MB | 30–100 MB |
| **Active Peak RAM** | **< 24 MB** | 220–350 MB | 60–150 MB | 60–180 MB |
| **Ukuran Binary** | **< 8 MB** (single binary) | ~120–180 MB | ~80–150 MB | 20–100 MB |
| **Cross-Platform** | **Win + Linux + macOS** | Win + Linux + macOS | Mayoritas Windows saja | Bervariasi |
| **Radial + Crosshair** | **Terintegrasi dalam 1 alat** | Hanya Radial Menu | Hanya Crosshair | Tidak keduanya |
| **Input-to-Frame Latency** | **< 8 ms** (hingga 144+ FPS) | ~25–60 ms | < 10 ms | ~15–40 ms |
| **Anti-Cheat Safety** | **100% Aman** (no DLL/GPU hook) | Aman | Aman (Borderless) | Aman |

---

## 2. Target Pengguna & Skenario Penggunaan

### 2.1 Persona Utama
1. **Gamer PC / Competitive & Casual Player:** Menginginkan crosshair overlay kustom yang super ringan (0% dampak FPS), tembus klik, aman dari anti-cheat, plus radial menu satu jempol (tombol samping mouse) untuk ganti lagu Spotify, mute Discord, atau ganti preset crosshair tanpa `Alt+Tab`.
2. **Developer & Power User:** Sering menempel *code snippet*, perintah terminal, emoji/simbol, atau berpindah antar tool (Terminal, Browser, IDE, Notes) dengan kecepatan refleks *muscle memory*.
3. **Desainer / Konten Kreator / Multitasker:** Membutuhkan akses cepat ke *template* balasan klien, warna, tautan kerja, kontrol media, dan tampilan HUD yang estetis dan rapi di atas kanvas terang maupun gelap.

### 2.2 Skenario Inti (*Core User Flows*)
- **Flow 1 — Instant Flick (Expert Mode):** Pengguna menahan `Mouse4` (atau `Alt+Q`), langsung menghentakkan (*flick*) mouse ke kanan atas, lalu melepas tombol dalam waktu < 150 ms. Lagu langsung berpindah ke trek berikutnya tanpa pengguna perlu menunggu animasi menu selesai.
- **Flow 2 — Guided Orbital Selection (Novice Mode):** Pengguna menahan tombol pemicu, ring orbital mekar di sekitar kursor dalam ~90 ms, pengguna mengarahkan kursor ke sektor `SNIPPETS` (Sub-Wheel) → cincin level ke-2 muncul → pilih `Email Intro` → Orbitz menutup overlay tanpa mencuri fokus jendela, menyalin teks, mensimulasikan `Ctrl+V` / `Cmd+V`, lalu mengembalikan isi clipboard lama pengguna.
- **Flow 3 — Instant Crosshair Toggle:** Saat masuk game mode *Borderless Fullscreen*, pengguna memanggil Orbitz → pilih sektor `XHAIR` → crosshair vektor tajam muncul tepat di titik tengah monitor aktif, selalu di atas (*always-on-top*), dan 100% tembus klik (*click-through*).

---

## 3. Budget Performa & Prinsip "Ultra-Light" (Hard Engineering Constraints)

Performa ringan bukan sekadar slogan, melainkan **syarat kelulusan rilis v0.1.0**:

| Metrik | Target v0.1.0 | Batas Maksimal (Fail Threshold) | Catatan Pengukuran |
| :--- | :--- | :--- | :--- |
| **RAM Idle (Tray Only, Crosshair OFF)** | **4 – 10 MB RSS** | 15 MB RSS | 0 jendela overlay aktif |
| **RAM Standby (Crosshair ON)** | **6 – 14 MB RSS** | 18 MB RSS | Surface crosshair compact (≤ 128×128 px) |
| **RAM Peak (Radial Wheel Aktif)** | **14 – 24 MB RSS** | 32 MB RSS | Surface wheel compact (~440×440 px logical) |
| **RAM Visual Editor (`Orbitz Studio`)** | **25 – 45 MB RSS** | 60 MB RSS | **Wajib rilis 100% RAM** saat editor ditutup (sub-proses terpisah) |
| **CPU Idle (Standby & Crosshair Static)** | **0.0% – 0.1%** | 0.3% | Event-driven total; zero busy-loop polling |
| **Input-to-First-Frame Latency** | **< 8 ms** | 16 ms | Sejak tombol ditekan hingga frame pertama tampil |
| **Frame Time Saat Animasi Wheel** | **< 3 ms/frame** | 6.9 ms (144 FPS) | Render SIMD `tiny-skia` pada buffer compact |
| **Ukuran Binary Release (Stripped)** | **4 – 8 MB** | 12 MB | LTO + `opt-level = "z"` atau `"s"` + strip |

> **Kunci Arsitektur "Zero-Window Idle & Compact Surface":**
> 1. **Tidak menggunakan WebView / Electron** (menghemat 100–200 MB RAM).
> 2. **Tidak menahan GPU Context (`wgpu`/Vulkan/DX12) saat standby** (driver GPU saja memakan 30–60 MB RSS meski jendela kosong).
> 3. **Tidak mengalokasikan framebuffer fullscreen 4K** untuk menggambar crosshair 32×32 px atau radial menu 440×440 px. Jendela overlay selalu berukuran ketat (*tight bounding box*) mengelilingi elemen yang digambar.

---

## 4. Identitas Visual & Sistem Desain (Anti-AI-Slop Manifesto)

### 4.1 Anti-AI-Slop Manifesto (Yang DILARANG di Orbitz)
Agar Orbitz memiliki karakter ikonik, rapi, dan tahan lama seperti UI game papan atas (*Arknights: Endfield*, *Zenless Zone Zero*, *Persona 5*, *Metaphor: ReFantazio*), desain Orbitz secara tegas **melarang**:
- ❌ Gradien ungu-biru gelap generik (*generic AI indigo/purple*).
- ❌ Efek *blurry neon glow* cyan/magenta murahan yang membuat tepi teks dan garis buram.
- ❌ *Heavy frosted glassmorphism* (buram berat yang mahal secara GPU dan gagal konsisten di lintas OS).
- ❌ Bentuk *pie chart* simetris polos tanpa kedalaman mekanis atau identitas tipografi.
- ❌ Font generik standar tanpa hierarki teknis.

### 4.2 Signature Visual Identity: `ASTRAL-01 // ORBITAL TELEMETRY` (Tema Default)
Tema bawaan Orbitz mengusung konsep **Tactical Kinetic Anime HUD**—perpaduan presisi instrumen orbital (*aerospace telemetry*) dengan energi tajam UI game anime modern.

#### A. Palet Warna (Dual-Contrast — Tajam di Atas Aplikasi Terang Maupun Gelap)
Semua elemen utama memiliki **outline ganda (obsidian + alabaster hairline)** sehingga tetap terbaca kontras 100% baik saat dipanggil di atas dokumen putih terang maupun di atas game gelap.

| Token | Hex | Peran Visual |
| :--- | :--- | :--- |
| `--ink-obsidian` | `#0D0F13` | Permukaan utama sektor idle & garis kontras luar |
| `--surface-slate` | `#171B22` | Lapisan dalam sektor & *chamfer backing* |
| `--alabaster` | `#F3EFE6` | Permukaan aktif berenergi tinggi, teks utama, & keyline presisi |
| `--signal-vermilion` | `#FF3D1F` | Aksen utama: indikator lock-on, sudut aktif, jarum orbital, *marking trail* |
| `--hairline-steel` | `#2E3542` | Garis orbit tipis 1 px, tanda derajat kompas (`00°–360°`) |
| `--muted-tungsten` | `#848D9E` | Label sekunder, indeks nomor sektor (`01`–`08`), tag kategori |

#### B. Tipografi (Embedded & Compact < 80 KB)
- **Display / Label Sektor:** `Chakra Petch` (SemiBold/Bold, uppercase tracking `+0.06em`) — geometris bersudut tajam, selaras dengan *chamfer* 45°.
- **Telemetry / Derajat / Indeks / Shortcut:** `JetBrains Mono` (Medium, tabular numbers) — menampilkan indeks `01`–`08`, sudut kursor real-time (`135°`), dan tag tipe aksi (`APP`, `SNIP`, `MEDIA`, `XHAIR`, `ORBIT`).

#### C. Anatomi Visual Radial Wheel (`ASTRAL-01`)
Orbitz **bukan pie chart solid**, melainkan **Cincin Orbital Terpisah (*Segmented Chamfered Ring*)**:

```text
                       000°  [01] MEDIA
                         ╭───────┴───────╮
                 [08]   ╱  ╭─── 3° ───╮   ╲   [02]
                XHAIR  │  ╱   ╭───╮    ╲   │  SNIPPET
                       │ │   │ 045°│────┼──┼──▶ [ACTIVE: +8px DETACH]
                [07]   │  ╲   ╰───╯    ╱   │  [03]
                APPS    ╲  ╰──────────╯   ╱   TERMINAL
                         ╰───────────────╯
                         [06]         [04]
                               [05]
```

Komponen anatomi presisi (dalam logical pixels):
1. **Center Aperture (Deadzone: `r = 0..34 px`):**
   - Lingkaran tengah berlubang (*hollow ring*) dengan 4 *crosshair ticks* kecil di arah mata angin.
   - Menampilkan sudut kursor real-time (`045°`) atau ikon batal (`ESC`) saat kursor berada di dalam deadzone.
   - **Magnetic Pointer Needle:** Penunjuk segitiga kecil berwarna `--signal-vermilion` yang mengorbit tepat di bibir luar Aperture mengikuti vektor sudut kursor secara instan.
2. **Segmented Chamfered Arcs (`r = 46..132 px`):**
   - Setiap sektor dipisahkan oleh celah fisik **3°** agar terlihat bersih dan tidak menumpuk.
   - Sudut luar tiap segmen dipotong miring (*45° chamfer*) ala HUD taktis.
   - Setiap sektor berisi: **indeks mikro (`01`..`08`)**, **ikon vektor SVG tajam (20×20 px)**, dan **label singkat** (maks 10 karakter; label penuh tampil di HUD pill atas/bawah jika aktif).
   - **Hover / Lock-On State:** Sektor yang disorot **memisah keluar secara radial (`+8 px`)** dengan *spring overshoot*, latar berubah ke kontras tinggi (`#F3EFE6` Alabaster dengan teks `#0D0F13` Obsidian + bar aksen `#FF3D1F` Vermilion di tepi luar), disertai garis penghubung tipis ke pusat.
3. **Outer Telemetry Track (`r = 144..152 px`):**
   - Cincin hairline 1 px dengan tanda derajat setiap 15°.
   - **Kinetic Inertia:** Saat kursor menyapu memutar, cincin derajat terluar ikut berputar halus dengan inersia rendah—memberikan sensasi mekanis kelas atas tanpa mengganggu keterbacaan label.
4. **Action Readout Pill (Opsional / Ringkas):**
   - Tampil tepat di atas atau bawah cincin (mengikuti ruang layar kosong) menampilkan nama aksi penuh + tipe aksi (misal: `▸ NEXT TRACK  [MEDIA]`).
5. **Expert Marking Trail (Untuk Flick Cepat):**
   - Garis vektor runcing (*tapered ink ribbon*) warna Vermilion yang terbentang dari pusat ke arah hentakan mouse, memudar cepat dalam 140 ms setelah konfirmasi.

#### D. Kurva Gerak (*Motion Physics*) & Micro-SFX
- **Bloom Animation:** Total durasi **≤ 90 ms** menggunakan *spring physics* (`stiffness = 480`, `damping = 30`, slight overshoot `1.04x`). Sektor muncul dengan *radial stagger* 8 ms per irisan.
- **Zero-Animation-Lock:** Input sudah diterima sejak **0 ms** (frame pertama tombol ditekan). Animasi visual tidak pernah menghalangi *expert flick*.
- **Dismiss Animation:** Snap-in super cepat **55 ms** menuju sektor terpilih (memberi konfirmasi visual jelas aksi mana yang tereksekusi).
- **Micro-SFX (Sintesis Prosedural / Embedded WAV < 40 KB, Default: Subtle & Bisa Di-Mute):**
  - *Open:* Soft mechanical aperture click (short filtered noise + 1.2 kHz blip, 25 ms).
  - *Sector Tick:* Crisp tactile detent click saat melewati batas antar-sektor (pitch naik mikro +3% per sektor agar terasa musikal).
  - *Confirm:* Clean double-harmonic chime halus (40 ms).
  - *Cancel (Deadzone):* Low muted thud (20 ms).

### 4.3 Tema Bawaan Alternatif (Theme Engine v0.1.0)
Sistem tema berbasis token warna + parameter geometri (bukan kode hardcoded), hadir dengan **3 tema kurasi** sejak v0.1.0:
1. **`astral-01` (Default — Tactical Orbital HUD):** Obsidian, Alabaster, Signal Vermilion, chamfer 45°, telemetry ticks.
2. **`solar-ink` (Cel-Ink Manga Pop — ala Persona 5 / ZZZ):** Outline tinta hitam tebal 2.5 px (`#0B0B0D`), isi putih kapur (`#FAFAF7`), highlight aktif merah crimson (`#E62E2D`) atau acid-volt (`#C8FF00`), dinamika sudut miring energik.
3. **`astrolabe` (Celestial Star-Chart — ala Star Rail / Metaphor):** Midnight slate (`#0D111C`), cincin ganda *antique brass* (`#E2C48D`), penanda bintang belah ketupat di titik kardinal, glif gading (`#F5F1E8`).

---

## 5. Spesifikasi Fungsional — v0.1.0

### 5.1 F1 — Radial Quick-Menu & Marking Menu Engine
- **Pemicu Global (*Trigger*):**
  - Mendukung tombol samping mouse (`Mouse4`, `Mouse5`, `MiddleClick`) dan kombinasi keyboard (default fallback lintas OS: `Alt + Q`, atau `Option + Q` di macOS).
  - **Hold Mode (Default):** Tahan tombol → geser ke sektor → lepas tombol untuk eksekusi.
  - **Toggle Mode (Opsional per profil):** Tekan sekali untuk membuka → klik kiri untuk eksekusi (`Esc` / klik kanan / klik tengah deadzone untuk batal).
- **Ergonomi Kurtenbach Marking Menu:**
  - **Center Deadzone:** Radius bawaan `34 px` (dapat diatur `20–60 px`). Melepas tombol di dalam deadzone selalu membatalkan menu dengan aman.
  - **Infinite Outer Sector:** Selama kursor berada di luar deadzone (sejauh apa pun hingga ujung layar), pemilihan ditentukan murni oleh **sudut vektor ($\theta = \text{atan2}(\Delta y, \Delta x)$)** sehingga hentakan cepat tidak pernah meleset karena kebablasan.
  - **Expert Flick Threshold:** Jika tombol ditekan dan dilepas dalam `< 140 ms` dengan jarak pergerakan `> 45 px`, aksi langsung dieksekusi dengan efek *marking trail* singkat tanpa perlu mekar penuh.
  - **Smart Screen-Edge Clamping:** Jika tombol dipicu terlalu dekat dengan tepi monitor (jarak `< radius_menu + margin`), pusat visual menu digeser masuk ke dalam batas monitor agar tidak terpotong, sambil tetap menjaga konsistensi arah sudut gestur relatif terhadap pusat tersebut.
- **Kapasitas & Sub-Wheel (1-Level Nested Orbit):**
  - Setiap cincin mendukung **3 hingga 8 sektor** (optimal secara hukum Fitts & memori otot: 4, 6, atau 8 sektor).
  - Sektor bertipe `sub_orbit` membuka **cincin level ke-2** saat kursor melewati ambang luar (`r > 138 px`) atau setelah jeda *hover* singkat (`180 ms`) / klik. Pengguna bisa kembali ke cincin induk dengan menggerakkan kursor kembali ke pusat.
- **Non-Focus-Stealing:** Munculnya radial wheel **tidak boleh mencuri fokus jendela aktif** (krusial untuk game dan fitur *auto-paste* ke editor/browser).

### 5.2 F2 — Action Engine
Setiap sektor pada radial menu dapat menjalankan salah satu aksi berikut di v0.1.0:

| Tipe Aksi | Deskripsi & Perilaku Teknis |
| :--- | :--- |
| **`launch_app`** | Membuka executable, aplikasi (.app / .exe / binary), folder, atau file dengan argumen opsional (detached process, non-blocking). |
| **`open_url`** | Membuka tautan web menggunakan browser default sistem. |
| **`paste_snippet`** | **Auto-Paste Cerdas:** 1) Simpan isi clipboard pengguna saat ini → 2) Tulis teks template ke clipboard (mendukung variabel dinamis seperti `{{date}}`, `{{time}}`, `{{clipboard}}`) → 3) Simulasikan `Ctrl+V` (Win/Linux) atau `Cmd+V` (macOS) ke jendela yang masih fokus → 4) Tunggu ~120 ms lalu pulihkan clipboard asli pengguna (opsi `restore_clipboard = true`). |
| **`media`** | Kontrol pemutaran media global: `play_pause`, `next`, `prev`, `volume_up`, `volume_down`, `mute`. Menggunakan simulasi tombol media sistem / API native (SMTC/MPRIS/MediaKey). |
| **`hotkey`** | Mengirim kombinasi tombol keyboard kustom (misal `Ctrl+Shift+M` untuk mute Discord, `Win+Shift+S` untuk screenshot, atau `Cmd+Shift+4`). |
| **`crosshair`** | `toggle` (nyala/mati instan), `next_preset` (ganti ke preset berikutnya), atau `set_preset("<nama>")`. |
| **`shell`** | Menjalankan perintah CLI / skrip ringan di background (tanpa memunculkan jendela terminal berkedip). |
| **`sub_orbit`** | Membuka cincin sub-menu level ke-2. |

### 5.3 F3 — Custom Crosshair Overlay
- **Sifat Jendela Overlay:**
  - *Always-on-Top*, *Frameless*, *Transparent* (per-pixel alpha), *Click-Through* total, *Non-Focus-Stealing*, dan tersembunyi dari Taskbar / Alt-Tab / Mission Control Dock.
  - **Compact Bounding Box:** Ukuran jendela disesuaikan ketat dengan ukuran crosshair + padding (misal `96×96 px` atau `128×128 px`), dihitung ulang hanya saat preset berubah—**0% penggunaan CPU saat diam**.
- **Pixel-Perfect Snapping:**
  - Seluruh garis vektor crosshair disejajarkan ke grid piksel fisik (*physical pixel grid*) sesuai DPI scale monitor (100%, 125%, 150%, 200%) agar tidak pernah buram (*sub-pixel mush*) dan selalu simetris sempurna di titik tengah monitor.
- **Mode Crosshair yang Didukung di v0.1.0:**
  1. **Procedural Vector Crosshair** (Preset bawaan & bisa dikustomisasi penuh):
     - Preset Signature: `Orbit Dot`, `Tactical Cross`, `T-Precision`, `Split-Bracket`, `Chevron-01`, `Astrolabe Ring`.
     - Parameter kustom: `style`, `color` (HEX), `opacity` (0.1–1.0), `thickness` (1–8 px), `length` (2–32 px), `gap` (0–24 px), `center_dot` (bool + radius), `outline_enabled` (bool, default `true`), `outline_color`, `outline_thickness` (1–3 px), `t_shape` (bool), `rotation_deg`.
  2. **Custom Image Crosshair (PNG & SVG):**
     - Impor file `.png` (dengan alpha channel) atau `.svg` (dirasterisasi tajam ke resolusi fisik oleh `resvg`), dilengkapi pengaturan `scale` dan `opacity`.
- **Multi-Monitor & Calibration Offset:**
  - Pilihan target monitor (`primary`, `monitor_index`, atau `active_cursor_monitor`).
  - Kalibrasi offset manual `offset_x`, `offset_y` (±20 px) untuk game tertentu yang titik bidiknya sedikit bergeser dari tengah layar.
- **Hotkeys & Safety:**
  - Dapat di-toggle langsung dari Radial Menu, dari System Tray, atau lewat shortcut keyboard khusus (default `Alt + Shift + X`).
  - **Catatan Kompatibilitas Game:** Bekerja optimal pada mode **Borderless Windowed / Windowed**. Game *Exclusive Fullscreen* dapat menutupi overlay tingkat OS karena Orbitz sengaja tidak menyuntikkan DLL/GPU hook demi **100% keamanan dari anti-cheat** (Vanguard, EAC, BattlEye, VAC).

### 5.4 F4 — Konfigurasi Hibrida (`orbitz.toml` + `Orbitz Studio`)
Untuk menjaga keseimbangan terbaik antara **super ringan** dan **ramah pengguna**:
1. **Single Source of Truth (`orbitz.toml`):**
   - Disimpan di direktori standar OS (`%APPDATA%\orbitz\orbitz.toml` di Windows, `~/.config/orbitz/orbitz.toml` di Linux, `~/Library/Application Support/orbitz/orbitz.toml` di macOS).
   - **Live File Watcher (Hot-Reload):** Setiap perubahan pada `orbitz.toml` divalidasi secara otomatis dalam < 50 ms dan langsung diterapkan tanpa restart. Jika ada sintaks error, konfigurasi lama tetap aktif dan notifikasi ringan muncul di tray/log.
2. **On-Demand Visual Editor (`Orbitz Studio`):**
   - Dibuka melalui menu System Tray (*"Open Orbitz Studio"*) atau CLI (`orbitz studio`).
   - **Isolated Transient Process:** Dijalankan sebagai sub-proses terpisah dari binary yang sama (`orbitz --studio`). Begitu pengguna menekan tombol *Close*, **seluruh proses editor berakhir dan 100% RAM editor langsung kembali ke OS**, menjaga daemon utama tetap di 4–10 MB.
   - Fitur Editor v0.1.0:
     - **Wheel Builder:** Tambah/hapus/ubah urutan sektor (3–8 item), pilih ikon dari paket ikon vektor bawaan, atur aksi & sub-orbit, dengan **Live Interactive Preview** radial wheel di sebelah kanan.
     - **Crosshair Lab:** Slider real-time (gap, panjang, ketebalan, warna, outline, offset X/Y, impor PNG/SVG) di atas pratinjau latar dual-mode (gelap/terang/tekstur game) + toggle langsung di layar nyata.
     - **Trigger & Theme Settings:** Rekam hotkey / tombol mouse, ganti tema (`astral-01`, `solar-ink`, `astrolabe`), atur volume/mute Micro-SFX, dan toggle *Start at Login*.

### 5.5 F5 — System Tray & CLI Interface
- **System Tray Menu:**
  - Status indikator aktif (`Orbitz v0.1.0 — Active`)
  - `Toggle Crosshair` (dengan status centang + sub-menu pilih preset)
  - `Open Orbitz Studio`
  - `Reload Config` / `Open Config Folder`
  - `Pause Global Hooks` (berguna saat merekam makro di aplikasi lain)
  - `Quit Orbitz`
- **CLI Subcommands (Penting untuk Power User & Integrasi Linux Wayland):**
  - `orbitz` — Menjalankan background daemon + system tray.
  - `orbitz studio` — Membuka jendela visual configurator.
  - `orbitz trigger` — Memicu radial wheel via IPC socket/pipe (sangat penting untuk keybinding native di Hyprland, Sway, GNOME/KDE Wayland!).
  - `orbitz crosshair toggle | next | set <name>` — Mengontrol crosshair dari skrip/hotkey compositor.

---

## 6. Arsitektur Teknis Pure Rust & Strategi Cross-Platform

### 6.1 Diagram Arsitektur Sistem

```mermaid
flowchart TD
    subgraph OS_Input["Platform Input & IPC Layer (HAL)"]
        WinHook["Windows: WH_MOUSE_LL / WH_KEYBOARD_LL"]
        MacHook["macOS: CGEventTap (Accessibility)"]
        LinX11["Linux X11: XInput2 / XRecord"]
        LinWay["Linux Wayland: IPC Trigger / Portal GlobalShortcuts"]
    end

    subgraph Core["Orbitz Core Daemon (4-10 MB Idle RSS)"]
        Bus["Lock-Free Event Channel"]
        FSM["Gesture & Marking Menu FSM"]
        Config["Config Manager (orbitz.toml + Hot-Reload)"]
        Action["Action Executor (Launch, Paste, Media, Hotkey)"]
        Audio["Micro-SFX Synth/Player (cpal / embedded tiny PCM)"]
        Tray["System Tray (tray-icon + ksni on Linux)"]
    end

    subgraph Render["On-Demand Compact Overlay Renderer (Pure Rust)"]
        WheelWin["Radial Wheel Surface (~440x440 px)"]
        XhairWin["Crosshair Surface (~96x96 px, Click-Through)"]
        Skia["tiny-skia (SIMD 2D Vector) + resvg + cosmic-text"]
        Blit["Native Surface Blitter (softbuffer / Win32 Layered / macOS CALayer / Wayland wlr-layer-shell)"]
    end

    subgraph Studio["Transient Sub-Process (0 MB when closed)"]
        Editor["Orbitz Studio GUI (orbitz --studio)"]
    end

    OS_Input --> Bus
    Bus --> FSM
    Config --> FSM
    Config --> Render
    FSM --> Action
    FSM --> Audio
    FSM --> WheelWin
    Action --> XhairWin
    Tray --> Config
    Tray -. "Spawn / Exit" .-> Editor
    Editor -- "Write orbitz.toml" --> Config
    WheelWin --> Skia
    XhairWin --> Skia
    Skia --> Blit
```

### 6.2 State Machine Gestur Radial Menu

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Arming : Trigger Pressed (record origin x0, y0 & t0)

    Arming --> ExpertFlick : Trigger Released & dt < 140ms & dist > 45px
    Arming --> Idle : Trigger Released & dist <= deadzone (Cancel)
    Arming --> WheelOpen : dt >= 45ms OR dist > deadzone

    WheelOpen --> WheelOpen : Pointer Move (update angle, spring target, SFX tick)
    WheelOpen --> SubOrbitOpen : Enter Sub-Orbit Sector & (dist > outer_threshold OR dwell > 180ms)
    WheelOpen --> ExecuteAction : Trigger Released (Hold Mode) / Left Click (Toggle Mode) & dist > deadzone
    WheelOpen --> Idle : Trigger Released inside Deadzone OR Esc / Right Click

    SubOrbitOpen --> WheelOpen : Return to Center Hub
    SubOrbitOpen --> ExecuteAction : Trigger Released / Left Click & dist > deadzone
    SubOrbitOpen --> Idle : Esc / Right Click

    ExpertFlick --> ExecuteAction : Render 140ms Marking Trail
    ExecuteAction --> Idle : Dispatch Action (non-blocking) & 55ms Snap-Close
```

### 6.3 Matriks Platform Abstraction Layer (HAL) — Kompatibilitas Penuh Win / Linux / macOS v0.1.0

Agar v0.1.0 benar-benar berfungsi solid di ketiga sistem operasi tanpa "setengah matang", berikut kontrak implementasi tiap OS di dalam modul `orbitz-platform`:

| Komponen | **Windows (10/11)** | **macOS (13+)** | **Linux — X11** | **Linux — Wayland** |
| :--- | :--- | :--- | :--- | :--- |
| **Global Input Hook (Keyboard + Mouse4/5)** | Win32 `SetWindowsHookExW` (`WH_MOUSE_LL` + `WH_KEYBOARD_LL`) di thread khusus dengan *lock-free channel* (hook kembali < 0.1 ms agar tidak delay kursor). Mendukung `XBUTTON1`/`XBUTTON2` native. | `CGEventTapCreate` (kCGSessionEventTap) untuk keyboard & `otherMouseDown/Up` (`buttonNumber` 3 & 4 untuk Mouse4/5). Onboarding wizard otomatis memeriksa `AXIsProcessTrusted` untuk izin *Accessibility*. | `XInput2` / `XRecord` (atau `rdev` custom wrapper) mendukung button codes 8 & 9 (`Mouse4`/`Mouse5`) serta global keyboard. | **Strategi Dual-Track:** 1) XDG `GlobalShortcuts` Portal (`ashpd`) untuk hotkey keyboard; 2) IPC ultra-cepat (`orbitz trigger`) untuk keybind compositor (Hyprland/Sway/KDE/GNOME) + dukungan opsional baca `/dev/input` (`evdev`, jika user di grup `input`) untuk Mouse4/5 native. |
| **Overlay Window & Click-Through** | Win32 Layered Window (`WS_EX_LAYERED \| WS_EX_TRANSPARENT \| WS_EX_TOPMOST \| WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW`) + `UpdateLayeredWindow` (per-pixel alpha presisi, zero focus steal). | `NSPanel` (`NSWindowStyleMaskNonactivatingPanel`), `level = NSStatusWindowLevel` / `NSScreenSaverWindowLevel`, `ignoresMouseEvents = true` (crosshair), `collectionBehavior = CanJoinAllSpaces \| FullScreenAuxiliary`. Bundle `Info.plist` memakai `LSUIElement = true` (tanpa ikon Dock). | `winit` / X11 `OverrideRedirect` + `NET_WM_STATE_ABOVE` + `XShape` (`ShapeInput` kosong untuk click-through) + 32-bit ARGB visual. | `smithay-client-toolkit` menggunakan protokol **`zwlr_layer_shell_v1`** (`Layer::Overlay`, `KeyboardInteractivity::None`, `wl_region` kosong untuk crosshair click-through) pada wlroots & KDE Plasma KWin. Fallback XWayland / companion helper untuk GNOME Mutter. |
| **Posisi Kursor Global** | `GetCursorPos` + `MonitorFromPoint` (DPI-aware `PerMonitorV2`). | `CGEventGetLocation` / `NSEvent::mouseLocation` + `NSScreen` bounds. | `XQueryPointer` + RandR monitor geometry. | Posisi pointer dibaca langsung dari `wl_pointer::Event::Enter` pada permukaan overlay transparan saat trigger (atau IPC compositor seperti `hyprctl cursorpos` pada Hyprland), sehingga menu tetap muncul tepat di kursor! |
| **Auto-Paste & Clipboard** | `arboard` + Win32 `SendInput` (`Ctrl+V`). | `arboard` + `CGEventPost` (`Cmd+V`). | `arboard` + `XTest` (`Ctrl+V`). | `arboard` (`wayland-data-control`) + `enigo` / `virtual-keyboard` protocol (`Ctrl+V`). |
| **System Tray** | `tray-icon` (Win32 `Shell_NotifyIcon`, auto-recover saat Explorer restart). | `tray-icon` (`NSStatusItem` di Menu Bar, harus di main thread). | `tray-icon` dengan fitur **`ksni`** (pure Rust D-Bus, **tanpa ketergantungan GTK 3**!). | `tray-icon` dengan fitur **`ksni`** (StatusNotifierItem native untuk KDE, Hyprland/Waybar, Sway, GNOME AppIndicator). |

### 6.4 Rekomendasi Stack Crates & Struktur Cargo Workspace

Memecah project menjadi **Cargo Workspace** menjaga kompilasi cepat, batas abstraksi OS bersih, dan pengujian unit berjalan tanpa GUI:

```text
orbitz/
├── Cargo.toml                  # Workspace root
├── assets/
│   ├── fonts/                  # Subsetted Chakra Petch + JetBrains Mono (< 80 KB)
│   ├── icons/                  # Paket ikon SVG monokrom tajam (24–32 ikon dasar)
│   └── themes/                 # Preset tema bawaan (astral-01, solar-ink, astrolabe)
├── crates/
│   ├── orbitz-core/            # Pure logic (no OS deps): Gesture FSM, geometry, spring math, config schema
│   ├── orbitz-platform/        # OS HAL: input hooks, overlay windowing, IPC socket, auto-start, clipboard/paste
│   ├── orbitz-render/          # tiny-skia + resvg + ab_glyph/cosmic-text: Radial Wheel & Crosshair vector engine
│   ├── orbitz-audio/           # Ultra-light procedural/embedded Micro-SFX (cpal / rodio minimal)
│   ├── orbitz-studio/          # Transient visual editor UI (egui/eframe, hanya dimuat saat --studio)
│   └── orbitz-app/             # Binary utama: CLI parser, daemon orchestrator, system tray
└── docs/
    └── wayland-setup.md        # Panduan singkat integrasi compositor (Hyprland, Sway, KDE, GNOME)
```

**Ringkasan Crates Inti yang Direkomendasikan:**
- **Rendering Vektor & Teks:** `tiny-skia` (SIMD CPU 2D), `resvg` + `usvg` (ikon & custom SVG crosshair), `ab_glyph` atau `fontdue` (rasterisasi font super ringan < 1 MB dibanding stack text shaping berat), `image` (decoder PNG minimal untuk custom crosshair).
- **Windowing & Blitting:** `winit` + `softbuffer` (dengan modul native tipis `windows` / `objc2` / `smithay-client-toolkit` / `x11rb` untuk fitur *non-activating*, *click-through*, dan *layer-shell*).
- **Input & Automasi:** Native OS hook modul (`windows`, `core-graphics`, `x11rb`, `evdev` opsional) + `arboard` (clipboard) + `enigo` (simulasi key/media/paste) + `open` (launch URL/file).
- **Config & Lifecycle:** `serde` + `toml` + `notify` (hot-reload `orbitz.toml`) + `directories` (jalur config standar OS) + `tray-icon` (dengan `ksni` di Linux) + `muda` (menu tray) + `interprocess` (named pipe / Unix domain socket untuk CLI IPC & single-instance lock).
- **Audio Micro-SFX:** `cpal` dengan synthesizer PCM prosedural mini (atau WAV tertanam) yang membuka stream audio secara *on-demand* dan melepasnya saat idle agar 0% overhead.

---

## 7. Skema Konfigurasi (`orbitz.toml`)

Desain konfigurasi yang bersih, mudah dibaca manusia, dan mudah dibagikan (*shareable*):

```toml
schema_version = 1

[general]
theme = "astral-01"              # "astral-01" | "solar-ink" | "astrolabe"
trigger = "Mouse4"               # "Mouse4" | "Mouse5" | "Alt+Q" | "Ctrl+Space"
mode = "hold"                    # "hold" | "toggle"
start_at_login = false
sfx_enabled = true
sfx_volume = 0.35                # 0.0 - 1.0

[wheel]
radius_inner = 34                # Deadzone radius (logical px)
radius_outer = 132               # Sector outer radius (logical px)
expert_flick_ms = 140            # Max duration for instant blind flick
expert_flick_dist = 45           # Min distance for instant blind flick
show_telemetry_ring = true       # Rotating 15-deg compass hairline

[crosshair]
enabled = false
toggle_hotkey = "Alt+Shift+X"
active_preset = "tactical-cross"
monitor = "primary"              # "primary" | "cursor" | index (0, 1, ...)
offset_x = 0
offset_y = 0

[crosshair.presets.tactical-cross]
kind = "vector"
style = "cross"                  # "dot" | "cross" | "t_shape" | "bracket" | "chevron" | "astrolabe"
color = "#00FF9D"
opacity = 0.92
thickness = 2
length = 7
gap = 4
center_dot = true
center_dot_radius = 1
outline = true
outline_color = "#0D0F13"
outline_thickness = 1

[crosshair.presets.custom-dot]
kind = "image"
path = "crosshairs/my_reticle.svg"
scale = 1.0
opacity = 0.95

# --- Radial Menu Sectors (3 to 8 items per ring) ---

[[slices]]
label = "MEDIA"
icon = "music"
action = { type = "sub_orbit", slices = [
  { label = "PLAY/PAUSE", icon = "play", action = { type = "media", cmd = "play_pause" } },
  { label = "NEXT", icon = "skip-forward", action = { type = "media", cmd = "next" } },
  { label = "PREV", icon = "skip-back", action = { type = "media", cmd = "prev" } },
  { label = "MUTE", icon = "volume-x", action = { type = "media", cmd = "mute" } },
] }

[[slices]]
label = "CROSSHAIR"
icon = "crosshair"
action = { type = "crosshair", cmd = "toggle" }

[[slices]]
label = "NEXT XHAIR"
icon = "refresh"
action = { type = "crosshair", cmd = "next_preset" }

[[slices]]
label = "EMAIL SIG"
icon = "clipboard"
action = { type = "paste_snippet", text = "Terima kasih,\nSalam hangat.", restore_clipboard = true }

[[slices]]
label = "TERMINAL"
icon = "terminal"
action = { type = "launch_app", command = "wt" }

[[slices]]
label = "MUTE MIC"
icon = "mic-off"
action = { type = "hotkey", keys = ["Ctrl", "Shift", "M"] }
```

---

## 8. Keamanan, Privasi & Anti-Cheat Safety

1. **100% Lokal & Offline:** Tidak ada panggilan jaringan, tidak ada telemetri, tidak ada akun/login.
2. **Privasi Input Hook:** Listener keyboard/mouse **tidak pernah menyimpan, mencatat ke disk, atau mengirim** riwayat penekanan tombol pengguna; seluruh event di luar tombol trigger langsung dibuang di memori.
3. **Anti-Cheat Safety:** Orbitz **tidak pernah melakukan** *DLL injection*, pembacaan memori proses game, atau *DirectX/Vulkan/OpenGL Present hooking*. Overlay murni menggunakan fasilitas compositing standar OS sehingga aman digunakan bersama game kompetitif pada mode *Borderless Windowed*.
4. **Konfirmasi Eksekusi Skrip:** Aksi bertipe `shell` yang berasal dari file `orbitz.toml` hasil impor pihak ketiga wajib ditandai peringatan saat pertama kali dimuat (mencegah eksekusi perintah berbahaya tanpa sengaja).

---

## 9. Acceptance Criteria & QA Matrix (v0.1.0)

Rilis **v0.1.0** dinyatakan siap jika seluruh kriteria berikut lulus pada **Windows 11, macOS (Apple Silicon/Intel), dan Linux (X11 + minimal 1 Wayland compositor seperti Hyprland/KDE)**:

1. **Performa & Memori:**
   - [ ] RAM idle (tray aktif, crosshair off) ≤ 15 MB RSS di ketiga OS.
   - [ ] RAM saat crosshair aktif ≤ 18 MB RSS dengan CPU usage ≤ 0.2%.
   - [ ] Membuka lalu menutup `Orbitz Studio` mengembalikan total RAM aplikasi ke tingkat idle semula (< 15 MB).
   - [ ] Animasi radial wheel berjalan halus ≥ 60 FPS (target 120/144 FPS pada monitor high-refresh) tanpa frame drop saat hover cepat.
2. **Ergonomi & Fungsionalitas:**
   - [ ] *Expert Flick* (< 140 ms) berhasil mengeksekusi aksi tanpa menunggu animasi selesai.
   - [ ] Melepas tombol di dalam deadzone selalu membatalkan aksi (0 *false positive*).
   - [ ] Memicu menu tepat di pojok (0,0) atau sudut kanan bawah layar tetap menampilkan seluruh radial wheel tanpa terpotong.
   - [ ] `paste_snippet` menempel teks tepat ke jendela yang sedang fokus (tanpa mencuri fokus) dan mengembalikan clipboard sebelumnya.
   - [ ] Crosshair 100% *click-through* (klik menembus sempurna ke game/aplikasi di bawahnya) dan garis tetap tajam pada scaling 100%, 125%, 150%, dan 200%.
3. **Cross-Platform & Resiliensi:**
   - [ ] Single-instance lock: menjalankan `orbitz` kedua kalinya tidak menduplikasi daemon/tray.
   - [ ] Sintaks `orbitz.toml` yang rusak tidak membuat daemon crash (fallback ke config valid terakhir + notifikasi jelas).
   - [ ] Di macOS tanpa izin *Accessibility*, Orbitz menampilkan panduan langkah-demi-langkah singkat alih-alih diam/gagal senyap.
   - [ ] Di Linux Wayland, `orbitz trigger` dan `orbitz crosshair toggle` berfungsi penuh via IPC + `zwlr_layer_shell_v1`.

---

## 10. Roadmap & Manajemen Risiko

### 10.1 Roadmap Rilis
- **`v0.1.0` — Core Cross-Platform Launch (Target Saat Ini):**
  - Core Daemon + Marking Menu FSM + 1-Level Sub-Wheel
  - Signature Theme `ASTRAL-01` + `SOLAR-INK` + `ASTROLABE` + Micro-SFX
  - Full Action Engine (App, URL, Auto-Paste, Media, Hotkey, Shell, Crosshair)
  - Vector + PNG/SVG Crosshair Overlay (Click-through, pixel-snapped)
  - `orbitz.toml` Hot-Reload + Transient `Orbitz Studio` Visual Editor
  - Parity Windows, macOS, Linux (X11 + Wayland Layer-Shell/IPC)
- **`v0.2.0` — Smart Context & Rich HUD:**
  - **Context-Aware Auto-Profiles:** Wheel otomatis berganti sesuai aplikasi/game yang sedang aktif (*Coding*, *Gaming*, *Design*, *Browser*).
  - **Live Media Telemetry Arc:** Judul lagu & progress bar tipis mengorbit di tepi cincin saat membuka sub-wheel Media.
  - **Nested Orbits Multi-Level** (kedalaman > 2 level) & ekspor/impor paket tema + profil (`.orbitz-pack`).
- **`v0.3.0` — Power Extensibility:**
  - **Dynamic Crosshair States:** Opsi menyembunyikan/mengecilkan crosshair saat tombol klik kanan (ADS) ditahan.
  - **Lightweight Scripting / Plugin Hooks** untuk aksi kustom lanjutan.

### 10.2 Risiko Teknis & Mitigasi

| Risiko | Dampak | Strategi Mitigasi |
| :--- | :--- | :--- |
| **Linux Wayland memblokir global mouse hook & koordinat kursor** | Trigger Mouse4/5 tidak otomatis jalan di semua compositor Wayland | Sediakan jalur resmi `orbitz trigger` (IPC < 2 ms) + `zwlr_layer_shell_v1` + panduan 3-baris untuk Hyprland/Sway/KDE/GNOME, serta mode opsional `evdev` untuk pengguna yang mengaktifkan grup `input`. |
| **macOS memblokir `Mouse4/Mouse5` di beberapa driver mouse** | Tombol samping mouse tidak terdeteksi di macOS | Tangkap `kCGEventOtherMouseDown` untuk button 3 & 4 secara native, sekaligus sediakan fallback default `Option + Q` dan pencatatan kode tombol langsung di `Orbitz Studio`. |
| **Windows Low-Level Hook (`WH_MOUSE_LL`) timeout jika terblokir** | Windows akan mencopot hook otomatis & kursor terasa lag | Callback hook dilarang melakukan alokasi/IO/render; hanya push struct 16-byte ke *lock-free ring buffer* dan langsung return `CallNextHookEx`. |
| **Per-pixel transparency software rendering bervariasi di OS** | Latar belakang hitam kotak saat render `tiny-skia` | Gunakan *premultiplied alpha* RGBA + native compositor surface (`UpdateLayeredWindow` di Win32, `CALayer` transparan di macOS, `ARGB8888` `wl_shm` di Wayland, 32-bit visual di X11). |
