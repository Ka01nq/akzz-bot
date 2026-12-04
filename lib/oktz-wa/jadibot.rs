//! Manajer koneksi WhatsApp tambahan (jadibot) di dalam satu proses.

use crate::pipeline::StoreContext;
use oktz_store::turso::TursoStore;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const RESERVATION_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Penolakan {
    LimitGlobal,
    LimitPerUser,
    NomorBentrok,
    BukanPremium,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoJadibot {
    pub owner: String,
    pub number: String,
    pub scope: String,
    pub online: bool,
    pub uptime_secs: u64,
}

#[derive(Default)]
struct State {
    reservasi: HashMap<String, Instant>,
    kunci_nomor: HashMap<String, Instant>,
}

pub struct JadibotManager {
    #[allow(dead_code)]
    ctx: Arc<StoreContext>,
    #[allow(dead_code)]
    turso: Option<TursoStore>,
    limit_total: AtomicUsize,
    limit_per_user: usize,
    state: Mutex<State>,
}

fn env_usize(key: &str) -> Option<usize> {
    oktz_core::env::Env::get(key)?.trim().parse().ok()
}

impl JadibotManager {
    pub fn baru(ctx: Arc<StoreContext>, turso: Option<TursoStore>) -> Self {
        let settings = ctx.settings_entry();
        let limit_total = settings
            .get("jadibotLimits")
            .and_then(|l| l.get("total"))
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .or_else(|| env_usize("JADIBOT_MAX_TOTAL"))
            .unwrap_or(8);
        let limit_per_user = env_usize("JADIBOT_MAX_PER_USER").unwrap_or(2);
        Self {
            ctx,
            turso,
            limit_total: AtomicUsize::new(limit_total),
            limit_per_user,
            state: Mutex::new(State::default()),
        }
    }

    pub fn set_limit_total(&self, n: usize) {
        self.limit_total.store(n, Ordering::Relaxed);
    }

    pub fn limit_total(&self) -> usize {
        self.limit_total.load(Ordering::Relaxed)
    }

    pub fn reserve(&self, owner: &str, number: &str) -> Result<(), Penolakan> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        st.reservasi
            .retain(|_, mulai| now.duration_since(*mulai) < RESERVATION_TTL);
        st.kunci_nomor
            .retain(|_, mulai| now.duration_since(*mulai) < RESERVATION_TTL);
        if st.kunci_nomor.contains_key(number) {
            return Err(Penolakan::NomorBentrok);
        }
        let prefiks = format!("{owner}:");
        let milik = st
            .reservasi
            .keys()
            .filter(|k| k.starts_with(&prefiks))
            .count();
        if milik >= self.limit_per_user {
            return Err(Penolakan::LimitPerUser);
        }
        if milik == 0 && st.reservasi.len() >= self.limit_total() {
            return Err(Penolakan::LimitGlobal);
        }
        st.reservasi.insert(format!("{owner}:{number}"), now);
        st.kunci_nomor.insert(number.to_string(), now);
        Ok(())
    }

    pub fn lepas_reservation(&self, owner: &str, number: &str) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.reservasi.remove(&format!("{owner}:{number}"));
        st.kunci_nomor.remove(number);
    }

    pub fn info(&self, _owner: Option<&str>) -> Vec<InfoJadibot> {
        Vec::new()
    }
}

static MANAGER: OnceLock<Arc<JadibotManager>> = OnceLock::new();

pub fn pasang_manager(m: Arc<JadibotManager>) {
    let _ = MANAGER.set(m);
}

pub fn manager() -> Option<&'static Arc<JadibotManager>> {
    MANAGER.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oktz_store::json_store::JsonStore;

    fn manager_dengan_limit(limit: usize) -> JadibotManager {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("oktz-jadibot-{}-{n}.json", std::process::id()));
        let store = Arc::new(JsonStore::open(&path).unwrap());
        let m = JadibotManager::baru(Arc::new(StoreContext::new(store)), None);
        m.set_limit_total(limit);
        m
    }

    #[test]
    fn user_pertama_ditolak_saat_global_penuh() {
        let m = manager_dengan_limit(1);
        assert_eq!(m.reserve("6281", "6282"), Ok(()));
        assert_eq!(m.reserve("6282", "6283"), Err(Penolakan::LimitGlobal));
    }

    #[test]
    fn user_satu_sesi_boleh_nomor_kedua_saat_global_penuh() {
        let m = manager_dengan_limit(1);
        assert_eq!(m.reserve("6281", "6282"), Ok(()));
        assert_eq!(m.reserve("6281", "6283"), Ok(()));
    }

    #[test]
    fn user_tiga_sesi_ditolak() {
        let m = manager_dengan_limit(8);
        assert_eq!(m.reserve("6281", "6282"), Ok(()));
        assert_eq!(m.reserve("6281", "6283"), Ok(()));
        assert_eq!(m.reserve("6281", "6284"), Err(Penolakan::LimitPerUser));
    }

    #[test]
    fn nomor_sama_ditolak() {
        let m = manager_dengan_limit(8);
        assert_eq!(m.reserve("6281", "6282"), Ok(()));
        assert_eq!(m.reserve("6282", "6282"), Err(Penolakan::NomorBentrok));
    }

    #[test]
    fn reservation_kedaluwarsa_melepas_kunci_nomor() {
        let m = manager_dengan_limit(8);
        assert_eq!(m.reserve("6281", "6282"), Ok(()));

        let basi = Instant::now() - RESERVATION_TTL - Duration::from_secs(1);
        {
            let mut st = m.state.lock().unwrap_or_else(|e| e.into_inner());
            for mulai in st.reservasi.values_mut() {
                *mulai = basi;
            }
            for mulai in st.kunci_nomor.values_mut() {
                *mulai = basi;
            }
        }

        assert_eq!(m.reserve("6282", "6282"), Ok(()));
    }
}
