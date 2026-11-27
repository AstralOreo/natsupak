//! Prints the theme as read from this desktop: `cargo run -p natsu-theme --example dump`.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let portal = natsu_theme::Portal::connect().await.ok();
    println!("portal: {}", if portal.is_some() { "connected" } else { "unavailable" });
    println!("{:#?}", natsu_theme::read(portal.as_ref()).await.theme);
}
