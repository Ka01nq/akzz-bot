# V16 menu buttons sejajar ala Rubby-MD — design

Tanggal: 2026-11-30

## Intent

V16 (`plugin/src/main/menu.rs`, `varian_rubby`) harus menampilkan dua tombol sejajar seperti
`Rubby-MD/plugins/main/menu.js`: kiri "pilih menu" (buka daftar kategori), kanan "Owner".
Sekarang tombol V16 memakai `interactiveMessage` native flow; `single_select` dirender WA
lebar penuh sehingga Owner jatuh ke baris bawah.

## Why

Rubby memakai `ButtonV2` yang membangun **legacy `buttonsMessage`**, bukan native flow.
Dua tombol legacy dirender WA berdampingan. Tombol kiri tetap membawa `nativeFlowInfo`
`single_select`, jadi alur pilih kategori tidak hilang.

## Goals

- Wire V16 = `buttonsMessage` dengan 2 tombol: raw button (`buttonText` + `nativeFlowInfo`
  `single_select`) lalu quick reply Owner, urutan kiri→kanan.
- Header `headerType: 6` + `locationMessage` berisi nama bot, website, thumbnail JPEG 300×300
  dari aset `foto` (persis `ButtonV2.build`).
- Isi teks (body `{bot} in here`, footer ringkasan menu) dan mention/quote order tidak berubah.
- Hanya V16 yang berubah; varian 1–8 dan plugin lain tidak tersentuh.

## Non-goals / anti-goals

- Tidak mengubah cara render `Reply::Interactive` (native flow) untuk plugin lain.
- Tidak meniru `quoted: m.raw` Rubby — V16 tetap memakai quote order yang sudah ada.
- Tidak mengirim `limited_time_offer`: `buttonsMessage` tidak punya `messageParamsJson`.
  Params LTO yang sekarang ada di V16 dilepas.

## Constraints

- `AGENTS.md`: diff kecil, tanpa dependency baru, `cargo fmt` + `cargo clippy`, produksi
  hemat RAM/CPU.
- `whatsapp.proto`: `ButtonsMessage.viewOnce` tidak ada di wire; field `viewOnce: true` yang
  ditulis JS di dalam objek `buttonsMessage` diabaikan protobuf, jadi tidak ditiru.
- Node `biz > interactive > native_flow` tetap dikirim, sama seperti kartu lain.

## Approaches

1. **Legacy `buttonsMessage` (dipilih)** — jalur wire baru hanya untuk V16. Persis Rubby,
   funcionalitas daftar kategori tetap ada. Biaya: tipe `TombolLegacy`, `Reply::ButtonsLegacy`,
   builder proto, cabang render, test.
2. ~~Dua `quick_reply` native flow~~ — sejajar tapi daftar kategori hilang.
3. ~~`bottom_sheet.in_thread_buttons_limit`~~ — tidak ada jaminan render sejajar.

## Design

### `lib/oktz-plugin-api/kartu.rs`

- `TombolLegacy { display_text, button_id, flow: Option<(AksiTombol, Params)> }`.
  `flow: None` = quick reply biasa; `Some` → `nativeFlowInfo`.
- Konstruktor `balas_cepat(display, id)` dan `alur(display, id, aksi, params)`.

### `lib/oktz-plugin-api/registry.rs`

- `Reply::ButtonsLegacy { kartu: Box<Kartu>, buttons: Vec<TombolLegacy>,
  thumbnail: Option<Vec<u8>> }`.
  `Kartu` dipakai ulang untuk body/footer/title/subtitle/mention/quote_order.
- `Reply::buttons_legacy(body)`, `.with_legacy_button(..)`, `.with_legacy_thumbnail(..)`.
  `with_footer`/`with_header`/`with_context` sudah bekerja tanpa ubahan.
- `is_none` → `false`; `text_body` → `kartu.body`.

### `lib/oktz-wa/cards.rs`

- `buttons_legacy_message(kartu, buttons, thumbnail, context) -> wa::Message`:
  `buttonsMessage` dengan `content_text`, `footer_text`, `header_type: Location`,
  `location_message { name, address, jpeg_thumbnail }`, `context_info`, dan tombol
  `type: Response` + `button_text` + `native_flow_info` opsional.

### `lib/oktz-wa/pipeline.rs`

- `kartu_context_info` jadi `pub(crate)`.
- Cabang `Reply::ButtonsLegacy` di `render_reply` → `Rendered::wire(msg, vec![biz_node()])`.
  Tidak lewat `send_card`: thumbnail sudah berupa byte, tidak perlu upload CDN.

### `plugin/src/main/menu.rs`

- `varian_rubby` kembali `Reply::buttons_legacy(format!("{nama_bot} in here"))`,
  footer = `footer` yang sudah ada, header = `CardHeader::new().subtitle(website)` dengan
  title nama bot, thumbnail = `thumbnail(ctx, "foto")`.
- Tombol: `TombolLegacy::alur(sc("pilih menu"), "menu", PilihSatuan, serde_json::to_value(list))`
  lalu `TombolLegacy::balas_cepat(format!("👑 {}", sc("Owner")), format!("{pref}owner"))`.
- `with_context(...mention(...).quote_order())` tetap.
- `.with_params(...)` LTO dihapus dari V16.

## Tests

- `cards.rs`: encode wire, pastikan 2 tombol, urutan raw→quick reply, `native_flow_info.name`
  = `single_select`, `paramsJson` memuat row `.menu all`, `header_type` location,
  thumbnail ikut ter-encode.
- `menu.rs`: V16 menghasilkan `Reply::ButtonsLegacy`, body "{bot} in here", footer smallcaps,
  2 tombol dengan label/id benar, quote order tetap, params tidak ada. Test lama yang
  mengharapkan `Reply::Interactive` + LTO diganti.
- `cargo fmt`, `cargo clippy --release --all-targets`, `cargo check` (lokal), lalu CI/test
  penuh + release sesuai `AGENTS.md`.

## Left to builder

- Nama field proto yang tepat diverifikasi dari hasil generate `whatsapp.rs` saat implementasi
  (`r#type`, `NativeFlowInfo.params_json`, `HeaderType::Location`).
- Perilaku render WA tetap divalidasi manual di HP setelah rilis; test hanya menjamin wire.
