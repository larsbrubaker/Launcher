//! The catalog: every public rust-apps application the launcher offers, and the libraries
//! with live demos. Built in, so the launcher works offline; what changes over time (latest
//! release, last push) comes from GitHub at run time ([`crate::github`]).
//!
//! Private repositories (mattercad-rust, GreatFriendsGames) are left out.

use crate::platform::Os;

/// What kind of entry it is, in the order they are listed. Apps and games share the Apps tab,
/// each under its own heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Apps,
    Games,
    Libraries,
}

impl Section {
    /// The tab this section is on, named after its first section.
    pub fn tab(self) -> Section {
        match self {
            Section::Apps | Section::Games => Section::Apps,
            Section::Libraries => Section::Libraries,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::Apps => "Apps",
            Section::Games => "Games",
            Section::Libraries => "Libraries",
        }
    }
}

/// How an entry is installed and started.
#[derive(Clone, Copy, Debug)]
pub enum Delivery {
    /// A desktop program: installed from a GitHub Release asset for this platform when one
    /// exists, otherwise built from source with git and cargo.
    Native(NativeBuild),
    /// Runs only in the browser (its live demo).
    Web,
}

/// How to build a native app from source.
#[derive(Clone, Copy, Debug)]
pub struct NativeBuild {
    /// Cargo workspace relative to the checkout root.
    pub workspace: &'static str,
    /// Cargo package that produces the program (`cargo build -p`).
    pub package: &'static str,
    /// Name of the binary that package builds (without `.exe`).
    pub bin: &'static str,
    /// Repositories (owner/name) the app's Cargo.toml reaches by relative path, cloned beside
    /// it as in the rust-apps superproject. agg-gui and its own siblings come first.
    pub siblings: &'static [&'static str],
    /// Desktop systems the app runs on today.
    pub platforms: &'static [Os],
}

/// One launcher entry.
#[derive(Clone, Copy, Debug)]
pub struct AppEntry {
    /// Stable id: install folder name and settings key.
    pub id: &'static str,
    /// Display name, drawn as two tones split at `name_split` bytes.
    pub name: &'static str,
    pub name_split: usize,
    /// One line under the name.
    pub tagline: &'static str,
    /// A sentence or two on the card.
    pub description: &'static str,
    /// GitHub owner/name.
    pub repo: &'static str,
    /// Live web demo, if there is one.
    pub demo_url: Option<&'static str>,
    pub delivery: Delivery,
    pub section: Section,
    /// Font Awesome 4.7 code point drawn on the icon tile.
    pub icon: char,
    /// Icon tile and second-tone colour, sRGB.
    pub accent: (u8, u8, u8),
}

impl AppEntry {
    pub fn identity(&self) -> launcher_kit::card::Identity {
        launcher_kit::card::Identity {
            name: self.name,
            name_split: self.name_split,
            tagline: self.tagline,
            icon: self.icon,
            accent: self.accent,
        }
    }
    pub fn github_url(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }

    pub fn native(&self) -> Option<&NativeBuild> {
        match &self.delivery {
            Delivery::Native(build) => Some(build),
            Delivery::Web => None,
        }
    }

    /// Whether the app runs on `os` natively.
    pub fn supports(&self, os: Os) -> bool {
        self.native().is_some_and(|b| b.platforms.contains(&os))
    }
}

/// agg-gui and the siblings its own Cargo.toml reaches by path.
const AGG: [&str; 3] = [
    "larsbrubaker/agg-gui",
    "larsbrubaker/agg-rust",
    "larsbrubaker/tess2-rust",
];
const AGG_BOX2D: [&str; 4] = [
    "larsbrubaker/agg-gui",
    "larsbrubaker/agg-rust",
    "larsbrubaker/tess2-rust",
    "larsbrubaker/box2d-rust",
];
const AGG_GEOMETRY: [&str; 5] = [
    "larsbrubaker/agg-gui",
    "larsbrubaker/agg-rust",
    "larsbrubaker/tess2-rust",
    "larsbrubaker/clipper2-rust",
    "larsbrubaker/manifold-rust",
];

const DESKTOP: [Os; 3] = [Os::Windows, Os::MacOs, Os::Linux];
const MAC_ONLY: [Os; 1] = [Os::MacOs];

const fn native(
    package: &'static str,
    bin: &'static str,
    siblings: &'static [&'static str],
    platforms: &'static [Os],
) -> Delivery {
    Delivery::Native(NativeBuild {
        workspace: "",
        package,
        bin,
        siblings,
        platforms,
    })
}

/// Every entry, apps first.
pub const CATALOG: &[AppEntry] = &[
    AppEntry {
        id: "box3d-rust",
        name: "Box3D Studio",
        name_split: 5,
        tagline: "Interactive 3D physics demos",
        description: "Explore Box3D scenes, grab objects and step through contacts in a 3D viewport.",
        repo: "larsbrubaker/box3d-rust",
        demo_url: Some("https://larsbrubaker.github.io/box3d-rust/"),
        delivery: Delivery::Native(NativeBuild {
            workspace: "demo/native",
            package: "box3d-native",
            bin: "box3d-native",
            siblings: &AGG,
            platforms: &DESKTOP,
        }),
        section: Section::Apps,
        icon: '\u{f1b3}',
        accent: (0x00, 0x77, 0x6f),
    },
    AppEntry {
        id: "box2d-rust",
        name: "Box2D Studio",
        name_split: 5,
        tagline: "Interactive 2D physics demos",
        description: "Explore Box2D scenes, drag bodies and inspect contacts frame by frame.",
        repo: "larsbrubaker/box2d-rust",
        demo_url: Some("https://larsbrubaker.github.io/box2d-rust/"),
        delivery: Delivery::Native(NativeBuild {
            workspace: "demo/native",
            package: "box2d-native",
            bin: "box2d-native",
            siblings: &AGG,
            platforms: &DESKTOP,
        }),
        section: Section::Apps,
        icon: '\u{f096}',
        accent: (0xd9, 0x8a, 0x1c),
    },
    AppEntry {
        id: "notewell",
        name: "Notewell",
        name_split: 4,
        tagline: "Code and Markdown notepad",
        description: "A tabbed notepad for code and Markdown with a folder sidebar.",
        repo: "larsbrubaker/Notewell",
        demo_url: Some("https://larsbrubaker.github.io/Notewell/"),
        delivery: native("notewell-native", "notewell", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f0f6}',
        accent: (0x2b, 0x6c, 0xd9),
    },
    AppEntry {
        id: "taskmanager",
        name: "TaskManager",
        name_split: 4,
        tagline: "Task manager and system monitor",
        description: "Processes, performance graphs and system information for every desktop.",
        repo: "larsbrubaker/TaskManager",
        demo_url: None,
        delivery: native("taskmanager-native", "taskmanager", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f0e4}',
        accent: (0x1f, 0x9d, 0x6b),
    },
    AppEntry {
        id: "hdtreemap",
        name: "HDTreeMap",
        name_split: 6,
        tagline: "Disk-usage treemap viewer",
        description: "See what fills your drives as a fast, zoomable treemap.",
        repo: "larsbrubaker/HDTreeMap",
        demo_url: Some("https://larsbrubaker.github.io/HDTreeMap/"),
        delivery: native("hdtreemap-native", "hdtreemap", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f00a}',
        accent: (0xe0, 0x7a, 0x1f),
    },
    AppEntry {
        id: "atomartist",
        name: "AtomArtist",
        name_split: 4,
        tagline: "Node-based 3D design",
        description: "Build 3D models from a visual graph of operations.",
        repo: "larsbrubaker/atomartist",
        demo_url: Some("https://larsbrubaker.github.io/atomartist/"),
        delivery: native("demo-native", "atomartist", &AGG_GEOMETRY, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f1b2}',
        accent: (0x7b, 0x4d, 0xd6),
    },
    AppEntry {
        id: "colmap",
        name: "COLMAP Rust",
        name_split: 6,
        tagline: "Photos to 3D reconstruction",
        description: "Structure-from-Motion and Multi-View Stereo, a pure Rust port of COLMAP.",
        repo: "larsbrubaker/colmap-rust",
        demo_url: Some("https://larsbrubaker.github.io/colmap-rust/"),
        delivery: native("colmap-native", "colmap-rust", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f083}',
        accent: (0x3a, 0x86, 0x9e),
    },
    AppEntry {
        id: "keyinsight",
        name: "KeyInSight",
        name_split: 3,
        tagline: "Piano sight-reading trainer",
        description: "Practise reading sheet music against a keyboard, note by note.",
        repo: "larsbrubaker/KeyInSight",
        demo_url: Some("https://larsbrubaker.github.io/KeyInSight/"),
        delivery: native("keyinsight-native", "keyinsight-native", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f001}',
        accent: (0xc2, 0x3b, 0x6e),
    },
    AppEntry {
        id: "instant-astronomer",
        name: "Instant Astronomer",
        name_split: 8,
        tagline: "What's in the sky right now",
        description: "Stars, planets, the Sun, the Moon and constellations where you point.",
        repo: "larsbrubaker/instant-astronomer",
        demo_url: Some("https://larsbrubaker.github.io/instant-astronomer/"),
        delivery: native(
            "instant-astronomer-native",
            "instant-astronomer-native",
            &AGG,
            &DESKTOP,
        ),
        section: Section::Apps,
        icon: '\u{f005}',
        accent: (0x24, 0x3b, 0x8f),
    },
    AppEntry {
        id: "screensnap",
        name: "ScreenSnap",
        name_split: 6,
        tagline: "Screenshot tool",
        description: "Freeze the screen on a hotkey to capture menus, tooltips and the cursor.",
        repo: "larsbrubaker/ScreenSnap",
        demo_url: None,
        delivery: native("screensnap-native", "screensnap", &AGG, &MAC_ONLY),
        section: Section::Apps,
        icon: '\u{f030}',
        accent: (0x4a, 0x55, 0x68),
    },
    AppEntry {
        id: "antidote",
        name: "Antidote",
        name_split: 4,
        tagline: "Bubble-trap puzzle game",
        description: "Trap the viruses in bubbles before they get away.",
        repo: "larsbrubaker/antidote",
        demo_url: Some("https://larsbrubaker.github.io/antidote/"),
        delivery: native("antidote-native", "antidote-native", &AGG_BOX2D, &DESKTOP),
        section: Section::Games,
        icon: '\u{f0c3}',
        accent: (0x2e, 0xa0, 0x43),
    },
    AppEntry {
        id: "solitaire",
        name: "Solitaire",
        name_split: 4,
        tagline: "55 solitaire games",
        description: "Choose More Games to explore Marlin Eller's collection.",
        repo: "larsbrubaker/solitaire",
        demo_url: Some("https://larsbrubaker.github.io/solitaire/"),
        delivery: native("solitaire-native", "solitaire-native", &AGG, &DESKTOP),
        section: Section::Games,
        icon: '\u{f004}',
        accent: (0xc6, 0x28, 0x28),
    },
    AppEntry {
        id: "astrorock",
        name: "AstroRock",
        name_split: 5,
        tagline: "Asteroids, 1997 style",
        description: "The Win95 asteroids game, rebuilt in Rust.",
        repo: "larsbrubaker/AstroRock",
        demo_url: Some("https://larsbrubaker.github.io/AstroRock/"),
        delivery: native("astrorock-native", "astrorock-native", &AGG, &DESKTOP),
        section: Section::Games,
        icon: '\u{f135}',
        accent: (0x5b, 0x3c, 0x88),
    },
    AppEntry {
        id: "critters",
        name: "Critters",
        name_split: 4,
        tagline: "Physics stacking game",
        description: "Stack the critters as high as you can without toppling the tower.",
        repo: "larsbrubaker/Critters",
        demo_url: Some("https://larsbrubaker.github.io/Critters/"),
        delivery: native("critters-native", "critters-native", &AGG_BOX2D, &DESKTOP),
        section: Section::Games,
        icon: '\u{f1b0}',
        accent: (0xd9, 0x8a, 0x1c),
    },
    AppEntry {
        id: "7-minute-workout",
        name: "7-Minute Workout",
        name_split: 9,
        tagline: "Workout with a voice coach",
        description: "The classic 7-minute workout with animated exercises and a history calendar.",
        repo: "larsbrubaker/7-minute-workout",
        demo_url: Some("https://larsbrubaker.github.io/7-minute-workout/"),
        delivery: native("workout-native", "workout", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f21e}',
        accent: (0xe0, 0x45, 0x3a),
    },
    AppEntry {
        id: "thingi10k",
        name: "Thingi10K",
        name_split: 6,
        tagline: "3D model archive browser",
        description: "Search 10,000 Thingiverse models with their mesh-quality metadata.",
        repo: "larsbrubaker/Thingi10K",
        demo_url: Some("https://larsbrubaker.github.io/Thingi10K/"),
        delivery: Delivery::Native(NativeBuild {
            workspace: "viewer",
            package: "thingi10k-native",
            bin: "thingi10k-native",
            siblings: &AGG,
            platforms: &DESKTOP,
        }),
        section: Section::Apps,
        icon: '\u{f1b3}',
        accent: (0x16, 0x8a, 0x8a),
    },
    // Web only: the desktop build is for working on the game, without sound or tilt.
    AppEntry {
        id: "marbles",
        name: "Marbles",
        name_split: 3,
        tagline: "Marble racing for one or many",
        description: "Roll glass marbles down toy-box courses, alone or with friends, with phones as controllers.",
        repo: "larsbrubaker/marbles",
        demo_url: Some("https://gf.games/play/marbles/"),
        delivery: Delivery::Web,
        section: Section::Games,
        icon: '\u{f111}',
        accent: (0x2a, 0x7f, 0xb8),
    },
    AppEntry {
        id: "funk-foundry",
        name: "Funk Foundry",
        name_split: 5,
        tagline: "Drum machine and synth",
        description: "Make beats, record clips and arrange songs, with or without an Akai MPD26.",
        repo: "larsbrubaker/FunkFoundry",
        demo_url: Some("https://larsbrubaker.github.io/FunkFoundry/"),
        delivery: native("funk-foundry-native", "funk-foundry", &AGG, &DESKTOP),
        section: Section::Apps,
        icon: '\u{f025}',
        accent: (0xc7, 0x5b, 0x12),
    },
    // ---- Libraries: live demos and source ----
    AppEntry {
        id: "agg-gui",
        name: "agg-gui",
        name_split: 4,
        tagline: "GUI framework",
        description: "The widget toolkit every app here is built on.",
        repo: "larsbrubaker/agg-gui",
        demo_url: Some("https://larsbrubaker.github.io/agg-gui/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f2d0}',
        accent: (0x2b, 0x6c, 0xd9),
    },
    AppEntry {
        id: "agg-rust",
        name: "agg-rust",
        name_split: 4,
        tagline: "Anti-Grain Geometry",
        description: "High-quality anti-aliased 2D vector rendering.",
        repo: "larsbrubaker/agg-rust",
        demo_url: Some("https://larsbrubaker.github.io/agg-rust/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f1fc}',
        accent: (0x7b, 0x4d, 0xd6),
    },
    AppEntry {
        id: "clipper2-rust",
        name: "clipper2-rust",
        name_split: 8,
        tagline: "Polygon clipping and offsetting",
        description: "Union, intersection, difference and XOR of polygons.",
        repo: "larsbrubaker/clipper2-rust",
        demo_url: Some("https://larsbrubaker.github.io/clipper2-rust/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f247}',
        accent: (0x1f, 0x9d, 0x6b),
    },
    AppEntry {
        id: "tess2-rust",
        name: "tess2-rust",
        name_split: 5,
        tagline: "Polygon tessellation",
        description: "Turn complex polygons, holes and all, into triangles.",
        repo: "larsbrubaker/tess2-rust",
        demo_url: Some("https://larsbrubaker.github.io/tess2-rust/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f00a}',
        accent: (0xe0, 0x7a, 0x1f),
    },
    AppEntry {
        id: "manifold-rust",
        name: "manifold-rust",
        name_split: 8,
        tagline: "Solid geometry kernel",
        description: "Robust mesh booleans for manifold solids.",
        repo: "larsbrubaker/manifold-rust",
        demo_url: Some("https://larsbrubaker.github.io/manifold-rust/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f1b2}',
        accent: (0x3a, 0x86, 0x9e),
    },
    AppEntry {
        id: "solidmesh",
        name: "solidmesh",
        name_split: 5,
        tagline: "Solid modeling on meshes",
        description: "Booleans, fillets, chamfers, repair and SDF operations on closed solids.",
        repo: "larsbrubaker/solidmesh",
        demo_url: Some("https://larsbrubaker.github.io/solidmesh/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f219}',
        accent: (0xc2, 0x3b, 0x6e),
    },
    AppEntry {
        id: "solidfem",
        name: "solidfem",
        name_split: 5,
        tagline: "Structural analysis",
        description: "Linear-static finite elements on tetrahedral meshes.",
        repo: "larsbrubaker/solidfem",
        demo_url: Some("https://larsbrubaker.github.io/solidfem/"),
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f0e8}',
        accent: (0x4a, 0x55, 0x68),
    },
    AppEntry {
        id: "whistle-rust",
        name: "whistle-rust",
        name_split: 7,
        tagline: "On-device speech to text",
        description: "A pure Rust port of the Whistle speech-recognition model.",
        repo: "larsbrubaker/whistle-rust",
        demo_url: None,
        delivery: Delivery::Web,
        section: Section::Libraries,
        icon: '\u{f130}',
        accent: (0x16, 0x8a, 0x8a),
    },
];

pub fn find(id: &str) -> Option<&'static AppEntry> {
    CATALOG.iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_splits_fall_on_char_boundaries() {
        for (i, a) in CATALOG.iter().enumerate() {
            assert!(a.name.is_char_boundary(a.name_split), "{}", a.id);
            assert!(a.name_split <= a.name.len(), "{}", a.id);
            for b in &CATALOG[i + 1..] {
                assert_ne!(a.id, b.id);
            }
        }
    }

    #[test]
    fn studio_builds_in_the_nested_demo_workspace() {
        let entry = find("box3d-rust").unwrap();
        let build = entry.native().unwrap();
        assert_eq!(entry.section, Section::Apps);
        assert_eq!(build.workspace, "demo/native");
        assert_eq!(build.bin, "box3d-native");
        assert!(entry.demo_url.is_some());
    }

    #[test]
    fn box2d_studio_offers_desktop_and_browser_builds() {
        let entry = find("box2d-rust").unwrap();
        let build = entry.native().unwrap();
        assert_eq!(entry.section, Section::Apps);
        assert_eq!(build.workspace, "demo/native");
        assert_eq!(build.package, "box2d-native");
        assert_eq!(build.bin, "box2d-native");
        assert_eq!(build.siblings, &AGG);
        assert_eq!(entry.demo_url, Some("https://larsbrubaker.github.io/box2d-rust/"));
    }

    #[test]
    fn workout_offers_desktop_and_browser_builds() {
        let entry = find("7-minute-workout").unwrap();
        let build = entry.native().unwrap();
        assert_eq!(build.package, "workout-native");
        assert_eq!(build.bin, "workout");
        assert_eq!(build.siblings, &AGG);
        assert_eq!(build.platforms, &DESKTOP);
        assert_eq!(entry.demo_url, Some("https://larsbrubaker.github.io/7-minute-workout/"));
    }

    #[test]
    fn thingi10k_offers_desktop_and_browser_builds() {
        let entry = find("thingi10k").unwrap();
        let build = entry.native().unwrap();
        assert_eq!(build.workspace, "viewer");
        assert_eq!(build.package, "thingi10k-native");
        assert_eq!(build.bin, build.package);
        assert_eq!(build.siblings, &AGG);
        assert_eq!(entry.demo_url, Some("https://larsbrubaker.github.io/Thingi10K/"));
    }

    #[test]
    fn marbles_plays_in_the_browser() {
        let entry = find("marbles").unwrap();
        assert_eq!(entry.section, Section::Games);
        assert!(entry.native().is_none());
        assert_eq!(entry.demo_url, Some("https://gf.games/play/marbles/"));
    }

    #[test]
    fn funk_foundry_offers_a_desktop_build() {
        let build = find("funk-foundry").unwrap().native().unwrap();
        assert_eq!(build.package, "funk-foundry-native");
        assert_eq!(build.bin, "funk-foundry");
        assert_eq!(build.platforms, &DESKTOP);
    }

    #[test]
    fn native_apps_build_with_agg_gui_first() {
        for entry in CATALOG {
            if let Some(build) = entry.native() {
                assert_eq!(build.siblings[0], "larsbrubaker/agg-gui", "{}", entry.id);
                assert!(!build.platforms.is_empty(), "{}", entry.id);
            }
        }
    }
}
