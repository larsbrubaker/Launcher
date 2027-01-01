# Rust Apps Launcher

One window that lists the public [rust-apps](https://github.com/larsbrubaker/rust-apps)
applications and installs, updates and runs them, in the spirit of a desktop app suite
launcher. Built on [agg-gui](https://github.com/larsbrubaker/agg-gui), like the apps it launches.

- **Dog Ear** is available on macOS in Launcher 0.2.6. Connect it to Great Friends Games to resume books from [dogear.stream](https://dogear.stream/).
- **Solitaire** now lists Marlin Eller's 55 games. Open Solitaire 0.2.0 or later and choose
  **More Games** to browse the collection.
- **7-Minute Workout** is available on macOS, Windows and Linux in Launcher 0.1.8 and later.
  Install it to train offline or open the browser version. Each keeps its own workout history.
- **Thingi10K**, **Box3D Studio** and **Box2D Studio** are in Apps. Choose **Install** for the
  native release or open the web demo from the same card. Thingi10K needs Launcher 0.1.7 or newer.
- **Install** downloads this platform's package from the app's latest GitHub Release when
  there is one (`<app>-<version>-windows-x86_64.zip`, `-macos-universal.zip`,
  `-linux-x86_64.tar.gz`, as HDTreeMap's release workflow publishes). On Windows a
  NativeInstaller setup beside the zip (`<app>-<version>-windows-x86_64-setup.exe`, packed
  with `ni_payload::RUST_APPS_MAGIC`) is preferred: [ni-payload](https://crates.io/crates/ni-payload)
  checks every file's SHA-256 and swaps the new version in all or nothing.
- An app with no download for this system says **No download yet** and offers its browser version.
  The launcher installs published downloads only; it never builds an app on your computer.
- **Update** appears when a newer release is published. **Update N apps** in the toolbar updates
  them all. An app that a launcher before 0.2.2 built from source is offered the download.
- **The launcher updates itself**: a release build shows a banner when a newer launcher is
  published. On Windows it downloads and starts the setup, then closes; on macOS and Linux it
  swaps the new version in beside the running one and restarts (or opens the release page
  when that folder is not writable).
- Web-only apps and the libraries open their live demos in the browser.
- **Details** on a card: what the app does, its versions, size and folder, links to its web demo
  and source, and the lesser actions: show the install folder, uninstall, hide
  the app. If something fails, the reason is there.
- Two views: a grid of cards, or a list with one line per app. Apps and games are under their
  own headings, by name or by last update. **Updates first** in the toolbar makes them one list
  with the updates at the top.

The icon is drawn by `src/icon.rs` (window icon) and written to `assets/icon/` by
`cargo run --release --example make_icon` (PNGs and `launcher.ico` for the release exe).

Everything lives in one per-user folder (`%LOCALAPPDATA%\RustAppsLauncher` on Windows,
`~/Library/Application Support/RustAppsLauncher` on macOS, `~/.local/share/RustAppsLauncher`
on Linux): `apps/` (installed copies),
`launcher.json` (settings) and `github_cache.json`. A `src/` folder there is left from a launcher
before 0.2.2, which built apps from source; it can be deleted.

GitHub data is cached for 15 minutes. Unauthenticated API use is limited to 60 calls an hour;
set `GITHUB_TOKEN` to lift that.

## Download

[The latest release](https://github.com/larsbrubaker/Launcher/releases/latest) has:

- **Windows:** `rust-apps-launcher-<version>-windows-x86_64-setup.exe`, which installs it with
  Start menu and desktop shortcuts, or the `.zip` to run it from any folder.
- **macOS** (Apple Silicon and Intel): `RustAppsLauncher-<version>-macos-universal.zip`. Unzip
  it and move `RustAppsLauncher.app` to Applications. The app is not signed with an Apple
  Developer ID, so the first time macOS refuses to open it. On macOS 15 and later, open
  **System Settings ▸ Privacy & Security** and click **Open Anyway** next to the message about
  RustAppsLauncher (on older macOS, right-click the app and choose **Open**), or run
  `xattr -dr com.apple.quarantine /Applications/RustAppsLauncher.app`. Apps the launcher
  installs need none of this: it downloads them itself, so macOS does not quarantine them.
- **Linux:** `rust-apps-launcher-<version>-linux-x86_64.tar.gz`.

`.github/workflows/release.yml` builds them, through NativeInstaller's shared release workflow,
when a `v<version>` tag matching `Cargo.toml` is pushed.

## Build and run

Inside the rust-apps superproject, `rust-apps/.cargo/config.toml` builds it against the local
agg-gui checkout; cloned on its own, it uses agg-gui from crates.io.

```sh
cargo run --release
cargo test
```

`LAUNCHER_SCREENSHOT=out.png` renders one frame and exits (`LAUNCHER_OFFLINE=1` skips
GitHub); `LAUNCHER_HOME=<dir>` uses another data folder.
`cargo run --example install_smoke -- <app-id>` installs one app headless, printing progress;
`cargo run --example dump_layout` prints the widget tree's bounds.

## Adding an app

Add an `AppEntry` to `src/catalog.rs`: its repository, the Cargo package and binary that
make the desktop program, and the sibling repositories its `Cargo.toml` reaches by
relative path. Its `section` is the heading or tab it is listed under.

## Sharing the launcher UI

The MIT-licensed [launcher-kit](crates/launcher-kit/src/lib.rs) workspace member
owns the native shell layout, toolbar, searchable catalog ordering, the cards,
the list and the details window. Implement its `Catalog` trait with a
cloneable handle to your model and pass it to `launcher_kit::build_root`.
The host supplies the branding, sections and data. For each app it says how the
app stands and what can be done (`look`), and what the details add (`details`).
Optional controls such as the update banner are absent until supplied.
Using the kit alone does not run GitHub checks or install software.

Run `cargo test --workspace` to cover both the public launcher and the kit.
