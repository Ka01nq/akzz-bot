//! Bukti bahwa `.menu` benar-benar terkirim sebagai KARTU native-flow.
//!
//! `tests/live_route.rs` membuktikan command mencapai plugin sungguhan.
//! Test ini melanjutkan dari situ: balasan `.menu` harus sampai ke WA sebagai
//! `listMessage` (sistem list terbaru) plus node `<biz><list/></biz>` — bukan
//! `interactiveMessage` native-flow dan bukan teks biasa. Tanpa node `<list>`,
//! server menolak 405 atau klien tidak merender daftarnya.
//!
//! Batas: `MessageSender` di sini tiruan, jadi soket WA belum tersentuh.
//! Yang terbukti: pipeline merakit kartu native-flow yang benar dan
//! mengirimnya ke chat asal.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use oktz_router::command::ParseOptions;
use oktz_store::json_store::JsonStore;
use oktz_wa::{
    ImOneof, InboundMessage, Jid, Message, MessageInfo, MessageSender, MessageSource, Node,
    Outcome, Pipeline, SendBox, StoreContext,
};

// Tanpa rujukan ini `oktz_plugins` tidak ter-link ke binari test dan
// `find("menu")` mengembalikan `None` — bukan karena pluginnya hilang, tapi
// karena tidak ada yang mendaftarkannya.
const _: fn() = || {
    let _ = oktz_plugins::main::menu::menu;
};

const CHAT: &str = "628111@s.whatsapp.net";
const BOT: &str = "628999@s.whatsapp.net";

static SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Recorder {
    terkirim: Mutex<Vec<(String, Message, Vec<Node>)>>,
}

impl MessageSender for Recorder {
    fn send(&self, to: &str, message: Message, extra_nodes: Vec<Node>) -> SendBox<'_> {
        self.terkirim
            .lock()
            .unwrap()
            .push((to.to_string(), message, extra_nodes));
        Box::pin(async { Ok(()) })
    }
}

fn store_kosong() -> Arc<JsonStore> {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("oktz-menu-card-{n}.json"));
    std::fs::write(&p, r#"{"settings":{},"users":{}}"#).unwrap();
    Arc::new(JsonStore::open(&p).unwrap())
}

/// Config seperti produksi: nama bot terisi dan nomor owner ada — tanpa
/// nomor owner, tombol "Owner Kami" jadi `quick_reply` (bukan `cta_url`).
fn config_produksi() -> oktz_plugin_api::config::Runtime {
    oktz_plugin_api::config::Runtime {
        bot: oktz_plugin_api::config::BotInfo {
            name: "Oktz Bot".into(),
            version: "3.3.1".into(),
            developer: "Zann".into(),
            website: String::new(),
        },
        owner: oktz_plugin_api::config::Owner {
            name: "Oktz".into(),
            number: vec!["6285608953677".into()],
        },
        ..Default::default()
    }
}

fn inbound(body: &str) -> InboundMessage {
    InboundMessage::builder()
        .message({
            let mut msg = Message::default();
            msg.conversation = Some(body.to_string());
            Arc::new(msg)
        })
        .info({
            let mut info = MessageInfo::default();
            let mut source = MessageSource::default();
            source.chat = CHAT.parse::<Jid>().unwrap();
            source.sender = CHAT.parse::<Jid>().unwrap();
            source.is_from_me = false;
            source.is_group = false;
            info.source = source;
            info.id = "M1".to_string().into();
            Arc::new(info)
        })
        .build()
}

#[tokio::test]
async fn menu_dikirim_sebagai_list_message_dengan_node_biz() {
    let rec = Arc::new(Recorder::default());
    let p = Pipeline::new(
        StoreContext::new(store_kosong()),
        rec.clone(),
        BOT,
        ParseOptions::default(),
    )
    .with_config(config_produksi());

    let out = p.process(&inbound(".menu"), 1_000).await.unwrap();
    assert_eq!(out, Outcome::Sent, ".menu harus dibalas");

    let terkirim = rec.terkirim.lock().unwrap().clone();
    assert_eq!(terkirim.len(), 2, "kartu gambar+cepat lalu list");

    // Kartu pertama: native-flow (gambar header + LTO + quick_reply) — bagian
    // yang memang dirender klien. `quick_reply` aman, beda dari `single_select`.
    let (chat, cepat, cepat_node) = &terkirim[0];
    assert_eq!(chat, CHAT, "balasan harus dikirim ke chat asal");
    assert!(
        cepat_node.is_empty(),
        "biz native-flow auto: {cepat_node:?}"
    );
    let view = cepat
        .view_once_message
        .as_option()
        .expect("kartu quick_reply dibungkus viewOnceMessage");
    let inner = view.message.as_option().expect("isi viewOnceMessage");
    let im = inner
        .interactive_message
        .as_option()
        .expect("interactiveMessage");
    let body = im
        .body
        .as_option()
        .and_then(|b| b.text.clone())
        .unwrap_or_default();
    assert!(body.contains("Hello Brother"), "body kartu: {body}");
    assert!(body.contains("BOT INFORMATION"), "body kartu: {body}");
    let Some(ImOneof::NativeFlowMessage(native)) = im.interactive_message.as_ref() else {
        panic!("harus native flow");
    };
    let aksi: Vec<&str> = native
        .buttons
        .iter()
        .map(|b| b.name.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(aksi, vec!["quick_reply", "quick_reply"], "{aksi:?}");
    let cepat_id: Vec<String> = native
        .buttons
        .iter()
        .map(|b| {
            let p: serde_json::Value =
                serde_json::from_str(b.button_params_json.as_deref().unwrap_or("{}")).unwrap();
            p["id"].as_str().unwrap_or("").to_string()
        })
        .collect();
    assert_eq!(cepat_id, vec![".owner", ".allmenu"], "{cepat_id:?}");

    // Kartu kedua: `listMessage` + node biz list (bisa diklik di WA Business).
    let (_, pesan, node) = &terkirim[1];
    assert_eq!(node.len(), 1, "node biz list: {node:?}");
    assert_eq!(node[0].tag, "biz");
    assert!(pesan.view_once_message.as_option().is_none());
    assert!(pesan.interactive_message.as_option().is_none());
    let list = pesan.list_message.as_option().expect("listMessage");
    assert_eq!(list.title.as_deref(), Some("🍃 List Menu"));
    assert!(
        list.description.as_deref().unwrap_or_default().is_empty(),
        "teks pindah ke kartu gambar"
    );

    let ids: Vec<&str> = list
        .sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .filter_map(|r| r.row_id.as_deref())
        .collect();
    assert!(ids.len() > 10, "semua kategori harus ikut: {ids:?}");
    assert!(!ids.contains(&".owner"), "Owner bukan baris list");
    assert!(!ids.contains(&".allmenu"), "Allmenu bukan baris list");
}
