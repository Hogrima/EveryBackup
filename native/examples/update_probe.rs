//! Live check against the real GitHub release (downloads and verifies, never installs).
//! Usage: cargo run --example update_probe -- <pretended current version> <.test-data dir>
fn main() -> anyhow::Result<()> {
    use everybackup_native::update;
    let mut args = std::env::args().skip(1);
    let (current, folder) = (args.next().unwrap(), args.next().unwrap());
    let folder = std::path::PathBuf::from(folder);
    assert!(folder.components().any(|c| c.as_os_str() == ".test-data"));
    let fetch = update::https();
    match update::check(&fetch, &current)? {
        None => println!("{current}: up to date"),
        Some(r) => {
            println!("{current}: {} available, {}", r.version, r.page);
            let last = std::cell::Cell::new(0);
            let (path, sha) =
                update::download(&fetch, &r, &folder, &|p| last.set(p), &Default::default())?;
            println!("verified {} {sha} ({}%)", path.display(), last.get());
        }
    }
    Ok(())
}
