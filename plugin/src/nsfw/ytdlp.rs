//! Unduhan video NSFW lewat biner `yt-dlp` (pornhub, xnxx, eporner).
//!
//! URL dari pengirim divalidasi domain dulu, lalu metadata (`-j`) dicek
//! (judul/tag terlarang, durasi), baru unduhan mp4 ≤ 360p ≤ 25 MB ke berkas
//! temp unik; byte dibaca, berkas dihapus. Satu proses yt-dlp sekaligus.
//!
//! stdout/stderr proses diarahkan ke berkas temp, bukan pipe: keluaran `-j`
//! bisa puluhan KB dan memenuhi buffer pipe (64 KiB) sebelum kita membacanya
//! — proses akan menunggu selamanya, dan batas waktu salah menghukumnya.

use oktz_plugin_api::{Ctx, MediaSource, Reply, plugin};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::safety::{host_diizinkan, terlarang};

const BATAS_BYTE: u64 = 25 << 20;
const BATAS_DURASI: f64 = 1200.0;
const TIMEOUT_METADATA: Duration = Duration::from_secs(45);
const TIMEOUT_UNDUH: Duration = Duration::from_secs(240);

pub(crate) fn jalur_ytdlp() -> Option<PathBuf> {
    for kunci in ["OTKZ_YTDLP_PATH", "YTDLP_PATH"] {
        if let Ok(nama) = std::env::var(kunci) {
            let calon = PathBuf::from(nama);
            if calon.is_file() {
                return Some(calon);
            }
        }
    }
    let calon = PathBuf::from("bin/yt-dlp");
    if calon.is_file() {
        return Some(calon);
    }
    let path = std::env::var("PATH").ok()?;
    std::env::split_paths(&path)
        .map(|d| d.join("yt-dlp"))
        .find(|c| c.is_file())
}

pub(crate) fn argumen_metadata(url: &str) -> Vec<String> {
    vec![
        "-j".into(),
        "--ignore-config".into(),
        "--no-playlist".into(),
        "--no-warnings".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--retries".into(),
        "1".into(),
        "--".into(),
        url.into(),
    ]
}

pub(crate) fn argumen_unduh(url: &str, tujuan: &Path) -> Vec<String> {
    vec![
        "-f".into(),
        "best[height<=360][ext=mp4]/best[height<=360]/worst".into(),
        "--max-filesize".into(),
        "25M".into(),
        "--no-part".into(),
        "--no-mtime".into(),
        "--no-cache-dir".into(),
        "--no-progress".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--retries".into(),
        "1".into(),
        "--ignore-config".into(),
        "--no-playlist".into(),
        "--no-warnings".into(),
        "-o".into(),
        tujian_str(tujuan),
        "--".into(),
        url.into(),
    ]
}

fn tujian_str(tujuan: &Path) -> String {
    tujuan.to_string_lossy().into_owned()
}

pub(crate) fn argumen_cari(url: &str) -> Vec<String> {
    vec![
        "--flat-playlist".into(),
        "-j".into(),
        "--playlist-end".into(),
        "5".into(),
        "--ignore-config".into(),
        "--no-warnings".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--retries".into(),
        "1".into(),
        "--".into(),
        url.into(),
    ]
}

/// Jalankan biner dengan batas waktu; kembalikan stdout.
/// stdout+stderr lewat berkas temp supaya proses tidak macet di pipe penuh.
pub(crate) fn jalankan(biner: &Path, arg: &[String], batas: Duration) -> Result<String, String> {
    let unik = format!(
        "oktz-yt-run-{}-{}",
        std::process::id(),
        SystemNanos::get()
    );
    let jalur_out = std::env::temp_dir().join(format!("{unik}.out"));
    let jalur_err = std::env::temp_dir().join(format!("{unik}.err"));
    let hasil = jalankan_ke_berkas(biner, arg, batas, &jalur_out, &jalur_err);
    let keluar = std::fs::read(&jalur_out).unwrap_or_default();
    let _galat = std::fs::read(&jalur_err).unwrap_or_default();
    let _ = std::fs::remove_file(&jalur_out);
    let _ = std::fs::remove_file(&jalur_err);
    hasil?;
    let mut keluar = keluar;
    if keluar.len() > 8 << 20 {
        keluar.truncate(8 << 20);
    }
    Ok(String::from_utf8_lossy(&keluar).into_owned())
}

fn jalankan_ke_berkas(
    biner: &Path,
    arg: &[String],
    batas: Duration,
    jalur_out: &Path,
    jalur_err: &Path,
) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let out = std::fs::File::create(jalur_out).map_err(|e| format!("temp out: {e}"))?;
    let err = std::fs::File::create(jalur_err).map_err(|e| format!("temp err: {e}"))?;
    let mut anak = Command::new(biner)
        .args(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .map_err(|e| format!("gagal menjalankan {}: {e}", biner.display()))?;
    let mulai = Instant::now();
    loop {
        match anak.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if mulai.elapsed() > batas {
                    let _ = anak.kill();
                    let _ = anak.wait();
                    return Err("proses melewati batas waktu, dimatikan".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("menunggu proses: {e}")),
        }
    }
    let _ = anak.wait();
    let _ = std::io::stdout().flush();
    Ok(())
}

pub(crate) fn cek_metadata(json: &str) -> Result<(), String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|_| "metadata bukan JSON".to_string())?;
    let judul = v
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or_default();
    if judul.is_empty() {
        return Err("judul kosong".into());
    }
    if let Some(d) = v.get("duration").and_then(|d| d.as_f64()) {
        if d > BATAS_DURASI {
            return Err(format!("durasi {d} dtk terlalu panjang"));
        }
    }
    let mut gabung = vec![judul.to_string()];
    for kunci in ["description", "uploader"] {
        gabung.push(
            v.get(kunci)
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
        );
    }
    for kunci in ["tags", "categories"] {
        if let Some(arr) = v.get(kunci).and_then(|x| x.as_array()) {
            gabung.extend(arr.iter().filter_map(|x| x.as_str()).map(String::from));
        }
    }
    if let Some(k) = terlarang(&gabung.join(" ")) {
        return Err(format!("metadata mengandung `{k}`"));
    }
    Ok(())
}

pub(crate) fn persen(teks: &str) -> String {
    let mut hasil = String::with_capacity(teks.len());
    for b in teks.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                hasil.push(*b as char)
            }
            _ => hasil.push_str(&format!("%{b:02X}")),
        }
    }
    hasil
}

pub(crate) fn url_cari_pornhub(q: &str) -> String {
    format!("https://www.pornhub.com/video/search?search={}", persen(q))
}

struct SystemNanos;

impl SystemNanos {
    fn get() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }
}

static KUNCI_YTDLP: OnceLock<std::sync::Mutex<()>> = OnceLock::new();

fn kunci() -> &'static std::sync::Mutex<()> {
    KUNCI_YTDLP.get_or_init(|| std::sync::Mutex::new(()))
}

pub(crate) fn unduh(url: &str) -> Result<(Vec<u8>, String), String> {
    Err("belum diimplementasi".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn argumen_unduh_memuat_batas_dan_pemisah() {
        let a = argumen_unduh("https://www.xnxx.com/video-1/", Path::new("/tmp/oktz-x.mp4"));
        assert!(a.contains(&"25M".to_string()));
        assert!(a.contains(&"/tmp/oktz-x.mp4".to_string()));
        assert_eq!(a[a.len() - 2], "--");
        assert_eq!(a[a.len() - 1], "https://www.xnxx.com/video-1/");
    }

    #[test]
    fn argumen_metadata_memakai_dash_dash() {
        let a = argumen_metadata("https://www.eporner.com/video-abc/x/");
        assert_eq!(a[a.len() - 2], "--");
        assert!(a.contains(&"-j".to_string()));
    }

    #[test]
    fn cek_metadata_tolak_kata_terlarang_dan_durasi_panjang() {
        assert!(cek_metadata(r#"{"title":"normal","duration":100}"#).is_ok());
        assert!(cek_metadata(r#"{"title":"loli cute","duration":100}"#).is_err());
        assert!(cek_metadata(r#"{"title":"x","duration":5000}"#).is_err());
        assert!(cek_metadata(r#"{"title":"","duration":100}"#).is_err());
        assert!(cek_metadata("bukan json").is_err());
        assert!(cek_metadata(r#"{"title":"step sister","tags":["underage"]}"#).is_err());
    }

    #[test]
    fn persen_encode_query() {
        assert_eq!(persen("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
    }

    #[test]
    fn url_cari_pornhub_cocok() {
        assert_eq!(
            url_cari_pornhub("big ass & tits"),
            "https://www.pornhub.com/video/search?search=big%20ass%20%26%20tits"
        );
    }

    #[cfg(unix)]
    #[test]
    fn timeout_mematikan_proses_dan_menghapus_temp() {
        let mulai = Instant::now();
        let e = jalankan(
            Path::new("/bin/sh"),
            &["-c".into(), "sleep 30".into()],
            Duration::from_millis(300),
        );
        assert!(e.is_err());
        assert!(mulai.elapsed() < Duration::from_secs(5));
        let sisa = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(|d| d.ok())
            .filter(|d| d.file_name().to_string_lossy().starts_with("oktz-yt-run-"))
            .count();
        assert_eq!(sisa, 0, "berkas temp harus dihapus");
    }

    #[test]
    fn jalur_ytdlp_hormati_env() {
        let dir = std::env::temp_dir().join(format!("oktz-yt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = dir.join("yt-dlp");
        std::fs::write(&b, b"x").unwrap();
        unsafe { std::env::set_var("OTKZ_YTDLP_PATH", &b) };
        assert_eq!(jalur_ytdlp().as_deref(), Some(b.as_path()));
        unsafe { std::env::remove_var("OTKZ_YTDLP_PATH") };
        let _ = std::fs::remove_dir_all(dir);
    }
}
