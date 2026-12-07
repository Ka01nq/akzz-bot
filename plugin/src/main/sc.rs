//! Link script bot (kartu tombol `cta_url`).

use akzz_plugin_api::registry::{CardContext, InteractiveButton};
use akzz_plugin_api::{Ctx, Reply, plugin};

/// Satu-satunya URL.
pub(crate) const REPO_URL: &str = "https://github.com/ka01nq/akzz-bot";

/// Body kartu.
pub(crate) fn body(nama_pengirim: &str, bot: &akzz_plugin_api::config::BotInfo) -> String {
    format!(
        "🌾 Halo kak *{nama_pengirim}*\n\n\
         Script bot ini open source, kamu bisa dapatkan langsung di repo *FazzProject-MD*\n\n\
         > 🤖 *Name*: {}\n\
         > ⚙️ *Version*: {}\n\
         > 👨‍💻 *Developer*: {}\n\
         > 🧩 *Repo*: ka01nq/akzz-bot\n\n\
         Klik tombol di bawah untuk mendapatkan scriptnya ya!",
        bot.name, bot.version, bot.developer
    )
}

#[plugin(
    name = "sc",
    alias = ["script"],
    category = "main",
    description = "Link script bot wa terbaru",
    usage = ".sc",
    example = ".sc",
    cooldown = 10,
    energi = 0,
    is_enabled = true,
    is_group = false,
    is_private = false,
    is_owner = false,
    is_premium = false,
    is_admin = false,
    is_bot_admin = false
)]
pub fn sc(ctx: Ctx) -> Reply {
    let bot = &ctx.config().bot;
    Reply::interactive(body(&ctx.push_name, bot))
        .with_footer(format!("{} — FazzProject-MD", bot.name))
        .with_button_card(InteractiveButton::new(
            "cta_url",
            serde_json::json!({
                "display_text": "🥐 Kunjungi GitHub ka01nq",
                "url": REPO_URL,
                "merchant_url": REPO_URL,
            }),
        ))
        // `quoted: m`, jadi kartu mengutip pesan pemicu.
        .with_context(CardContext::new().quote_trigger())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> akzz_plugin_api::config::BotInfo {
        akzz_plugin_api::config::BotInfo {
            name: "FazzProject Bot".into(),
            version: "3.3.1".into(),
            developer: "Zann".into(),
            website: "https://github.com/ka01nq/akzz-bot".into(),
        }
    }

    #[test]
    fn body_mengikuti_baris_javascript() {
        assert_eq!(
            body("Zann", &bot()),
            "🌾 Halo kak *Zann*\n\n\
             Script bot ini open source, kamu bisa dapatkan langsung di repo *FazzProject-MD*\n\n\
             > 🤖 *Name*: FazzProject Bot\n\
             > ⚙️ *Version*: 3.3.1\n\
             > 👨‍💻 *Developer*: Zann\n\
             > 🧩 *Repo*: ka01nq/akzz-bot\n\n\
             Klik tombol di bawah untuk mendapatkan scriptnya ya!"
        );
    }

    #[test]
    fn kartu_membawa_footer_dan_tombol_cta_url() {
        let ctx = Ctx {
            push_name: "Zann".into(),
            config: std::sync::Arc::new(akzz_plugin_api::config::Runtime {
                bot: bot(),
                ..Default::default()
            }),
            ..Ctx::default()
        };

        let r = sc(ctx);
        let Reply::Interactive { kartu } = r.without_mutations() else {
            panic!("harus kartu interaktif");
        };
        let isi = &kartu.body;
        let footer = &kartu.footer;
        let buttons = &kartu.buttons;
        assert!(isi.starts_with("🌾 Halo kak *Zann*"));
        assert_eq!(footer.as_deref(), Some("FazzProject Bot — FazzProject-MD"));
        assert_eq!(buttons[0].name, "cta_url");
        assert_eq!(
            buttons[0].params["display_text"],
            "🥐 Kunjungi GitHub ka01nq"
        );
        assert_eq!(buttons[0].params["url"], REPO_URL);
        assert_eq!(buttons[0].params["merchant_url"], REPO_URL);
    }

    #[test]
    fn meta_sama_dengan_js() {
        let p = akzz_plugin_api::find("sc").unwrap();
        assert_eq!(p.meta.name, "sc");
        assert_eq!(p.meta.alias, ["script"]);
        assert_eq!(p.meta.category, "main");
        assert_eq!(p.meta.description, "Link script bot wa terbaru");
        assert_eq!(p.meta.usage, ".sc");
        assert_eq!(p.meta.example, ".sc");
        assert_eq!(p.meta.cooldown, 10);
        assert_eq!(p.meta.energi, 0);
        assert!(!p.meta.is_owner && !p.meta.is_premium && !p.meta.is_group);
    }
}
