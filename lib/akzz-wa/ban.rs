//! Penjaga kirim saat WhatsApp membatasi akun.
//!
//! Dua status berbeda dengan konsekuensi berbeda:
//! - ban sementara (`<failure reason="402">`) → berhenti kirim total sampai
//!   `expire` habis; retry saat masih banned hanya menaikkan restriction.
//! - reach-out timelock (`463`) → hanya chat yang sudah pernah mengirim ke bot
//!   yang boleh dibalas. Kontak dingin ditahan.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Inner {
    banned_until: Option<Instant>,
    restricted: bool,
    seen: HashSet<String>,
}

#[derive(Default)]
pub struct BanState {
    inner: Mutex<Inner>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl BanState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_temporary_ban(&self, expire: Duration, now: Instant) {
        lock(&self.inner).banned_until = Some(now + expire);
    }

    pub fn on_reachout(&self, is_active: Option<bool>) {
        if let Some(aktif) = is_active {
            lock(&self.inner).restricted = aktif;
        }
    }

    pub fn note_inbound(&self, chat: &str) {
        lock(&self.inner).seen.insert(chat.to_string());
    }

    pub fn temporary_ban_active(&self, now: Instant) -> bool {
        lock(&self.inner)
            .banned_until
            .is_some_and(|until| now < until)
    }

    pub fn restricted(&self) -> bool {
        lock(&self.inner).restricted
    }

    pub fn may_send(&self, chat: &str, now: Instant) -> bool {
        let inner = lock(&self.inner);
        if inner.banned_until.is_some_and(|until| now < until) {
            return false;
        }
        if inner.restricted && !inner.seen.contains(chat) {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ban_sementara_menahan_semua_kiriman_sampai_expire() {
        let t0 = Instant::now();
        let b = BanState::new();
        b.note_inbound("6281@s.whatsapp.net");
        b.on_temporary_ban(Duration::from_secs(60), t0);
        assert!(!b.may_send("6281@s.whatsapp.net", t0));
        assert!(!b.may_send("6281@s.whatsapp.net", t0 + Duration::from_secs(59)));
        assert!(b.may_send("6281@s.whatsapp.net", t0 + Duration::from_secs(60)));
        assert!(!b.temporary_ban_active(t0 + Duration::from_secs(60)));
    }

    #[test]
    fn reachout_hanya_menahan_chat_yang_belum_pernah_masuk() {
        let t0 = Instant::now();
        let b = BanState::new();
        b.on_reachout(Some(true));
        assert!(
            !b.may_send("6281@s.whatsapp.net", t0),
            "kontak dingin ditahan"
        );
        b.note_inbound("6281@s.whatsapp.net");
        assert!(
            b.may_send("6281@s.whatsapp.net", t0),
            "chat lama tetap boleh"
        );
        assert!(!b.may_send("6282@s.whatsapp.net", t0));
    }

    #[test]
    fn reachout_selesai_melepas_semua() {
        let t0 = Instant::now();
        let b = BanState::new();
        b.on_reachout(Some(true));
        assert!(!b.may_send("6282@s.whatsapp.net", t0));
        b.on_reachout(Some(false));
        assert!(b.may_send("6282@s.whatsapp.net", t0));
    }

    #[test]
    fn reachout_tanpa_status_tidak_mengubah_apa_pun() {
        let b = BanState::new();
        b.on_reachout(Some(true));
        b.on_reachout(None);
        assert!(b.restricted());
    }
}
