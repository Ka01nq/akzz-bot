# V16 Menu Buttons Sejajar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** V16 menu mengirim legacy `buttonsMessage` dengan dua tombol sejajar (kiri daftar menu, kanan Owner) seperti `Rubby-MD/plugins/main/menu.js`.

**Architecture:** Jenis Reply baru membawa `Kartu` yang sudah ada + vektor `TombolLegacy` + thumbnail JPEG mentah. `render_reply` merakit wire `buttonsMessage` langsung (tanpa upload CDN karena thumbnail disisipkan sebagai `jpegThumbnail`), lalu mengirim lewat jalur `Rendered::wire` + node `biz`. `Reply::Interactive` dan plugin lain tidak berubah.

**Tech Stack:** Rust 2024, `serde_json`, `whatsapp-rust`/`waproto` (buffa), crate `oktz-plugin-api` + `oktz-wa` + `oktz-plugins`.

**Spec:** `docs/superpowers/specs/2026-11-30-rubby-v16-side-by-side-buttons-design.md`

## Global Constraints

- Tanpa dependency baru; diff kecil dan terfokus.
- `cargo fmt`, `cargo clippy --release --all-targets`, `cargo check` sebelum push. Build release/test penuh di CI, bukan lokal.
- Identitas commit author DAN committer: `OktzO <oktznih@outlook.com>`. Aktifkan `git config core.hooksPath .githooks` sekali per workspace.
- Commit lokal boleh tiap task; push + tag `v*` + verifikasi Release hanya setelah semua task selesai (aturan `AGENTS.md`).
- Jangan commit secret / sesi WhatsApp.
- Nama wire tetap persis: `single_select`, `.menu all`, `.owner`; tombol urut kiri→kanan.

## Review Focus

- Aset `foto` hilang → V16 tetap mengirim kartu, thumbnail `None`, tanpa panic. Test: `menu.rs`, `varian_rubby_tanpa_aset_tetap_kartu`.
- Pemanggil non-owner → semua kategori tetap tampil (perilaku Rubby, termasuk `owner`). Test: `menu.rs`, `varian_rubby_non_owner_tetap_menampilkan_owner`.
- Argumen `tools` / `all` → footer berisi seksi itu / total, bukan fallback. Test: `menu.rs`, dua test lama yang dimodifikasi.
- `limited_time_offer` hanya dilepas dari V16; varian 3 masih membawa params native flow. Test: `menu.rs`, `varian_tiga_menghasilkan_kartu_dengan_tombol` (existing).
- Mention + quote order masuk `contextInfo` wire. Test: `pipeline.rs`, `buttons_legacy_menyisipkan_mention_dan_quote_order`.

---

### Task 1: `TombolLegacy` dan `Reply::ButtonsLegacy`

**Files:**
- Modify: `lib/oktz-plugin-api/kartu.rs` (dekat `Tombol`, ~140-226; tests ~520)
- Modify: `lib/oktz-plugin-api/registry.rs` (enum `Reply` ~264, `is_none` ~863, `text_body` ~953, `impl Reply` ~397, tests ~2129)

**Interfaces:**
- Produces: `TombolLegacy { display_text: String, button_id: String, flow: Option<(AksiTombol, Params)> }`, `TombolLegacy::balas_cepat(display, id)`, `TombolLegacy::alur(display, id, aksi, params)`, `Reply::ButtonsLegacy { kartu: Box<Kartu>, buttons: Vec<TombolLegacy>, thumbnail: Option<Vec<u8>> }`, `Reply::buttons_legacy(body)`, `Reply::with_legacy_button(button)`, `Reply::with_legacy_thumbnail(bytes)`.
- Consumes: `Kartu`, `AksiTombol`, `Params` yang sudah ada.

- [ ] **Step 1: Tulis failing test konstruktor tombol** di `lib/oktz-plugin-api/kartu.rs`:
  `tombol_legacy_menyimpan_flow_dan_balas_cepat` — `alur("ᴘɪʟɪʜ ᴍᴇɴᴜ", "menu", AksiTombol::PilihSatuan, serde_json::json!({"title":"x"}))` punya `display_text` persis, `button_id == "menu"`, `flow == Some((AksiTombol::PilihSatuan, Params::baru(json!({"title":"x"}))))`; `balas_cepat("👑 Owner", ".owner")` punya `flow == None`.

- [ ] **Step 2: Jalankan** `cargo test -p oktz-plugin-api tombol_legacy_menyimpan_flow_dan_balas_cepat` → FAIL (type tidak ada).

- [ ] **Step 3: Implementasi struct + dua konstruktor** di `kartu.rs`, turunan `Debug, Clone, PartialEq, Eq`, ekspor via `lib.rs` (`pub use kartu::{..., TombolLegacy}`).

- [ ] **Step 4: Tulis failing test reply** di `registry.rs`: `buttons_legacy_membawa_kartu_tombol_dan_thumbnail` — `Reply::buttons_legacy("Oktz Bot in here").with_footer("f").with_legacy_button(TombolLegacy::balas_cepat("Owner",".owner")).with_legacy_thumbnail(vec![1,2])` cocok dengan `Reply::ButtonsLegacy { .. }`, `is_none() == false`, `text_body() == Some("Oktz Bot in here")`, `kartu.footer == Some("f")`, `buttons.len() == 1`, `thumbnail == Some(vec![1,2])`.

- [ ] **Step 5: Jalankan** `cargo test -p oktz-plugin-api buttons_legacy_` → FAIL (variant tidak ada).

- [ ] **Step 6: Implementasi variant + tiga builder**; tambahkan cabang `false` di `is_none`, cabang `Some(kartu.body.as_str())` di `text_body`. `with_footer`/`with_header`/`with_context` tetap menulis `kartu` seperti `Interactive`.

- [ ] **Step 7: Jalankan** `cargo test -p oktz-plugin-api` → PASS.

- [ ] **Step 8: Commit lokal** `git add lib/oktz-plugin-api && git commit -m "feat: add legacy buttons reply type for Rubby menu"`.

### Task 2: Builder wire `buttonsMessage`

**Files:**
- Modify: `lib/oktz-wa/cards.rs` (setelah `kartu_to_message` ~130; tests ~290)

**Interfaces:**
- Consumes: `TombolLegacy`, `AksiTombol`, `Kartu`, `wa::ContextInfo`.
- Produces: `pub fn buttons_legacy_message(kartu: &Kartu, buttons: &[TombolLegacy], thumbnail: Option<&[u8]>, context: Option<wa::ContextInfo>) -> wa::Message`.

- [ ] **Step 1: Tulis failing test encode** di `cards.rs`: `buttons_legacy_wire_memiliki_dua_tombol_dan_header_location` — bangun `Kartu::baru("{bot} in here").footer("menu").header(KartuHeader::baru().judul("Oktz Bot").subjudul("https://oktzz.xyz"))`; tombol `alur("ᴘɪʟɪʜ ᴍᴇɴᴜ","menu",PilihSatuan,json!({"title":"ᴅᴀꜰᴛᴀʀ ᴍᴇɴᴜ","sections":[{"rows":[{"id":".menu all"}]}]}))` lalu `balas_cepat("👑 ᴏᴡɴᴇʀ",".owner")`; thumbnail `Some(&[1,2,3])`; context mention `628@s.whatsapp.net`. Assertion langsung pada field `msg.buttons_message.as_option().unwrap()`, plus `payload(&msg)` (helper encode yang sudah ada) mengandung string `.owner`: `content_text`, `footer_text`, `buttons.len()==2`, `buttons[0].r#type == Some(Type::RESPONSE)`, `buttons[0].native_flow_info.as_option().unwrap().name == "single_select"`, `params_json` mengandung `.menu all`, `buttons[1].native_flow_info.as_option().is_none()`, `header_type == Some(HeaderType::LOCATION)`, `location.name/address/jpeg_thumbnail`, `context_info.mentioned_jid`, dan `payload(msg)` mengandung string `.owner`.

- [ ] **Step 2: Jalankan** `cargo test -p oktz-wa buttons_legacy_wire_` → FAIL (fungsi tidak ada).

- [ ] **Step 3: Implementasi builder** — isi `wa::message::ButtonsMessage` dengan field di atas; `header` = `wa::message::buttons_message::Header::LocationMessage(Box::new(...))` (cek nama varian oneof di generated `whatsapp.rs`); `type` = `wa::message::buttons_message::button::Type::RESPONSE`; `native_flow_info` = `NativeFlowInfo { name: Some(aksi.as_str().into()), params_json: Some(params.json()), ..Default::default() }`. Ringkas, tanpa `viewOnce` (field tidak ada di proto).

- [ ] **Step 4: Jalankan** `cargo test -p oktz-wa buttons_legacy_wire_` → PASS.

- [ ] **Step 5: Tulis test kasus tanpa thumbnail** `buttons_legacy_tanpa_thumbnail_tetap_valid` — `thumbnail=None`, `jpeg_thumbnail` kosong, 2 tombol tetap ada.

- [ ] **Step 6: Jalankan** `cargo test -p oktz-wa buttons_legacy_` → PASS.

- [ ] **Step 7: Commit lokal** `git add lib/oktz-wa/cards.rs && git commit -m "feat: encode legacy buttonsMessage wire for menu"`.

### Task 3: Cabang render pipeline

**Files:**
- Modify: `lib/oktz-wa/pipeline.rs` (`kartu_context_info` ~2591 jadi `pub(crate)`, `render_reply` ~2697 tambah cabang, tests ~7674)

**Interfaces:**
- Consumes: `Reply::ButtonsLegacy`, `cards::buttons_legacy_message`, `biz_node`, `kartu_context_info`, `Rendered::wire`.
- Produces: `render_reply` menangani variant baru; `extra_nodes` berisi node `biz`.

- [ ] **Step 1: Tulis failing test** `buttons_legacy_menyisipkan_mention_dan_quote_order` di `pipeline.rs` — reply `Reply::buttons_legacy("body").with_footer("f").with_legacy_button(TombolLegacy::balas_cepat("Owner",".owner")).with_context(CardContext::new().mention("6289@s.whatsapp.net").quote_order())`, render dengan `target()` yang ada; assertion: `r.message.buttons_message.as_option().is_some()`, `r.media.is_none()`, `r.card.is_none()`, `r.extra_nodes.len()==1`, `context_info.mentioned_jid == ["6289@s.whatsapp.net"]`, `quoted_message` memuat `order_message`, `buttons.len()==1`.

- [ ] **Step 2: Jalankan** `cargo test -p oktz-wa buttons_legacy_menyisipkan` → FAIL (render mengembalikan error / variant tidak ditangani).

- [ ] **Step 3: Implementasi cabang** `Reply::ButtonsLegacy { kartu, buttons, thumbnail } => { let ci = kartu_context_info(kartu, quote); Ok(Some(Rendered::wire(cards::buttons_legacy_message(kartu, buttons, thumbnail.as_deref(), ci), vec![biz_node()]))) }`. Ubah visibilitas `kartu_context_info` jadi `pub(crate)`.

- [ ] **Step 4: Jalankan** `cargo test -p oktz-wa buttons_legacy_` → PASS.

- [ ] **Step 5: Commit lokal** `git add lib/oktz-wa/pipeline.rs && git commit -m "feat: render legacy buttons menu reply"`.

### Task 4: V16 pakai jalur baru

**Files:**
- Modify: `plugin/src/main/menu.rs` (`varian_rubby` ~1067-1312, tests ~1491-1570)
- Modify: `lib/oktz-plugin-api/lib.rs` (ekspor `TombolLegacy` dari Task 1)

**Interfaces:**
- Consumes: `Reply::buttons_legacy`, `with_legacy_button`, `with_legacy_thumbnail`, `TombolLegacy::alur/balas_cepat`, `thumbnail(ctx,"foto")`, `CardList`, `CardHeader`, `CardContext`.
- Produces: V16 menghasilkan `Reply::ButtonsLegacy`.

- [ ] **Step 1: Ubah tiga test V16 yang ada** (`varian_rubby_memakai_footer_dan_tombol_kategori`, `varian_rubby_sub_kategori_memuat_seksi_itu`, `varian_rubby_sub_all_memuat_total`): pola `let Reply::ButtonsLegacy { kartu, buttons, thumbnail } = r.without_mutations() else { panic!(...) }`. Test pertama: `kartu.body == "Oktz Bot in here"`, footer mengandung `ꜱᴇʟᴀᴍᴀᴛ`, `ᴏᴋᴛᴢ`, `.menu`; `buttons.len()==2`; `buttons[0].display_text == "ᴘɪʟɪʜ ᴍᴇɴᴜ"`; `buttons[0].button_id == "menu"`; `buttons[0].flow` = `PilihSatuan` dengan params `sections[0].rows[0].id == ".menu all"` dan ada `.menu main`; `buttons[1].display_text == "👑 ᴏᴡɴᴇʀ"`, `button_id == ".owner"`, `flow.is_none()`; `kartu.quote_order == true`, `!kartu.quote`; `kartu.params.is_none()` (LTO dilepas); `kartu.header.title == Some("Oktz Bot")`, subtitle `Some("https://oktzz.xyz")`.

- [ ] **Step 2: Tambah test** `varian_rubby_tanpa_aset_tetap_kartu` — ctx dengan `config.assets` tanpa `foto`, V16 tetap `Reply::ButtonsLegacy`, `thumbnail.is_none()`, 2 tombol utuh.

- [ ] **Step 3: Tambah test** `varian_rubby_non_owner_tetap_menampilkan_owner` — ctx `is_owner=false`, params tombol pertama masih punya id `.menu owner` (perilaku Rubby).

- [ ] **Step 4: Jalankan** `cargo test -p oktz-plugins varian_rubby` → FAIL (masih `Reply::Interactive`).

- [ ] **Step 5: Implementasi `varian_rubby`** — ganti akhir fungsi: `Reply::buttons_legacy(format!("{nama_bot} in here")).with_footer(footer).with_header(CardHeader::new().title(nama_bot.clone()).subtitle(bot.info.website.clone())).with_legacy_button(TombolLegacy::alur(sc("pilih menu"), "menu", AksiTombol::PilihSatuan, serde_json::to_value(&list).unwrap_or(Value::Null))).with_legacy_button(TombolLegacy::balas_cepat(format!("👑 {}", sc("Owner")), format!("{pref}owner"))).with_context(CardContext::new().mention(ctx.sender.clone()).quote_order())`, lalu `.with_legacy_thumbnail(...)` hanya bila `thumbnail(ctx,"foto")` `Some`. Hapus `.with_params(json!({...LTO...}))` dan blok `header` lama.

- [ ] **Step 6: Jalankan** `cargo test -p oktz-plugins varian_rubby` → PASS.

- [ ] **Step 7: Jalankan** `cargo fmt --all && cargo clippy --release --all-targets && cargo check` → PASS (tanpa warning baru).

- [ ] **Step 8: Commit** `git add . && git commit -m "feat: make V16 menu buttons side-by-side like Rubby-MD"`, lalu push + tag `v*` + verifikasi Release sesuai `AGENTS.md`.
