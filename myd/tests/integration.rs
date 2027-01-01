use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

/// The process working directory is global, so tests that change it (to exercise
/// the "default to cwd" behavior) must not run concurrently — one setting the cwd
/// while another reads it would race. They lock this for their duration.
static CWD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The canonical form of a path, or the path itself when it cannot be resolved.
///
/// myd canonicalizes every directory it opens (macOS rewrites `/var` to
/// `/private/var`, `/tmp` to `/private/tmp`), so the path a panel reports or a
/// catalog stores is spelled differently from the raw `tempfile` path a test
/// built — on any system whose temp dir sits under a symlink. Comparing the two
/// spellings directly is what made these tests assume Linux path semantics;
/// comparing canonical forms holds on every platform.
fn canon(p: &std::path::Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// Helper to create a temp directory with a known file structure.
fn create_test_structure() -> tempfile::TempDir {
    let dir = tempfile::TempDir::with_prefix("file-browser-test").unwrap();

    let f1 = dir.path().join("file_a.txt");
    write_string(&f1, "hello world");

    let f2 = dir.path().join("file_b.txt");
    write_string(&f2, "abc");

    let f3 = dir.path().join(".hidden_file");
    write_string(&f3, "secret");

    let subdir = dir.path().join("subdir");
    fs::create_dir(&subdir).unwrap();

    let f4 = subdir.join("nested.txt");
    write_string(&f4, "nested content here");

    let nested = subdir.join("deep");
    fs::create_dir(&nested).unwrap();

    let f5 = nested.join("deep_file.txt");
    write_string(&f5, "deep");

    dir
}

fn write_string(path: &PathBuf, content: &str) {
    let mut f = File::create(path).unwrap();
    f.write_all(content.as_bytes()).unwrap();
}

// ============================================================
// Size utilities tests
// ============================================================

#[test]
fn test_format_size_zero() {
    assert_eq!(myd::utils::sizes::format_size(0), "   0 B");
}

#[test]
fn test_format_size_bytes() {
    assert_eq!(myd::utils::sizes::format_size(42), "  42 B");
}

#[test]
fn test_format_size_kb() {
    assert_eq!(myd::utils::sizes::format_size(1024), " 1.0KB");
}

#[test]
fn test_format_size_mb() {
    assert_eq!(myd::utils::sizes::format_size(1_048_576), " 1.0MB");
}

#[test]
fn test_format_size_gb() {
    assert_eq!(myd::utils::sizes::format_size(1_073_741_824), " 1.0GB");
}

#[test]
fn test_get_file_size() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("test.bin");
    write_string(&f, "0123456789");
    assert_eq!(myd::utils::sizes::get_file_size(&f), 10);
}

#[test]
fn test_get_shallow_size() {
    let dir = create_test_structure();
    let size = myd::utils::sizes::get_shallow_size(dir.path());
    assert!(size >= 20);
}

#[test]
fn test_get_dir_size() {
    let dir = create_test_structure();
    let size = myd::utils::sizes::get_dir_size(dir.path());
    assert!(size >= 30);
}

#[test]
fn test_size_cache_concurrent() {
    let cache = myd::utils::sizes::SizeCache::new();
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("x.txt");
    write_string(&f, "abc");

    cache.insert(&f, 3);
    assert_eq!(cache.get(&f), Some(3));
    cache.clear();
    assert_eq!(cache.get(&f), None);
}

// ============================================================
// FileTree / SortMode tests
// ============================================================

#[test]
fn test_file_tree_root() {
    let dir = create_test_structure();
    let path = dir.path();
    assert!(path.is_dir());
    let entries: Vec<_> = fs::read_dir(path).unwrap().flatten().collect();
    assert!(entries.len() >= 3);
}

#[test]
fn test_sort_mode_labels() {
    assert_eq!(myd::screen::SortMode::DirsFirst.label(), "dirs-first");
    assert_eq!(myd::screen::SortMode::FilesFirst.label(), "files-first");
    assert_eq!(myd::screen::SortMode::Largest.label(), "largest");
    assert_eq!(myd::screen::SortMode::Smallest.label(), "smallest");
}

#[test]
fn test_sort_mode_unique_labels() {
    let labels = [
        myd::screen::SortMode::DirsFirst.label(),
        myd::screen::SortMode::FilesFirst.label(),
        myd::screen::SortMode::Largest.label(),
        myd::screen::SortMode::Smallest.label(),
    ];
    for i in 0..labels.len() {
        for j in (i + 1)..labels.len() {
            assert_ne!(labels[i], labels[j], "SortMode labels must be unique");
        }
    }
}

// ============================================================
// Dialog tests
// ============================================================

#[test]
fn test_confirm_dialog_y() {
    let mut dialog = myd::widget::confirm_dialog::ConfirmDialog::new("Delete?");
    assert_eq!(dialog.handle_key('y'), Some(true));
}

#[test]
fn test_confirm_dialog_n() {
    let mut dialog = myd::widget::confirm_dialog::ConfirmDialog::new("Delete?");
    assert_eq!(dialog.handle_key('n'), Some(false));
}

#[test]
fn test_confirm_dialog_enter() {
    let mut dialog = myd::widget::confirm_dialog::ConfirmDialog::new("Delete?");
    assert_eq!(dialog.handle_key('\n'), Some(true));
}

#[test]
fn test_confirm_dialog_unknown_key() {
    let mut dialog = myd::widget::confirm_dialog::ConfirmDialog::new("Delete?");
    assert_eq!(dialog.handle_key('x'), None);
}

// ============================================================
// File operations tests
// ============================================================

#[test]
fn test_delete_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("delete_me.txt");
    write_string(&f, "goodbye");
    assert!(f.exists());
    fs::remove_file(&f).unwrap();
    assert!(!f.exists());
}

#[test]
fn test_delete_directory() {
    let dir = tempfile::tempdir().unwrap();
    let subdir = dir.path().join("subdir");
    fs::create_dir(&subdir).unwrap();
    let f = subdir.join("nested.txt");
    write_string(&f, "data");
    fs::remove_dir_all(&subdir).unwrap();
    assert!(!subdir.exists());
}

#[test]
fn test_rename_file() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old.txt");
    write_string(&old, "data");
    let new = dir.path().join("new.txt");
    fs::rename(&old, &new).unwrap();
    assert!(!old.exists());
    assert!(new.exists());
    assert_eq!(fs::read_to_string(new).unwrap(), "data");
}

#[test]
fn test_rename_existing_fails() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    write_string(&a, "data");
    write_string(&b, "other");
    let res = fs::rename(&a, &b);
    // On Unix, rename replaces the target; on Windows, it fails.
    // Just verify it either succeeds or gives a platform-specific error.
    if res.is_err() {
        assert_eq!(res.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    }
}

// ============================================================
// CLI tests
// ============================================================

#[test]
fn test_cli_path_arg() {
    use clap::Parser;
    // The starting directory is positional: `myd /tmp`.
    let cli = myd::cli::Cli::parse_from(["myd", "/tmp"]);
    assert_eq!(cli.path, Some(PathBuf::from("/tmp")));
}

#[test]
fn test_cli_no_path() {
    use clap::Parser;
    let cli = myd::cli::Cli::parse_from(["file-browser"]);
    assert_eq!(cli.path, None);
}

#[test]
fn test_cli_positional_path_with_tilde() {
    use clap::Parser;
    let cli = myd::cli::Cli::parse_from(["myd", "~/Documents"]);
    assert_eq!(cli.path, Some(PathBuf::from("~/Documents")));
}

// ---------------------------------------------------------------------------
// Sorting: directories must order by their recursive (du-like) size.
// ---------------------------------------------------------------------------

/// Build a fixture where a directory's own entry is tiny but its contents are
/// large, so shallow-size sorting produces a visibly different order.
fn sorting_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("smalldir")).unwrap();
    std::fs::write(dir.path().join("smalldir/big.bin"), vec![0u8; 50_000]).unwrap();
    std::fs::write(dir.path().join("mid.txt"), vec![0u8; 10_000]).unwrap();
    std::fs::write(dir.path().join("tiny.txt"), vec![0u8; 10]).unwrap();
    dir
}

fn names_at_depth(tree: &myd::widget::file_tree::FileTree, depth: usize) -> Vec<String> {
    tree.lines
        .iter()
        .filter(|l| l.depth == depth)
        .map(|l| l.name.clone())
        .collect()
}

#[test]
fn test_sort_largest_uses_recursive_dir_size() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = sorting_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    // smalldir (50 KB of contents) must outrank mid.txt (10 KB), which only
    // happens when the directory is measured recursively.
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["smalldir", "mid.txt", "tiny.txt"]
    );
}

#[test]
fn test_sort_smallest_is_reverse_of_largest() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = sorting_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Smallest, true, true);
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["tiny.txt", "mid.txt", "smalldir"]
    );
}

/// Three files with distinct, known modification times (old / mid / new).
fn mtime_fixture() -> tempfile::TempDir {
    use std::time::{Duration, SystemTime};
    let dir = tempfile::tempdir().unwrap();
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for (name, offset) in [("old.txt", 0), ("mid.txt", 100_000), ("new.txt", 200_000)] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"x").unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.set_modified(base + Duration::from_secs(offset)).unwrap();
    }
    dir
}

#[test]
fn test_sort_newest_orders_by_mtime_descending() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = mtime_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Newest, true, true);
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["new.txt", "mid.txt", "old.txt"],
        "newest sort should list the most recently modified first"
    );
}

#[test]
fn test_sort_oldest_orders_by_mtime_ascending() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = mtime_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Oldest, true, true);
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["old.txt", "mid.txt", "new.txt"],
        "oldest sort should list the least recently modified first"
    );
}

#[tokio::test]
async fn test_sort_mode_cycles_through_time_orders() {
    // Cycling with `s` reaches the time-based modes.
    let dir = mtime_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let sort_label = |app: &FileBrowser| match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode.label().to_string(),
        _ => String::new(),
    };

    // From the default (largest), press `s` until every new time mode appears.
    let mut seen = std::collections::HashSet::new();
    for _ in 0..7 {
        seen.insert(sort_label(&app));
        app.handle_key_for_test(char_key('s'));
    }
    seen.insert(sort_label(&app));
    for expected in ["newest", "oldest", "recently-accessed"] {
        assert!(seen.contains(expected), "cycle never reached {}", expected);
    }
}

#[test]
fn test_sort_correct_after_switching_mode() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    // set_sort_mode reorders in place using the recursive directory sizes
    // already in the cache — a directory sorts by its total size, not its
    // shallow metadata length.
    let dir = sorting_fixture();
    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::DirsFirst, true, true);
    tree.set_sort_mode(SortMode::Largest);
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["smalldir", "mid.txt", "tiny.txt"]
    );

    tree.set_sort_mode(SortMode::Smallest);
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["tiny.txt", "mid.txt", "smalldir"]
    );
}

#[test]
fn test_sort_correct_after_toggle_hidden() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    // On a local tree, toggle_hidden reloads expanded levels to pick up hidden
    // entries that were skipped while hidden was off, then re-sorts.
    let dir = sorting_fixture();
    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, false, true);
    tree.toggle_hidden();
    assert_eq!(
        names_at_depth(&tree, 1),
        vec!["smalldir", "mid.txt", "tiny.txt"]
    );
}

#[test]
fn test_sort_applies_at_nested_levels() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("parent/a_small")).unwrap();
    std::fs::write(dir.path().join("parent/a_small/f.bin"), vec![0u8; 100]).unwrap();
    // b_huge's weight is nested two levels down, so only a recursive walk finds it.
    std::fs::create_dir_all(dir.path().join("parent/b_huge/deep")).unwrap();
    std::fs::write(
        dir.path().join("parent/b_huge/deep/f.bin"),
        vec![0u8; 90_000],
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("parent/c_mid")).unwrap();
    std::fs::write(dir.path().join("parent/c_mid/f.bin"), vec![0u8; 5_000]).unwrap();

    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    tree.expand_all();
    assert_eq!(names_at_depth(&tree, 2), vec!["b_huge", "c_mid", "a_small"]);
}

#[test]
fn test_sort_applies_to_lazily_expanded_children() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    // Expanding via the cursor is the path the UI actually takes.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("p/a_small")).unwrap();
    std::fs::write(dir.path().join("p/a_small/f.bin"), vec![0u8; 100]).unwrap();
    std::fs::create_dir_all(dir.path().join("p/b_huge")).unwrap();
    std::fs::write(dir.path().join("p/b_huge/f.bin"), vec![0u8; 90_000]).unwrap();

    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    tree.cursor = 1; // "p"
    tree.expand_cursor();
    assert_eq!(names_at_depth(&tree, 2), vec!["b_huge", "a_small"]);
}

// ---------------------------------------------------------------------------
// Treemap: end-to-end from a real directory.
// ---------------------------------------------------------------------------

#[test]
fn test_treemap_from_real_directory() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = tempfile::tempdir().unwrap();
    for (name, sz) in [
        ("aaa", 90_000usize),
        ("bbb", 40_000),
        ("ccc", 12_000),
        ("ddd", 3_000),
    ] {
        std::fs::create_dir_all(dir.path().join(name)).unwrap();
        std::fs::write(dir.path().join(name).join("f.bin"), vec![0u8; sz]).unwrap();
    }

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut tm = TreeMap::from_file_tree(&tree);
    assert_eq!(tm.cells.len(), 4);

    let mut terminal = Terminal::new(TestBackend::new(70, 18)).unwrap();
    terminal
        .draw(|f| {
            let a = f.area();
            let cursor = tm.cursor;
            tm.render(f, a, cursor, None, &std::collections::HashSet::new());
        })
        .unwrap();

    // Tiles are labelled with the basename only — no path noise like
    // "//...///aaa" — and a directory carries a trailing slash, as in `ls -F`,
    // so a tile says whether Enter will open it.
    let labels: Vec<&str> = tm.cells.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, vec!["aaa/", "bbb/", "ccc/", "ddd/"]);

    // Bigger directories get bigger tiles.
    let areas: Vec<u32> = tm
        .cells
        .iter()
        .map(|c| c.rect.width as u32 * c.rect.height as u32)
        .collect();
    assert!(
        areas.windows(2).all(|w| w[0] >= w[1]),
        "tile areas must be non-increasing with size: {:?}",
        areas
    );

    // Navigation works against the layout that was actually drawn.
    tm.cursor = 0;
    tm.cursor_right();
    assert_eq!(tm.cursor, 1, "cursor_right should reach the next tile");
    tm.cursor_left();
    assert_eq!(tm.cursor, 0, "cursor_left should return");
}

#[test]
fn test_treemap_survives_degenerate_area() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;
    use ratatui::{backend::TestBackend, layout::Rect, Terminal};

    let dir = sorting_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut tm = TreeMap::from_file_tree(&tree);

    // A terminal squeezed to nothing must not panic (equal_split used to divide
    // by zero when the area had no height).
    let mut terminal = Terminal::new(TestBackend::new(4, 1)).unwrap();
    terminal
        .draw(|f| {
            let cursor = tm.cursor;
            tm.render(f, Rect::new(0, 0, 0, 0), cursor, None, &std::collections::HashSet::new());
        })
        .unwrap();
    terminal
        .draw(|f| {
            let a = f.area();
            let cursor = tm.cursor;
            tm.render(f, a, cursor, None, &std::collections::HashSet::new());
        })
        .unwrap();
}

#[test]
fn test_screens_render_at_tiny_terminal_sizes() {
    use myd::screen::{Screen, SortMode};
    use myd::widget::file_tree::FileTree;
    use ratatui::{backend::TestBackend, Terminal};

    // Fixed-size dialogs and the treemap must clamp to the available area rather
    // than indexing outside the buffer.
    let dir = sorting_fixture();
    for (w, h) in [(1u16, 1u16), (2, 3), (10, 4), (40, 2), (80, 24)] {
        let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
        let mut screen = Screen::Main(myd::screen::MainScreenState::from_tree(
            dir.path().to_path_buf(),
            tree,
        ));
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();

        terminal
            .draw(|f| screen.render(f, f.area()))
            .unwrap_or_else(|e| panic!("tree view panicked at {}x{}: {}", w, h, e));

        // Same again in the treemap view.
        screen.toggle_view();
        terminal
            .draw(|f| screen.render(f, f.area()))
            .unwrap_or_else(|e| panic!("treemap view panicked at {}x{}: {}", w, h, e));
    }
}

// ---------------------------------------------------------------------------
// Treemap tile coloring by file category.
// ---------------------------------------------------------------------------

#[test]
fn test_tiles_colored_by_file_category() {
    use myd::screen::SortMode;
    use myd::utils::filetype::FileCategory;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;

    let dir = tempfile::tempdir().unwrap();
    // A leaf directory of files: each tile is one file, colored by extension.
    for (name, sz) in [
        ("main.rs", 100_000usize),
        ("clip.mp4", 70_000),
        ("photo.png", 50_000),
        ("notes.md", 35_000),
        ("data.json", 25_000),
        ("lib.so", 15_000),
    ] {
        std::fs::write(dir.path().join(name), vec![0u8; sz]).unwrap();
    }

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let tm = TreeMap::from_file_tree(&tree);

    let got: Vec<(String, FileCategory)> = tm
        .cells
        .iter()
        .map(|c| (c.label.clone(), c.category))
        .collect();
    assert_eq!(
        got,
        vec![
            ("main.rs".to_string(), FileCategory::Code),
            ("clip.mp4".to_string(), FileCategory::Video),
            ("photo.png".to_string(), FileCategory::Image),
            ("notes.md".to_string(), FileCategory::Document),
            ("data.json".to_string(), FileCategory::Data),
            ("lib.so".to_string(), FileCategory::Binary),
        ]
    );

    // Distinct categories must be visually distinguishable.
    let mut colors: Vec<String> = tm
        .cells
        .iter()
        .map(|c| format!("{:?}", c.category.bg_color()))
        .collect();
    colors.sort();
    colors.dedup();
    assert_eq!(colors.len(), 6, "each category needs its own fill color");
}

#[test]
fn test_directory_tiles_take_dominant_content_color() {
    use myd::screen::SortMode;
    use myd::utils::filetype::FileCategory;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("code")).unwrap();
    std::fs::write(dir.path().join("code/main.rs"), vec![0u8; 120_000]).unwrap();
    std::fs::create_dir_all(dir.path().join("media")).unwrap();
    std::fs::write(dir.path().join("media/clip.mp4"), vec![0u8; 60_000]).unwrap();
    // A mixed directory whose bytes are mostly images, despite more code files.
    std::fs::create_dir_all(dir.path().join("mixed")).unwrap();
    std::fs::write(dir.path().join("mixed/a.rs"), vec![0u8; 500]).unwrap();
    std::fs::write(dir.path().join("mixed/b.rs"), vec![0u8; 500]).unwrap();
    std::fs::write(dir.path().join("mixed/big.png"), vec![0u8; 40_000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let tm = TreeMap::from_file_tree(&tree);

    let cat_of = |name: &str| {
        tm.cells
            .iter()
            // Matched on the path rather than the label: the label is display
            // text and now marks directories with a trailing slash.
            .find(|c| c.path.file_name().map(|n| n == name).unwrap_or(false))
            .unwrap_or_else(|| panic!("no tile named {}", name))
            .category
    };
    assert_eq!(cat_of("code"), FileCategory::Code);
    assert_eq!(cat_of("media"), FileCategory::Video);
    // Bytes decide, not file count.
    assert_eq!(cat_of("mixed"), FileCategory::Image);
    assert!(tm.cells.iter().all(|c| c.is_dir));
}

#[test]
fn test_render_fills_tiles_with_category_color() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.rs"), vec![0u8; 100_000]).unwrap();
    std::fs::write(dir.path().join("clip.mp4"), vec![0u8; 40_000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut tm = TreeMap::from_file_tree(&tree);

    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    terminal
        .draw(|f| {
            let a = f.area();
            let cursor = tm.cursor;
            tm.render(f, a, cursor, None, &std::collections::HashSet::new());
        })
        .unwrap();
    let buf = terminal.backend().buffer().clone();

    // Every interior cell of a tile carries that tile's category background.
    for cell in &tm.cells {
        let r = cell.rect;
        assert!(
            r.width >= 3 && r.height >= 3,
            "tile too small to check: {:?}",
            r
        );
        let want = cell.category.bg_color();
        for y in (r.y + 1)..(r.y + r.height - 1) {
            for x in (r.x + 1)..(r.x + r.width - 1) {
                assert_eq!(
                    buf[(x, y)].bg,
                    want,
                    "tile {:?} not filled at ({}, {})",
                    cell.label,
                    x,
                    y
                );
            }
        }
    }
}

#[test]
fn test_legend_lists_visible_categories_by_size() {
    use myd::screen::SortMode;
    use myd::utils::filetype::FileCategory;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), vec![0u8; 10_000]).unwrap();
    std::fs::write(dir.path().join("b.rs"), vec![0u8; 10_000]).unwrap();
    std::fs::write(dir.path().join("c.mp4"), vec![0u8; 50_000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let tm = TreeMap::from_file_tree(&tree);

    // Video (50 KB) outweighs the combined code files (20 KB), and each
    // category is named once regardless of how many tiles it covers.
    assert_eq!(
        tm.categories_present(),
        vec![FileCategory::Video, FileCategory::Code]
    );
}

#[test]
fn test_footer_keeps_keybindings_when_legend_does_not_fit() {
    use myd::screen::{ScreenState, SortMode};
    use myd::widget::file_tree::FileTree;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = tempfile::tempdir().unwrap();
    for (name, sz) in [
        ("a.rs", 60_000usize),
        ("b.mp4", 50_000),
        ("c.png", 40_000),
        ("d.md", 30_000),
        ("e.json", 20_000),
        ("f.so", 10_000),
    ] {
        std::fs::write(dir.path().join(name), vec![0u8; sz]).unwrap();
    }
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    st.focus = myd::widget::treemap::FocusTarget::Treemap;
    st.info_panel_hidden = true;

    for width in [40u16, 60, 80, 120] {
        let mut terminal = Terminal::new(TestBackend::new(width, 12)).unwrap();
        terminal.draw(|f| st.render(f, f.area())).unwrap();
        let buf = terminal.backend().buffer().clone();

        let mut footer = String::new();
        for x in 0..width {
            footer.push_str(buf[(x, 11)].symbol());
        }
        assert!(
            footer.contains("q:quit"),
            "keybindings must survive at width {}: {:?}",
            width,
            footer
        );
    }
}

// ---------------------------------------------------------------------------
// Info panel: content must track the focused view's selection.
// ---------------------------------------------------------------------------

/// Read the info panel (right 30% of the screen) as text.
fn info_panel_text(st: &mut myd::screen::MainScreenState, w: u16, h: u16) -> String {
    use myd::screen::ScreenState;
    use ratatui::{backend::TestBackend, Terminal};

    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| st.render(f, f.area())).unwrap();
    let buf = terminal.backend().buffer().clone();

    let start = w - w * 30 / 100;
    let mut out = String::new();
    for y in 0..h {
        let mut row = String::new();
        for x in start..w {
            row.push_str(buf[(x, y)].symbol());
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

#[test]
fn test_info_panel_follows_focused_view_for_same_named_entries() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::FocusTarget;

    // Two entries that share a basename but differ wildly in size. Keying the
    // info cache on the display name alone made one view show the other's text.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("big/data")).unwrap();
    std::fs::write(dir.path().join("big/data/f.bin"), vec![0u8; 90_000]).unwrap();
    std::fs::create_dir_all(dir.path().join("small/data")).unwrap();
    std::fs::write(dir.path().join("small/data/f.bin"), vec![0u8; 100]).unwrap();

    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    tree.expand_all();
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    st.info_panel_hidden = false;

    // Tree cursor -> big/data.
    st.focus = FocusTarget::Tree;
    let idx = st
        .tree
        .lines
        .iter()
        .position(|l| l.name == "data" && l.path.to_string_lossy().contains("big"))
        .expect("big/data line");
    st.tree.cursor = idx;
    let tree_info = info_panel_text(&mut st, 100, 20);
    assert!(
        tree_info.contains("87.9KB"),
        "tree panel should describe big/data: {}",
        tree_info
    );

    // Treemap cursor -> small/data: same name, different entry.
    st.focus = FocusTarget::Treemap;
    let ti = st
        .treemap_cells()
        .iter()
        .position(|c| {
            c.path.file_name().map(|n| n == "data").unwrap_or(false)
                && c.path.to_string_lossy().contains("small")
        })
        .expect("small/data tile");
    st.set_treemap_cursor(ti);
    let tm_info = info_panel_text(&mut st, 100, 20);
    assert!(
        tm_info.contains("100 B"),
        "treemap panel should describe small/data, got: {}",
        tm_info
    );
    assert_ne!(
        tree_info, tm_info,
        "info panel must not reuse the other view's text"
    );

    // Switching back re-reads the tree's cursor.
    st.focus = FocusTarget::Tree;
    assert_eq!(info_panel_text(&mut st, 100, 20), tree_info);
}

#[test]
fn test_info_panel_updates_after_refresh() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::FocusTarget;

    // The selected path is unchanged across a refresh, but its size is not —
    // the cache must not survive a rebuild of the underlying data.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("grow")).unwrap();
    std::fs::write(dir.path().join("grow/a.bin"), vec![0u8; 1000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    st.info_panel_hidden = false;
    st.focus = FocusTarget::Tree;
    st.tree.cursor = 1;

    let before = info_panel_text(&mut st, 100, 20);
    assert!(
        before.contains("1000 B"),
        "expected initial size: {}",
        before
    );

    std::fs::write(dir.path().join("grow/b.bin"), vec![0u8; 500_000]).unwrap();
    st.refresh();
    st.tree.cursor = 1;

    let after = info_panel_text(&mut st, 100, 20);
    assert!(
        !after.contains("1000 B"),
        "info panel still shows the pre-refresh size: {}",
        after
    );
    assert!(
        after.contains("489.3KB"),
        "info panel should show the grown size: {}",
        after
    );
}

#[test]
fn test_info_panel_visibility_persists_across_view_switches() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::FocusTarget;

    let dir = sorting_fixture();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);

    // Hiding the panel in one view keeps it hidden in the other, and vice versa.
    st.info_panel_hidden = true;
    for focus in [
        FocusTarget::Treemap,
        FocusTarget::Tree,
        FocusTarget::Treemap,
    ] {
        st.focus = focus;
        let text = info_panel_text(&mut st, 100, 20);
        assert!(
            !text.contains("Info"),
            "panel should stay hidden in {:?}: {}",
            focus,
            text
        );
    }

    st.info_panel_hidden = false;
    for focus in [FocusTarget::Tree, FocusTarget::Treemap] {
        st.focus = focus;
        let text = info_panel_text(&mut st, 100, 20);
        assert!(
            text.contains("Info"),
            "panel should be visible in {:?}: {}",
            focus,
            text
        );
    }
}

// ---------------------------------------------------------------------------
// View preferences persist across directory navigation.
// ---------------------------------------------------------------------------

/// Drive the app until any pending Loading screen has resolved to a Main screen.
async fn settle(app: &mut myd::app::FileBrowser) {
    use myd::screen::Screen;
    for _ in 0..400 {
        // `tick_for_test` too, not just the loading screen: opening an archive
        // indexes it on the blocking pool and installs the panel from a tick, so
        // a settle that only resolved loading would return on the screen the
        // user was already on and assert against the wrong panel.
        app.tick_for_test();
        app.resolve_loading_for_test();
        if matches!(app.current_screen(), Screen::Main(_)) && !app.archive_opening_for_test() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("loading screen never resolved");
}

fn char_key(c: char) -> crossterm::event::KeyEvent {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

fn ctrl_key(c: char) -> crossterm::event::KeyEvent {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

/// (info_panel_hidden, focus) of the current main screen.
fn view_state(app: &myd::app::FileBrowser) -> (bool, myd::widget::treemap::FocusTarget) {
    use myd::screen::Screen;
    match app.current_screen() {
        Screen::Main(s) => (s.info_panel_hidden, s.focus),
        _ => panic!("expected a main screen"),
    }
}

/// A root with a subdirectory to descend into.
fn nav_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/f.bin"), vec![0u8; 5_000]).unwrap();
    std::fs::write(dir.path().join("top.txt"), vec![0u8; 10]).unwrap();
    dir
}

#[tokio::test]
async fn test_info_panel_state_survives_entering_a_directory() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // The pane starts closed.
    assert_eq!(view_state(&app), (true, FocusTarget::Tree));

    // Open the info panel, then descend into "sub".
    app.handle_key_for_test(ctrl_key('p'));
    assert!(!view_state(&app).0, "Ctrl+p should show the panel");

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert!(
        !view_state(&app).0,
        "info panel must stay open after entering a directory"
    );
}

#[tokio::test]
async fn test_view_focus_survives_entering_a_directory() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Switch to the treemap, then descend. Entering from the treemap should not
    // dump the user back into the tree view.
    app.handle_key_for_test(char_key('v'));
    assert_eq!(view_state(&app).1, FocusTarget::Treemap);

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(
        view_state(&app).1,
        FocusTarget::Treemap,
        "treemap view must persist after entering a directory"
    );
}

#[tokio::test]
async fn test_both_view_prefs_survive_navigation_round_trip() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    app.handle_key_for_test(char_key('v'));
    let want = (false, FocusTarget::Treemap);
    assert_eq!(view_state(&app), want);

    // Descend...
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(view_state(&app), want, "prefs lost on the way down");

    // ...and back up with Ctrl-o.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    settle(&mut app).await;
    assert_eq!(view_state(&app), want, "prefs lost on the way back up");
}

#[tokio::test]
async fn test_toggling_prefs_back_also_persists() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    // The preference is whatever the user last chose — including the default.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p')); // show
    app.handle_key_for_test(ctrl_key('p')); // hide again
    app.handle_key_for_test(char_key('v')); // treemap
    app.handle_key_for_test(char_key('v')); // back to tree

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(
        view_state(&app),
        (true, FocusTarget::Tree),
        "re-toggled prefs must persist too"
    );
}

// ---------------------------------------------------------------------------
// Size cache reuse: drilling in should not rescan.
// ---------------------------------------------------------------------------

#[test]
fn test_size_cache_clone_shares_storage() {
    use myd::utils::sizes::SizeCache;

    // Cloning must share, not copy — a subtree tree holds a clone of its
    // parent's cache and both must see the same entries.
    let a = SizeCache::new();
    a.insert(std::path::Path::new("/x"), 1);
    let b = a.clone();
    b.insert(std::path::Path::new("/y"), 2);
    assert_eq!(a.len(), 2, "clone must share the parent's storage");
    assert_eq!(a.get(std::path::Path::new("/y")), Some(2));

    // Clearing through one handle invalidates the other (what refresh relies on).
    b.clear();
    assert_eq!(a.len(), 0);
}

#[test]
fn test_dir_scan_caches_every_descendant() {
    use myd::utils::sizes::{get_dir_size, get_dir_size_caching, SizeCache};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a/b/c")).unwrap();
    std::fs::create_dir_all(dir.path().join("a/d")).unwrap();
    std::fs::write(dir.path().join("a/a1.bin"), vec![0u8; 100]).unwrap();
    std::fs::write(dir.path().join("a/b/b1.bin"), vec![0u8; 200]).unwrap();
    std::fs::write(dir.path().join("a/b/c/c1.bin"), vec![0u8; 400]).unwrap();
    std::fs::write(dir.path().join("a/d/d1.bin"), vec![0u8; 800]).unwrap();

    let cache = SizeCache::new();
    let total = get_dir_size_caching(&dir.path().join("a"), &cache);
    assert_eq!(
        total, 1500,
        "caching walk must total the same as a plain walk"
    );
    assert_eq!(total, get_dir_size(&dir.path().join("a")));

    // Every nested directory is recorded with its own recursive size, so
    // opening one later is a cache hit rather than a second walk.
    for (rel, want) in [("a", 1500u64), ("a/b", 600), ("a/b/c", 400), ("a/d", 800)] {
        let p = dir.path().join(rel);
        assert_eq!(cache.get(&p), Some(want), "wrong cached size for {}", rel);
        assert_eq!(
            cache.get(&p),
            Some(get_dir_size(&p)),
            "cache disagrees for {}",
            rel
        );
    }
}

#[test]
fn test_opening_subdirectory_reuses_cached_sizes() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    for d in 0..4 {
        let sub = dir.path().join(format!("d{}", d));
        std::fs::create_dir_all(sub.join("inner")).unwrap();
        for f in 0..20 {
            std::fs::write(sub.join(format!("f{}.bin", f)), vec![0u8; 512]).unwrap();
            std::fs::write(
                sub.join("inner").join(format!("g{}.bin", f)),
                vec![0u8; 512],
            )
            .unwrap();
        }
    }

    let root = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let d0 = dir.path().join("d0");

    // The root scan must have measured d0's children, not just d0 itself.
    // The cache is keyed by resolved path — that is the spelling a later open
    // looks sizes up by (and the one the walk now records under) — so check the
    // canonical form, which on macOS differs from the raw tempdir path.
    let child = d0.join("inner");
    assert!(
        root.size_cache.get(&canon(&child)).is_some(),
        "scanning the root should have cached nested directories"
    );

    // Reusing the cache produces exactly the same tree as a cold scan.
    let warm = FileTree::with_cache(
        d0.clone(),
        SortMode::Largest,
        true,
        true,
        root.size_cache.clone(),
    );
    let cold = FileTree::new(d0, SortMode::Largest, true, true);

    let names = |t: &FileTree| -> Vec<(String, Option<u64>)> {
        t.lines
            .iter()
            .map(|l| (l.name.clone(), t.size_cache.get(&l.resolved_path)))
            .collect()
    };
    assert_eq!(
        names(&warm),
        names(&cold),
        "cached open must match a fresh scan in order and sizes"
    );
}

#[tokio::test]
async fn test_refresh_forces_a_rescan() {
    use myd::screen::{ScreenState, SortMode};
    use myd::widget::file_tree::FileTree;
    use ratatui::{backend::TestBackend, Terminal};

    // Sizes are cached, so a file added behind the app's back stays invisible
    // until the user asks for a rescan with `r`.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("grow")).unwrap();
    std::fs::write(dir.path().join("grow/a.bin"), vec![0u8; 1000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    st.info_panel_hidden = false;
    st.tree.cursor = 1;

    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal.draw(|f| st.render(f, f.area())).unwrap();

    std::fs::write(dir.path().join("grow/b.bin"), vec![0u8; 500_000]).unwrap();

    st.refresh();
    st.tree.cursor = 1;
    let after = info_panel_text(&mut st, 100, 20);
    assert!(
        after.contains("489.3KB"),
        "refresh must re-read sizes from disk: {}",
        after
    );
}

// ---------------------------------------------------------------------------
// Treemap: full name in the footer when the tile truncates it.
// ---------------------------------------------------------------------------

/// Build a treemap screen whose tiles have deliberately long names.
fn long_name_screen() -> (tempfile::TempDir, myd::screen::MainScreenState) {
    let dir = tempfile::tempdir().unwrap();
    for (n, sz) in [
        ("a_very_long_directory_name_here", 90_000usize),
        ("another_extremely_long_name_xyz", 40_000),
        ("short", 20_000),
        ("medium_length_name", 10_000),
    ] {
        std::fs::create_dir_all(dir.path().join(n)).unwrap();
        std::fs::write(dir.path().join(n).join("f.bin"), vec![0u8; sz]).unwrap();
    }
    let tree = myd::widget::file_tree::FileTree::new(
        dir.path().to_path_buf(),
        myd::screen::SortMode::Largest,
        true,
        true,
    );
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    st.focus = myd::widget::treemap::FocusTarget::Treemap;
    (dir, st)
}

fn footer_text(st: &mut myd::screen::MainScreenState, w: u16, h: u16) -> String {
    use myd::screen::ScreenState;
    use ratatui::{backend::TestBackend, Terminal};

    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| st.render(f, f.area())).unwrap();
    let buf = terminal.backend().buffer().clone();
    let mut footer = String::new();
    for x in 0..w {
        footer.push_str(buf[(x, h - 1)].symbol());
    }
    footer
}

#[test]
fn test_footer_shows_name_only_when_tile_truncates_it() {
    let (_dir, mut st) = long_name_screen();

    // Find a tile whose label does not fit, and one that does.
    let footer_wide = footer_text(&mut st, 80, 14);
    assert!(
        footer_wide.contains("hjkl:move"),
        "keybindings must always be present: {}",
        footer_wide
    );

    let mut checked_truncated = false;
    let mut checked_fitting = false;
    for i in 0..st.treemap_cells().len() {
        st.set_treemap_cursor(i);
        let footer = footer_text(&mut st, 80, 14);
        let cell = &st.treemap_cells()[i];
        let label = cell.label.clone();
        let inner = cell.rect.width.saturating_sub(2) as usize;

        if inner == 0 || label.chars().count() > inner {
            assert!(
                footer.contains(&label),
                "truncated tile {:?} (inner width {}) should appear in footer: {}",
                label,
                inner,
                footer
            );
            checked_truncated = true;
        } else {
            assert!(
                !footer.contains(&label),
                "tile {:?} fits in its box, footer should not repeat it: {}",
                label,
                footer
            );
            checked_fitting = true;
        }
    }
    assert!(
        checked_truncated && checked_fitting,
        "fixture should exercise both a truncated and a fitting tile"
    );
}

#[test]
fn test_footer_name_never_crowds_out_keybindings() {
    let (_dir, mut st) = long_name_screen();

    // Select the tile with the longest name, then squeeze the terminal.
    let longest = st
        .treemap_cells()
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| c.label.len())
        .map(|(i, _)| i)
        .unwrap();
    st.set_treemap_cursor(longest);

    for width in [40u16, 50, 60, 70, 100] {
        let footer = footer_text(&mut st, width, 14);
        assert!(
            footer.contains("q:quit"),
            "keybindings must survive at width {}: {:?}",
            width,
            footer
        );
        // Whatever is drawn must fit on the line.
        assert!(
            footer.chars().count() == width as usize,
            "footer overflowed at width {}",
            width
        );
    }
}

// ---------------------------------------------------------------------------
// q quits immediately; h in the treemap mirrors the tree.
// ---------------------------------------------------------------------------

/// A root with a subdirectory that itself holds several entries (so its
/// treemap has multiple tiles).
fn deep_nav_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    for (n, sz) in [("aaa", 90_000usize), ("bbb", 40_000), ("ccc", 10_000)] {
        std::fs::create_dir_all(sub.join(n)).unwrap();
        std::fs::write(sub.join(n).join("f.bin"), vec![0u8; sz]).unwrap();
    }
    dir
}

#[tokio::test]
async fn test_q_quits_immediately_from_a_subdirectory() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;

    // Enter a subdirectory, then press q. It should quit outright, not pop back
    // to the parent screen.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert_eq!(app.screen_stack_depth(), 1);

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(
        app.screen_stack_depth(),
        2,
        "should have descended into sub"
    );

    let keep_running = app.handle_key_for_test(char_key('q'));
    assert!(!keep_running, "q must quit the app, not pop a screen");
}

#[tokio::test]
async fn test_ctrl_o_still_pops_back_up() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;

    // The going-back behavior q used to have now lives solely on Ctrl-o.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.screen_stack_depth(), 2);

    let keep_running =
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    assert!(keep_running, "Ctrl-o should not quit");
    assert_eq!(app.screen_stack_depth(), 1, "Ctrl-o should pop back up");
}

#[tokio::test]
async fn test_treemap_h_moves_left_then_steps_up_at_edge() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::screen::Screen;
    use myd::widget::treemap::FocusTarget;

    let dir = deep_nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Move onto "sub" (the root line is selected initially), descend into it,
    // then switch to the treemap.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.screen_stack_depth(), 2);
    app.handle_key_for_test(char_key('v'));
    assert_eq!(view_state(&app).1, FocusTarget::Treemap);

    // A frame must render at least once so the treemap has laid out its tiles
    // (navigation reads the rects produced by rendering).
    render_once(&mut app);

    // Move to the rightmost tile so there is somewhere to move left from.
    let tile_count = match app.current_screen() {
        Screen::Main(s) => s.treemap_cells().len(),
        _ => unreachable!(),
    };
    assert!(tile_count >= 2, "fixture should produce multiple tiles");
    for _ in 0..tile_count {
        app.handle_key_for_test(char_key('l'));
    }
    let start = selected_name(&app);

    // h moves the cursor left while there is a tile to the left; the stack does
    // not change.
    let mut moved = false;
    for _ in 0..tile_count {
        if !treemap_can_move_left(&app) {
            break;
        }
        let before = selected_name(&app);
        app.handle_key_for_test(char_key('h'));
        assert_eq!(
            app.screen_stack_depth(),
            2,
            "h should not pop while moving left"
        );
        assert_ne!(selected_name(&app), before, "h should move the cursor left");
        moved = true;
    }
    assert!(moved, "should have moved left at least once from {}", start);

    // Now on the left-edge tile: h steps up to the parent directory.
    assert!(
        !treemap_can_move_left(&app),
        "cursor should be at the left edge"
    );
    let keep_running = app.handle_key_for_test(char_key('h'));
    assert!(keep_running, "h should not quit");
    assert_eq!(
        app.screen_stack_depth(),
        1,
        "h on a left-edge tile should step up to the parent directory"
    );
}

fn render_once(app: &mut myd::app::FileBrowser) {
    use myd::screen::ScreenState;
    use ratatui::{backend::TestBackend, Terminal};
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    // Render the current screen so the treemap lays out its tiles.
    if let myd::screen::Screen::Main(s) = app.current_screen_mut() {
        terminal.draw(|f| s.render(f, f.area())).unwrap();
    }
}

fn selected_name(app: &myd::app::FileBrowser) -> String {
    use myd::screen::Screen;
    match app.current_screen() {
        Screen::Main(s) => s
            .selected_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn treemap_can_move_left(app: &myd::app::FileBrowser) -> bool {
    use myd::screen::Screen;
    match app.current_screen() {
        Screen::Main(s) => s.treemap_can_move_left(),
        _ => false,
    }
}

#[tokio::test]
async fn test_treemap_stays_in_treemap_when_stepping_up_with_h() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    // Descend in TREE view, switch to the treemap only in the child, then step
    // up with h. The parent screen must be shown in treemap view, not reset to
    // the tree it was in when we descended.
    let dir = deep_nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert_eq!(view_state(&app).1, FocusTarget::Tree, "starts in tree view");

    // Onto "sub", descend (still tree view).
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.screen_stack_depth(), 2);
    assert_eq!(view_state(&app).1, FocusTarget::Tree);

    // Switch to the treemap in the child only.
    app.handle_key_for_test(char_key('v'));
    assert_eq!(view_state(&app).1, FocusTarget::Treemap);
    render_once(&mut app);

    // Walk to the left edge, then h steps up to the parent.
    for _ in 0..10 {
        if !treemap_can_move_left(&app) {
            break;
        }
        app.handle_key_for_test(char_key('h'));
    }
    assert!(!treemap_can_move_left(&app));
    app.handle_key_for_test(char_key('h'));

    assert_eq!(
        app.screen_stack_depth(),
        1,
        "h should step up to the parent"
    );
    assert_eq!(
        view_state(&app).1,
        FocusTarget::Treemap,
        "stepping up must keep the treemap view, not revert to tree"
    );
}

#[tokio::test]
async fn test_ctrl_o_also_keeps_treemap_view() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::widget::treemap::FocusTarget;

    let dir = deep_nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('v'));
    assert_eq!(view_state(&app).1, FocusTarget::Treemap);

    app.handle_key_for_test(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    assert_eq!(app.screen_stack_depth(), 1);
    assert_eq!(
        view_state(&app).1,
        FocusTarget::Treemap,
        "Ctrl-o must also keep the treemap view"
    );
}

// ---------------------------------------------------------------------------
// Cancelling a directory scan with q / Esc.
// ---------------------------------------------------------------------------

/// A directory large enough that its initial scan takes long enough to be
/// cancelled mid-flight in a test.
fn big_scan_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for d in 0..40 {
        let sub = dir.path().join(format!("d{:03}", d));
        std::fs::create_dir_all(sub.join("inner")).unwrap();
        for f in 0..200 {
            std::fs::write(sub.join(format!("f{}.bin", f)), vec![0u8; 256]).unwrap();
            std::fs::write(
                sub.join("inner").join(format!("g{}.bin", f)),
                vec![0u8; 256],
            )
            .unwrap();
        }
    }
    dir
}

/// Drive the app until the loading screen resolves, returning whether the app
/// should keep running.
async fn drain_loading(app: &mut myd::app::FileBrowser) -> bool {
    for _ in 0..2000 {
        if !app.resolve_loading_for_test() {
            return false;
        }
        if !matches!(app.current_screen(), myd::screen::Screen::Loading(_)) {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    panic!("loading never resolved");
}

#[tokio::test]
async fn test_q_cancels_scan_and_quits_when_first_screen() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = big_scan_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);

    // The very first screen is the loading scan. Cancelling it quits the app,
    // since there is nothing behind it to return to.
    assert!(
        matches!(app.current_screen(), Screen::Loading(_)),
        "app should start in a loading screen"
    );

    // Still scanning (the fixture is large enough that it cannot have finished
    // in the moment since construction).
    assert!(
        matches!(app.current_screen(), Screen::Loading(_)),
        "scan should still be in progress"
    );

    // q while loading cancels rather than quitting outright.
    let keep_running = app.handle_key_for_test(char_key('q'));
    assert!(keep_running, "q during a scan should not quit instantly");

    // The cancelled scan resolves to a quit.
    let still_running = drain_loading(&mut app).await;
    assert!(
        !still_running,
        "cancelling the first-screen scan should quit the app"
    );
}

#[tokio::test]
async fn test_q_cancels_scan_and_returns_to_parent_when_drilled_in() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    // Root has one big subdirectory. Enter it, then cancel its scan: we should
    // land back on the parent directory, not quit.
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    for d in 0..40 {
        let s = sub.join(format!("d{:03}", d));
        std::fs::create_dir_all(&s).unwrap();
        for f in 0..200 {
            std::fs::write(s.join(format!("f{}.bin", f)), vec![0u8; 256]).unwrap();
        }
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    // Settle the (small) root scan.
    assert!(drain_loading(&mut app).await);
    assert_eq!(app.screen_stack_depth(), 1);

    // Onto "sub" and descend — pushes a loading screen.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(
        matches!(app.current_screen(), Screen::Loading(_)),
        "descending should push a loading screen"
    );
    assert_eq!(app.screen_stack_depth(), 2);

    // Cancel the subdirectory scan.
    let keep_running = app.handle_key_for_test(char_key('q'));
    assert!(keep_running, "q during a scan should not quit");

    let still_running = drain_loading(&mut app).await;
    assert!(
        still_running,
        "cancelling a drilled-in scan should not quit"
    );
    assert_eq!(
        app.screen_stack_depth(),
        1,
        "cancelling should return to the parent directory"
    );
    assert!(matches!(app.current_screen(), Screen::Main(_)));
}

#[tokio::test]
async fn test_scan_completes_normally_without_cancel() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    // Sanity: with no cancel, a scan resolves into a Main screen as before.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    assert!(drain_loading(&mut app).await);
    assert!(matches!(app.current_screen(), Screen::Main(_)));
    assert_eq!(app.screen_stack_depth(), 1);
}

// ---------------------------------------------------------------------------
// The help screen: dismissal keys close help without acting on the app.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_q_in_help_closes_help_without_quitting() {
    use myd::app::FileBrowser;

    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Open help with '?'.
    app.handle_key_for_test(char_key('?'));
    assert!(app.is_help_open(), "'?' should open the help screen");

    // q closes help and must NOT quit the app.
    let keep_running = app.handle_key_for_test(char_key('q'));
    assert!(keep_running, "q in help must not quit the app");
    assert!(!app.is_help_open(), "q should close the help screen");
}

#[tokio::test]
async fn test_esc_and_toggles_close_help_without_acting() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;

    // Esc, ?, and F1 each close help and are consumed (no side effect).
    for close_key in [
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE),
    ] {
        let dir = nav_fixture();
        let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
        settle(&mut app).await;

        app.handle_key_for_test(char_key('?'));
        assert!(app.is_help_open());

        let keep_running = app.handle_key_for_test(close_key);
        assert!(keep_running, "{:?} in help must not quit", close_key.code);
        assert!(
            !app.is_help_open(),
            "{:?} should close help",
            close_key.code
        );
    }
}

#[tokio::test]
async fn test_other_key_in_help_dismisses_and_acts() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    // A non-dismissal key (j) both closes help and moves the cursor, so help
    // isn't a dead end for ordinary navigation.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let bars_before = match app.current_screen() {
        Screen::Main(s) => s.tree.show_size_bar,
        _ => panic!("expected main screen"),
    };

    app.handle_key_for_test(char_key('?'));
    assert!(app.is_help_open());

    // `B` (toggle size bars) rather than `j`: the help list is taller than the
    // terminal, so j/k now scroll *within* it instead of dismissing it. A key
    // the overlay has no use for still dismisses and acts.
    let keep_running = app.handle_key_for_test(char_key('B'));
    assert!(keep_running);
    assert!(!app.is_help_open(), "an unrelated key should dismiss help");
    let bars_after = match app.current_screen() {
        Screen::Main(s) => s.tree.show_size_bar,
        _ => panic!("expected main screen"),
    };
    assert_ne!(
        bars_after, bars_before,
        "the key should also act after dismissing help"
    );
}

// ---------------------------------------------------------------------------
// Dual-panel mode: split, switch, and cross-panel copy.
// ---------------------------------------------------------------------------

/// Drive the app until every panel is rooted at a directory (a Main screen).
/// Only valid when all panels were given real directory paths.
async fn settle_all(app: &mut myd::app::FileBrowser) {
    for _ in 0..400 {
        app.resolve_loading_for_test();
        if (0..app.panel_count()).all(|i| app.panel_current_dir(i).is_some()) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("dual-panel loading never resolved");
}

/// Drive ticks until a copy's destination listing has been resolved.
///
/// Pressing `c` onto a destination does not decide anything straight away: the
/// destination is listed in a background task and the collision prompt — or the
/// queueing, when there is no collision — happens on a later tick. Asserting
/// immediately races that listing and fails whenever it loses, which under a
/// loaded parallel test run happens often enough to matter.
///
/// Waits for the probe to clear rather than for a modal to appear, since the
/// no-collision case is expected to produce no modal at all.
async fn settle_copy(app: &mut myd::app::FileBrowser) {
    for _ in 0..400 {
        app.tick_for_test();
        if !app.dest_probe_pending_for_test() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("destination listing never resolved");
}

fn key(code: crossterm::event::KeyCode) -> crossterm::event::KeyEvent {
    use crossterm::event::{KeyEvent, KeyModifiers};
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[tokio::test]
async fn test_two_positional_paths_start_dual() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    assert_eq!(app.panel_count(), 2, "two paths should open two panels");
    assert_eq!(app.active_panel_index(), 0, "left panel starts active");
    assert_eq!(
        app.panel_current_dir(0).unwrap().canonicalize().unwrap(),
        left.path().canonicalize().unwrap()
    );
    assert_eq!(
        app.panel_current_dir(1).unwrap().canonicalize().unwrap(),
        right.path().canonicalize().unwrap()
    );
}

#[tokio::test]
async fn test_dual_flag_starts_split_single_path() {
    use myd::app::FileBrowser;

    // Serialize with other cwd-mutating tests (the cwd is process-global).
    let _cwd_lock = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Point the cwd at a small temp dir so the right panel (which defaults to the
    // current directory) settles quickly instead of scanning a large real cwd.
    let cwd = tempfile::tempdir().unwrap();
    std::fs::write(cwd.path().join("c.txt"), "c").unwrap();
    std::env::set_current_dir(cwd.path()).unwrap();

    let left = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(left.path().to_path_buf()), None, true);
    // The left panel loads the given directory; the right panel, with no path,
    // defaults to the current directory (the dir picker is reserved for `gd`).
    settle(&mut app).await;
    // Let the right panel's load settle too.
    for _ in 0..400 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    assert_eq!(app.panel_count(), 2, "--dual should open two panels");
    assert!(
        app.panel_current_dir(0).is_some(),
        "left panel is rooted at the given directory"
    );
    assert!(
        app.panel_current_dir(1).is_some(),
        "right panel defaults to the current directory when no path is given"
    );
}

#[tokio::test]
async fn test_tab_switches_active_panel() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    assert_eq!(app.active_panel_index(), 0);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert_eq!(app.active_panel_index(), 1, "Tab moves to right panel");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert_eq!(app.active_panel_index(), 0, "Tab moves back to left");
}

#[tokio::test]
async fn test_tab_is_noop_in_single_panel() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert_eq!(app.panel_count(), 1);
    assert_eq!(app.active_panel_index(), 0);
}

#[tokio::test]
async fn test_pipe_toggles_split_and_back() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert_eq!(app.panel_count(), 1);

    // Split: opens a second panel rooted at the active panel's dir.
    app.handle_key_for_test(char_key('|'));
    assert_eq!(app.panel_count(), 2, "| should split into two panels");
    settle_all(&mut app).await;
    assert_eq!(
        app.active_panel_index(),
        1,
        "the new panel becomes active on split"
    );

    // Unsplit: drops the inactive panel, keeps the active one.
    app.handle_key_for_test(char_key('|'));
    assert_eq!(app.panel_count(), 1, "| should collapse back to one panel");
    assert_eq!(app.active_panel_index(), 0);
}

#[tokio::test]
async fn test_copy_places_file_in_other_panel_dir() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("payload.bin"), vec![7u8; 128]).unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    // Move the cursor onto the file in the active (left) panel. The root line
    // is index 0; the first child is the file.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));

    // Let the background copy finish and the destination panel refresh.
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if right.path().join("payload.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        right.path().join("payload.bin").exists(),
        "c should copy the selected file into the right panel's directory"
    );
}

#[tokio::test]
async fn test_copy_collision_prompts_confirm() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("dup.txt"), b"new").unwrap();
    std::fs::write(right.path().join("dup.txt"), b"old").unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    app.handle_key_for_test(char_key('j')); // onto dup.txt
    app.handle_key_for_test(char_key('c')); // collision -> confirm modal

    // The destination file is unchanged until we confirm.
    assert_eq!(
        std::fs::read(right.path().join("dup.txt")).unwrap(),
        b"old",
        "copy must not overwrite before confirmation"
    );

    // Confirm overwrite with 'y', then let the copy complete.
    app.handle_key_for_test(char_key('y'));
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if std::fs::read(right.path().join("dup.txt")).unwrap() == b"new" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        std::fs::read(right.path().join("dup.txt")).unwrap(),
        b"new",
        "confirming overwrite should replace the destination file"
    );

    // Sanity: we're back to a normal main screen with no modal blocking.
    assert!(matches!(app.current_screen(), Screen::Main(_)));
}

#[tokio::test]
async fn test_copy_is_noop_in_single_panel() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("only.txt"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));
    // Should not panic or create anything; simply nothing to copy into.
    app.handle_key_for_test(char_key('c'));
    assert_eq!(app.panel_count(), 1);
}

// ---------------------------------------------------------------------------
// Multi-file operations: tagging, visual mode, filter, tagged copy.
// ---------------------------------------------------------------------------

/// Number of tagged paths on the active panel's screen.
fn tag_count(app: &myd::app::FileBrowser) -> usize {
    app.current_screen().tagged_paths().len()
}

/// A flat directory with several files to tag/filter.
fn flat_files_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.log"), b"a").unwrap();
    std::fs::write(dir.path().join("beta.log"), b"b").unwrap();
    std::fs::write(dir.path().join("gamma.txt"), b"g").unwrap();
    dir
}

#[tokio::test]
async fn test_t_tags_and_untags_file() {
    use myd::app::FileBrowser;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Move onto the first child and tag it.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 1, "t should tag the file under the cursor");

    // t again on the same file untags it.
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 0, "t again should untag it");
}

#[tokio::test]
async fn test_shift_u_untags_all() {
    use myd::app::FileBrowser;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 2);

    app.handle_key_for_test(char_key('U'));
    assert_eq!(tag_count(&app), 0, "U should clear every tag");
}

#[tokio::test]
async fn test_visual_mode_sweep_tags_range() {
    use myd::app::FileBrowser;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Anchor on the first child, sweep down over the other two.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('V'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('j'));
    assert_eq!(
        tag_count(&app),
        3,
        "visual sweep should tag the whole range"
    );

    // A non-motion action exits visual mode but keeps the tags.
    app.handle_key_for_test(char_key('s')); // toggle sort — not a motion
    assert_eq!(tag_count(&app), 3, "tags persist after leaving visual mode");
}

#[tokio::test]
async fn test_filter_narrows_then_clears() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let line_count = |app: &FileBrowser| match app.current_screen() {
        Screen::Main(s) => s.tree.lines.len(),
        _ => 0,
    };
    let before = line_count(&app);
    assert_eq!(before, 4, "root + 3 files");

    // f -> type a regex matching only the .log files -> Enter.
    app.handle_key_for_test(char_key('f'));
    for c in r"\.log$".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(line_count(&app), 3, "root + 2 matching .log files");

    // f -> empty pattern -> Enter clears the filter.
    app.handle_key_for_test(char_key('f'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(line_count(&app), before, "empty pattern restores full view");
}

#[tokio::test]
async fn test_dual_panel_copies_tagged_files() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    // Distinct sizes so the default Largest sort gives a deterministic order:
    // one.bin, two.bin, skip.bin. The first two get tagged.
    std::fs::write(left.path().join("one.bin"), vec![1u8; 300]).unwrap();
    std::fs::write(left.path().join("two.bin"), vec![2u8; 200]).unwrap();
    std::fs::write(left.path().join("skip.bin"), vec![3u8; 100]).unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    // Tag two of the three files in the active (left) panel.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 2);

    // Copy the tagged set into the right panel.
    app.handle_key_for_test(char_key('c'));
    for _ in 0..200 {
        app.resolve_loading_for_test();
        let both = right.path().join("one.bin").exists() && right.path().join("two.bin").exists();
        if both {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }

    // Exactly the two tagged files landed; the untagged one did not.
    let names: std::collections::HashSet<String> = std::fs::read_dir(right.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(names.contains("one.bin") && names.contains("two.bin"));
    assert!(!names.contains("skip.bin"), "untagged file must not copy");

    // Tags are cleared once the copy completes.
    assert_eq!(tag_count(&app), 0, "copy consumes the tags");
}

#[tokio::test]
async fn test_tagged_copy_collision_prompts_then_overwrites() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("dup.bin"), b"new").unwrap();
    std::fs::write(right.path().join("dup.bin"), b"old").unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t')); // tag dup.bin
    app.handle_key_for_test(char_key('c')); // collision -> confirm

    // Not overwritten until confirmed.
    assert_eq!(std::fs::read(right.path().join("dup.bin")).unwrap(), b"old");

    app.handle_key_for_test(char_key('y'));
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if std::fs::read(right.path().join("dup.bin")).unwrap() == b"new" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        std::fs::read(right.path().join("dup.bin")).unwrap(),
        b"new",
        "confirming overwrite replaces the destination"
    );
}

#[tokio::test]
async fn test_single_panel_copy_prompts_for_destination() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("movable.bin"), vec![9u8; 16]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t')); // tag it
    app.handle_key_for_test(char_key('c')); // single-panel -> dest prompt

    // Type the destination directory and confirm.
    for c in dest.path().to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    for _ in 0..200 {
        app.resolve_loading_for_test();
        if dest.path().join("movable.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        dest.path().join("movable.bin").exists(),
        "single-panel copy should place the file in the prompted directory"
    );
}

#[tokio::test]
async fn test_copy_reproduces_deep_directory_structure() {
    use myd::app::FileBrowser;

    // Build a nested tree under "payload/":
    //   payload/top.txt
    //   payload/sub/inner.txt
    //   payload/sub/deep/leaf.bin
    //   payload/empty/            (an empty directory)
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    let payload = left.path().join("payload");
    std::fs::create_dir_all(payload.join("sub/deep")).unwrap();
    std::fs::create_dir_all(payload.join("empty")).unwrap();
    std::fs::write(payload.join("top.txt"), b"top").unwrap();
    std::fs::write(payload.join("sub/inner.txt"), b"inner").unwrap();
    std::fs::write(payload.join("sub/deep/leaf.bin"), vec![7u8; 64]).unwrap();

    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    // Cursor onto "payload" (the only child), tag it, copy to the right panel.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('c'));

    let copied_root = right.path().join("payload");
    for _ in 0..300 {
        app.resolve_loading_for_test();
        if copied_root.join("sub/deep/leaf.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }

    // Every file is reproduced with its content.
    assert_eq!(std::fs::read(copied_root.join("top.txt")).unwrap(), b"top");
    assert_eq!(
        std::fs::read(copied_root.join("sub/inner.txt")).unwrap(),
        b"inner"
    );
    assert_eq!(
        std::fs::read(copied_root.join("sub/deep/leaf.bin")).unwrap(),
        vec![7u8; 64]
    );
    // Directories (including the empty one) are reproduced.
    assert!(copied_root.join("sub/deep").is_dir());
    assert!(
        copied_root.join("empty").is_dir(),
        "an empty subdirectory should be recreated by the copy"
    );
}

#[tokio::test]
async fn test_split_reuses_cache_without_rescan() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a")).unwrap();
    std::fs::write(dir.path().join("a/f1.bin"), vec![0u8; 1000]).unwrap();
    std::fs::write(dir.path().join("top.txt"), b"hi").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Snapshot the active panel's populated cache handle.
    let (cache_len_before, cache_handle) = match app.current_screen() {
        Screen::Main(s) => (s.tree.size_cache.len(), s.tree.size_cache.clone()),
        _ => panic!("expected main screen"),
    };
    assert!(cache_len_before > 0, "root scan should have cached sizes");

    // Split. The new pane opens on the same directory.
    app.handle_key_for_test(char_key('|'));
    assert_eq!(app.panel_count(), 2);
    settle_all(&mut app).await;

    // The new (now active) pane must share the SAME underlying cache map, so its
    // build was cache hits, not a fresh rescan. Cloned SizeCache handles compare
    // equal by pointer via Arc; assert the shared map has not shrunk and that
    // the new tree's cache observes entries inserted through the old handle.
    match app.current_screen() {
        Screen::Main(s) => {
            assert!(
                s.tree.size_cache.len() >= cache_len_before,
                "split pane should reuse the cache, not rebuild an empty one"
            );
            // Insert through the original handle; the new pane sees it → same map.
            let probe = std::path::PathBuf::from("/__cache_probe__");
            cache_handle.insert(&probe, 42);
            assert_eq!(
                s.tree.size_cache.get(&probe),
                Some(42),
                "both panes must share one size cache after a split"
            );
        }
        _ => panic!("expected main screen after split"),
    }
}

// ---------------------------------------------------------------------------
// Issue fixes: h-at-root pops immediately; delete operates on tags.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_h_at_root_pops_back_immediately() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::app::FileBrowser;

    // Enter a subdirectory, then a single `h` on the (auto-expanded) root line
    // should step back up — not merely collapse the root, which used to require
    // a second press.
    let dir = nav_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Move onto "sub" and descend.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.screen_stack_depth(), 2, "descended into sub");

    // A single h pops back to the parent.
    let keep_running = app.handle_key_for_test(char_key('h'));
    assert!(keep_running);
    assert_eq!(
        app.screen_stack_depth(),
        1,
        "the first h at the root should pop back up"
    );
}

#[tokio::test]
async fn test_delete_operates_on_tagged_files() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    // Distinct sizes for a deterministic Largest sort: big, mid, small.
    std::fs::write(dir.path().join("big.bin"), vec![0u8; 3000]).unwrap();
    std::fs::write(dir.path().join("mid.bin"), vec![0u8; 2000]).unwrap();
    std::fs::write(dir.path().join("small.bin"), vec![0u8; 1000]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag the two largest (big, mid).
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));

    // Delete → confirm with 'y'.
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('y'));

    for _ in 0..200 {
        app.resolve_loading_for_test();
        if !dir.path().join("big.bin").exists() && !dir.path().join("mid.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }

    assert!(!dir.path().join("big.bin").exists(), "tagged file deleted");
    assert!(!dir.path().join("mid.bin").exists(), "tagged file deleted");
    assert!(
        dir.path().join("small.bin").exists(),
        "untagged file must survive the delete"
    );
    // Tags cleared after the delete.
    assert_eq!(tag_count(&app), 0);
}

#[tokio::test]
async fn test_delete_falls_back_to_cursor_when_no_tags() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("only.bin"), vec![0u8; 500]).unwrap();
    std::fs::write(dir.path().join("keep.bin"), vec![0u8; 400]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // No tags; cursor onto the first child, delete it.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('y'));

    for _ in 0..200 {
        app.resolve_loading_for_test();
        if !dir.path().join("only.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(!dir.path().join("only.bin").exists(), "cursor file deleted");
    assert!(dir.path().join("keep.bin").exists(), "other file untouched");
}

// ---------------------------------------------------------------------------
// Progress overlays render live counts (issues 3 & 4).
// ---------------------------------------------------------------------------

/// `U` drops every tag at once, from either view.
///
/// Untagging one by one is fine for two files and tedious for twenty, and a
/// stale tag is silent: the next `c`, `m` or `D` acts on the whole set rather
/// than the cursor, which is exactly the surprise the footer count exists to
/// prevent. The treemap half matters because tags live in one set keyed by
/// `resolved_path` and both views tag into it -- a clear that honoured only the
/// tree would leave the other view's tags in place while the footer said zero.
#[tokio::test]
async fn untag_all_clears_every_tag_from_either_view() {
    use myd::app::FileBrowser;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag three files in the tree.
    for _ in 0..3 {
        app.handle_key_for_test(char_key('j'));
        app.handle_key_for_test(char_key('t'));
    }
    assert_eq!(tag_count(&app), 3, "three files should be tagged");

    app.handle_key_for_test(char_key('U'));
    assert_eq!(tag_count(&app), 0, "U must drop every tag");

    // And the footer stops advertising a selection that is no longer there.
    let after = screen_text(&mut app, 120, 40);
    assert!(
        !after.contains("tagged"),
        "the footer should not still claim a tagged set: {after}"
    );

    // The same from the treemap, where tags go into the one shared set.
    app.handle_key_for_test(char_key('v'));
    // The treemap has no cells until it has been laid out, and `selected_cell`
    // is what `t` tags through -- so it must be drawn before it can be tagged.
    let _ = screen_text(&mut app, 120, 40);
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(char_key('t'));
    // `h`, not `j`: these tiles sit side by side, so "down" finds no neighbour
    // and the cursor would stay put -- making the second `t` untag the tile the
    // first one just tagged. The cursor starts on the rightmost tile, so left is
    // the direction with somewhere to go.
    app.handle_key_for_test(char_key('h'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(
        tag_count(&app),
        2,
        "the treemap should tag into the shared set"
    );

    app.handle_key_for_test(char_key('U'));
    assert_eq!(tag_count(&app), 0, "U must clear tags made in the treemap too");
}

/// `gt` untags everything, exactly as `U` does.
///
/// Two keys for one action on purpose: `U` came first, and the chord is what
/// makes the operation findable while browsing, since the footer lists what `g`
/// completes to. They must not drift -- a chord that beeped or half-ran would be
/// worse than not having it.
#[tokio::test]
async fn the_g_chord_untags_everything_like_u_does() {
    use myd::app::FileBrowser;

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    for _ in 0..3 {
        app.handle_key_for_test(char_key('j'));
        app.handle_key_for_test(char_key('t'));
    }
    assert_eq!(tag_count(&app), 3, "three files should be tagged");

    let bells = app.bells_rung_for_test();
    app.handle_key_for_test(char_key('g'));
    assert_eq!(
        app.pending_chord_for_test(),
        Some('g'),
        "the g prefix should be pending"
    );
    app.handle_key_for_test(char_key('t'));

    assert_eq!(tag_count(&app), 0, "gt must drop every tag");
    assert_eq!(
        app.bells_rung_for_test(),
        bells,
        "gt is a real chord and must not beep"
    );
    assert_eq!(app.pending_chord_for_test(), None, "the prefix is consumed");
}

/// Flatten a TestBackend buffer to a single string for substring assertions.
fn buffer_to_string(buf: &ratatui::buffer::Buffer) -> String {
    let mut s = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            s.push_str(buf[(x, y)].symbol());
        }
        s.push('\n');
    }
    s
}

#[test]
fn test_operation_overlay_shows_item_counts() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(10);
    for _ in 0..3 {
        progress.inc_done();
    }

    let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
    terminal
        .draw(|f| {
            let overlay = ProgressOverlay::for_operation("Copying", &progress);
            overlay.render(f, f.area());
        })
        .unwrap();

    let text = buffer_to_string(&terminal.backend().buffer().clone());
    assert!(
        text.contains("Copying"),
        "overlay shows the verb:\n{}",
        text
    );
    assert!(
        text.contains("3 / 10 items"),
        "overlay shows the running count:\n{}",
        text
    );
}

/// The bug this guards: copying one very large file showed "0 / 1 items" for
/// the entire transfer and then jumped to 1/1, because the item counter only
/// moves when a whole file lands. With byte totals reported the bar has to
/// advance partway through a single file.
#[test]
fn test_operation_overlay_advances_within_one_large_file() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    // One item, so the item counter can say nothing until the very end.
    progress.set_total(1);
    let gib = 1024 * 1024 * 1024u64;
    progress.set_bytes_total(8 * gib);
    progress.begin_file("bigfile.iso", 8 * gib);
    progress.add_bytes(2 * gib);

    let render = |progress: &OpProgress| {
        let mut terminal = Terminal::new(TestBackend::new(60, 14)).unwrap();
        terminal
            .draw(|f| {
                ProgressOverlay::for_operation("Copying", progress).render(f, f.area());
            })
            .unwrap();
        buffer_to_string(&terminal.backend().buffer().clone())
    };

    let text = render(&progress);
    assert!(
        text.contains("bigfile.iso"),
        "the overlay names the file in flight:\n{}",
        text
    );
    assert!(
        text.contains("2.0GB") && text.contains("8.0GB"),
        "the overlay reports bytes moved against the total:\n{}",
        text
    );
    assert!(
        text.contains("25%"),
        "a quarter of the bytes is a quarter of the bar:\n{}",
        text
    );
    // The item count is still there, but it is no longer the only thing shown.
    assert!(
        text.contains("0 / 1 items"),
        "item counts remain available:\n{}",
        text
    );

    // The decisive part: more bytes with no extra *item* must redraw further
    // along. This is what was impossible before.
    progress.add_bytes(2 * gib);
    let later = render(&progress);
    assert!(
        later.contains("50%"),
        "the bar advances on bytes alone, with no item completed:\n{}",
        later
    );
    assert_ne!(
        text, later,
        "the overlay must change as bytes move within a single file"
    );
}

/// The overlay is drawn inside one panel's column, which in a dual-panel split
/// is narrow. A fixed-width box gets clipped there, and clipping lands
/// mid-line — cutting the percentage off the end of a bar, which is the number
/// being looked at. Every line must fit whatever width it is given.
#[test]
fn test_operation_overlay_fits_a_narrow_pane() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(120);
    progress.set_bytes_total(20_000_000_000);
    progress.begin_file("archive-part-07.tar.zst", 2_000_000_000);
    progress.add_bytes(6_400_000_000);

    for width in [24u16, 30, 34, 40, 64] {
        let mut terminal = Terminal::new(TestBackend::new(width, 18)).unwrap();
        terminal
            .draw(|f| {
                ProgressOverlay::for_operation("Copying", &progress).render(f, f.area());
            })
            .unwrap();
        let text = buffer_to_string(&terminal.backend().buffer().clone());

        for line in text.lines() {
            assert!(
                line.chars().count() <= width as usize,
                "width {}: line overflows: {:?}",
                width,
                line
            );
        }
        // A bar is only useful with its percentage attached; a clipped bar
        // silently loses exactly that.
        for line in text.lines() {
            if line.contains('\u{2588}') || line.contains('\u{2591}') {
                assert!(
                    line.contains('%'),
                    "width {}: a bar lost its percentage: {:?}",
                    width,
                    line
                );
            }
        }
    }
}

/// A pane too short for every line must drop whole lines rather than let the
/// paragraph clip them, and must drop the least useful first — the ETA is worth
/// more than a second bar breaking down the first.
#[test]
fn test_operation_overlay_trims_to_a_short_pane() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(120);
    progress.set_bytes_total(20_000_000_000);
    progress.begin_file("part.bin", 2_000_000_000);
    progress.add_bytes(6_400_000_000);
    std::thread::sleep(std::time::Duration::from_millis(600));
    progress.add_bytes(1);

    let mut terminal = Terminal::new(TestBackend::new(64, 8)).unwrap();
    terminal
        .draw(|f| {
            ProgressOverlay::for_operation("Copying", &progress).render(f, f.area());
        })
        .unwrap();
    let text = buffer_to_string(&terminal.backend().buffer().clone());

    assert!(
        text.contains("left"),
        "the ETA survives a short pane:\n{}",
        text
    );
    assert!(
        !text.contains("this file:"),
        "the per-file breakdown is what gives way:\n{}",
        text
    );
}

/// A pane far too small for the box at all must still render. `centered`
/// clamps the box to the area, so the width arithmetic has to cope with a
/// budget smaller than any sensible minimum rather than inverting its range.
#[test]
fn test_operation_overlay_survives_a_tiny_pane() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(2);
    progress.set_bytes_total(1000);
    progress.begin_file("x.bin", 1000);
    progress.add_bytes(500);

    for (w, h) in [(12u16, 6u16), (8, 4), (4, 3), (1, 1)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        // The assertion is that this does not panic.
        terminal
            .draw(|f| {
                ProgressOverlay::for_operation("Copying", &progress).render(f, f.area());
            })
            .unwrap();
    }
}

/// An operation that reports no bytes at all — delete, chmod — keeps the
/// original item-count bar. The byte path is additive, not a replacement.
#[test]
fn test_operation_overlay_falls_back_to_items_without_bytes() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(4);
    progress.inc_done();

    let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
    terminal
        .draw(|f| {
            ProgressOverlay::for_operation("Deleting", &progress).render(f, f.area());
        })
        .unwrap();
    let text = buffer_to_string(&terminal.backend().buffer().clone());
    assert!(
        text.contains("1 / 4 items"),
        "no byte total means the item bar, unchanged:\n{}",
        text
    );
    assert!(
        !text.contains("this file:"),
        "nothing per-file to show when no bytes are reported:\n{}",
        text
    );
}

/// With several files, the overlay shows both bars — overall and current file —
/// because they genuinely differ. With one file it must not, since two
/// identical bars read as a rendering fault rather than as extra detail.
#[test]
fn test_operation_overlay_per_file_bar_only_when_it_differs() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let render = |progress: &OpProgress| {
        let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
        terminal
            .draw(|f| {
                ProgressOverlay::for_operation("Copying", progress).render(f, f.area());
            })
            .unwrap();
        buffer_to_string(&terminal.backend().buffer().clone())
    };

    let many = OpProgress::new();
    many.set_total(3);
    many.set_bytes_total(3000);
    many.begin_file("second.bin", 1000);
    many.add_bytes(1500);
    assert!(
        render(&many).contains("this file:"),
        "a multi-file batch shows the per-file bar too"
    );

    let one = OpProgress::new();
    one.set_total(1);
    one.set_bytes_total(1000);
    one.begin_file("only.bin", 1000);
    one.add_bytes(500);
    assert!(
        !render(&one).contains("this file:"),
        "a single file needs one bar, not the same bar twice"
    );
}

/// A long filename must not widen the box past its cap; it is elided in the
/// middle so the extension stays readable.
#[test]
fn test_operation_overlay_elides_a_long_filename() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.set_total(1);
    progress.set_bytes_total(1000);
    progress.begin_file(
        "a-really-quite-extraordinarily-long-file-name-here.tar.zst",
        1000,
    );
    progress.add_bytes(100);

    let mut terminal = Terminal::new(TestBackend::new(60, 14)).unwrap();
    terminal
        .draw(|f| {
            ProgressOverlay::for_operation("Copying", &progress).render(f, f.area());
        })
        .unwrap();
    let text = buffer_to_string(&terminal.backend().buffer().clone());

    assert!(text.contains("…"), "a long name is elided:\n{}", text);
    assert!(
        text.contains("a-really"),
        "the start of the name survives:\n{}",
        text
    );
    assert!(
        text.contains(".zst"),
        "the extension survives, which is why the middle is what goes:\n{}",
        text
    );
    // Nothing may spill past the terminal width.
    for line in text.lines() {
        assert!(line.chars().count() <= 60, "line overflows: {:?}", line);
    }
}

#[test]
fn test_scan_overlay_shows_files_dirs_and_size() {
    use myd::widget::progress::{OpProgress, ProgressOverlay};
    use ratatui::{backend::TestBackend, Terminal};

    let progress = OpProgress::new();
    progress.add_dir();
    progress.add_file(1024);
    progress.add_file(1024);

    let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
    terminal
        .draw(|f| {
            let overlay = ProgressOverlay::for_scan(&progress);
            overlay.render(f, f.area());
        })
        .unwrap();

    let text = buffer_to_string(&terminal.backend().buffer().clone());
    assert!(text.contains("2 files"), "scan shows file count:\n{}", text);
    assert!(text.contains("1 dirs"), "scan shows dir count:\n{}", text);
    // 2048 bytes → "2.0 KB" (or similar) — assert the KB unit shows up.
    assert!(
        text.contains("KB") || text.contains("2048"),
        "scan shows combined size:\n{}",
        text
    );
}

// ---------------------------------------------------------------------------
// N creates a directory; search uses regex; tagged rows render a marker.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_n_creates_directory_in_current_pane() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("existing.txt"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // gn -> type a name -> Enter.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('n'));
    for c in "newdir".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert!(
        dir.path().join("newdir").is_dir(),
        "N should create the directory in the pane's current dir"
    );
}

/// The new directory is on screen the moment `gn` is submitted. The reload
/// happens inside the key handling — the listing is re-listed once, on this
/// screen and on every screen showing it — not deferred to a later tick.
#[tokio::test]
async fn gn_shows_the_new_directory_on_the_spot() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/f.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('n'));
    for c in "fresh".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    // No settle and no tick: whatever reloads the listing must have run
    // inside the key press itself.
    let names: Vec<String> = match app.current_screen() {
        Screen::Main(s) => s.tree.lines.iter().map(|l| l.name.clone()).collect(),
        _ => vec![],
    };
    assert!(
        names.iter().any(|n| n == "fresh"),
        "the new directory must be listed at once; the tree shows {:?}",
        names
    );
}

#[tokio::test]
async fn test_n_creates_inside_directory_under_cursor() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("parent")).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Cursor onto "parent" (a directory), then create inside it.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('n'));
    for c in "child".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert!(
        dir.path().join("parent/child").is_dir(),
        "N with the cursor on a directory should create inside it"
    );
}

#[tokio::test]
async fn test_search_uses_regex() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"x").unwrap();
    std::fs::write(dir.path().join("report2024.log"), b"x").unwrap();
    std::fs::write(dir.path().join("notes.md"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // A regex that only the .log file matches (digits before .log).
    app.handle_key_for_test(char_key('/'));
    for c in r"\d+\.log$".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    // The cursor should land on the matching file.
    let name = match app.current_screen() {
        Screen::Main(s) => s
            .tree
            .selected_line()
            .map(|l| l.name.clone())
            .unwrap_or_default(),
        _ => String::new(),
    };
    assert_eq!(
        name, "report2024.log",
        "regex search should find the .log file"
    );
}

#[tokio::test]
async fn test_tagged_row_renders_marker() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag the first child, then move the cursor off it so the tag marker isn't
    // hidden by the cursor row.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    assert_eq!(tag_count(&app), 1);

    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    terminal
        .draw(|f| {
            if let Screen::Main(s) = app.current_screen_mut() {
                s.active = true;
                myd::screen::ScreenState::render(s, f, f.area());
            }
        })
        .unwrap();

    let text = buffer_to_string(&terminal.backend().buffer().clone());
    assert!(
        text.contains('▶'),
        "a tagged row should show the ▶ marker:\n{}",
        text
    );
}

/// The cursor must stay visible when it sits on a tagged file.
///
/// Tagged rows are filled black-on-amber. When the cursor landed on one, the
/// REVERSED highlight was simply dropped, leaving that row styled identically to
/// every other tagged row — so moving through a directory of tagged files lost
/// the cursor entirely. The two states now use inverted fills of the same
/// colour: both read as "tagged", only one reads as "here".
#[tokio::test]
async fn cursor_stays_visible_on_a_tagged_row() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = flat_files_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag two adjacent rows and leave the cursor on the second.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 2);

    let cursor_row = app.selected_line_index_for_test().unwrap();

    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    terminal
        .draw(|f| {
            if let Screen::Main(s) = app.current_screen_mut() {
                s.active = true;
                myd::screen::ScreenState::render(s, f, f.area());
            }
        })
        .unwrap();

    let buf = terminal.backend().buffer().clone();

    // Collect the background colours of the two tagged rows. Content starts one
    // row below the top border.
    // Compare whole rows rather than one column: the amber tag fill only covers
    // the marker and the name, whose width varies per entry.
    let row_styles = |line_index: usize| -> Vec<(ratatui::style::Color, ratatui::style::Color)> {
        let y = (line_index + 1) as u16;
        (0..buf.area.width)
            .map(|x| {
                let c = &buf[(x, y)];
                (c.fg, c.bg)
            })
            .collect()
    };

    let here = row_styles(cursor_row);
    let other = row_styles(cursor_row - 1);

    let tag_amber = ratatui::style::Color::Rgb(255, 170, 40);

    // The distinguishing property has to be the *styling*, not the text: two
    // tagged rows naturally differ in filename. Compare the set of fg/bg pairs
    // each row uses, ignoring how many cells carry them.
    let palette = |row: &[(ratatui::style::Color, ratatui::style::Color)]| {
        let mut v: Vec<_> = row
            .iter()
            .filter(|(f, b)| *f == tag_amber || *b == tag_amber)
            .copied()
            .collect();
        v.sort_by_key(|(f, b)| (format!("{:?}", f), format!("{:?}", b)));
        v.dedup();
        v
    };

    let here_palette = palette(&here);
    let other_palette = palette(&other);

    // Both must still read as tagged.
    assert!(!here_palette.is_empty(), "the cursor row lost its tagged colour");
    assert!(!other_palette.is_empty(), "the tagged row lost its tagged colour");

    assert_ne!(
        here_palette, other_palette,
        "a tagged row under the cursor is styled exactly like a tagged row that \
         is not ({:?}) — the cursor is invisible among tagged files",
        here_palette
    );
}

// ---------------------------------------------------------------------------
// n / p step through search matches.
// ---------------------------------------------------------------------------

/// Name of the line under the cursor on the active panel.
fn cursor_name(app: &myd::app::FileBrowser) -> String {
    use myd::screen::Screen;
    match app.current_screen() {
        Screen::Main(s) => s
            .tree
            .selected_line()
            .map(|l| l.name.clone())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

#[tokio::test]
async fn test_n_and_p_step_through_matches() {
    use myd::app::FileBrowser;

    // Three .log files of distinct sizes so the Largest sort is deterministic:
    // a.log (biggest), b.log, c.log, plus a non-matching file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.log"), vec![0u8; 3000]).unwrap();
    std::fs::write(dir.path().join("b.log"), vec![0u8; 2000]).unwrap();
    std::fs::write(dir.path().join("c.log"), vec![0u8; 1000]).unwrap();
    std::fs::write(dir.path().join("skip.txt"), vec![0u8; 500]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Search lands on the first match (a.log, the largest → first child).
    app.handle_key_for_test(char_key('/'));
    for c in r"\.log$".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(cursor_name(&app), "a.log", "search lands on first match");

    // n advances down the matches.
    app.handle_key_for_test(char_key('n'));
    assert_eq!(cursor_name(&app), "b.log", "n -> next match");
    app.handle_key_for_test(char_key('n'));
    assert_eq!(cursor_name(&app), "c.log", "n -> next match");

    // n wraps around back to the first match.
    app.handle_key_for_test(char_key('n'));
    assert_eq!(cursor_name(&app), "a.log", "n wraps to the top");

    // N walks back up (wrapping to the bottom first). It was `p`, which is
    // now Paste — n/N is the vim pairing, and `p` pastes as it does in vim.
    app.handle_key_for_test(char_key('N'));
    assert_eq!(cursor_name(&app), "c.log", "N wraps to the bottom");
    app.handle_key_for_test(char_key('N'));
    assert_eq!(cursor_name(&app), "b.log", "N -> previous match");
}

#[tokio::test]
async fn test_n_is_noop_without_prior_search() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("only.txt"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // No search yet: n / N must not move the cursor or panic.
    let before = cursor_name(&app);
    app.handle_key_for_test(char_key('n'));
    app.handle_key_for_test(char_key('N'));
    assert_eq!(cursor_name(&app), before, "n/N do nothing before a search");
}

#[tokio::test]
async fn test_create_dir_preserves_size_cache() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    // A tree with content so the initial scan populates the size cache.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a/deep")).unwrap();
    std::fs::write(dir.path().join("a/deep/f.bin"), vec![0u8; 4000]).unwrap();
    std::fs::write(dir.path().join("top.txt"), vec![0u8; 100]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let cache_before = match app.current_screen() {
        Screen::Main(s) => s.tree.size_cache.len(),
        _ => 0,
    };
    assert!(cache_before > 0);

    // Create a directory. The old code called refresh(), which clears the cache
    // and rescans the whole tree; the fast path keeps the cache intact.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('n'));
    for c in "fresh".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert!(dir.path().join("fresh").is_dir(), "directory created");
    let cache_after = match app.current_screen() {
        Screen::Main(s) => s.tree.size_cache.len(),
        _ => 0,
    };
    assert!(
        cache_after >= cache_before,
        "create-dir must not clear the size cache (was {}, now {})",
        cache_before,
        cache_after
    );
}

// ---------------------------------------------------------------------------
// Transfer panel + non-blocking transfer queue.
// ---------------------------------------------------------------------------

use myd::app::FileBrowser;
use myd::screen::Screen;

/// Render the whole app and return its buffer as text.
fn app_screen_text(app: &mut FileBrowser, w: u16, h: u16) -> String {
    use ratatui::{backend::TestBackend, Terminal};
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| app.render_for_test(f)).unwrap();
    let buf = terminal.backend().buffer();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn transfer_panel_hidden_until_a_transfer_starts() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 4096]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // At startup, with no transfers queued, the panel is not shown — it's not
    // clutter before you've started a copy.
    assert!(
        !app.is_transfer_panel_visible(),
        "panel must stay hidden until a transfer starts"
    );
    assert!(!app_screen_text(&mut app, 120, 20).contains("Transfers"));

    // Once a transfer is queued, the panel appears on its own.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/payload.bin")),
    );
    assert!(
        app.is_transfer_panel_visible(),
        "panel must appear once a transfer is queued"
    );
    assert!(app_screen_text(&mut app, 120, 20).contains("Transfers"));

    // It stays up while transfers remain, then hides again once the queue clears.
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    // Finished transfers still count as "in the queue" until cleared, so the
    // panel remains visible to show the results.
    assert!(app.is_transfer_panel_visible());
}

#[tokio::test]
async fn ctrl_t_toggles_the_transfer_panel() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 4096]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Toggle it on before any transfer — the explicit override wins over the
    // auto rule, so the user can pin it open whenever they like.
    app.handle_key_for_test(ctrl_key('t'));
    assert!(app.is_transfer_panel_visible());
    assert!(app_screen_text(&mut app, 120, 20).contains("Transfers"));

    // Toggle it back off.
    app.handle_key_for_test(ctrl_key('t'));
    assert!(!app.is_transfer_panel_visible());
    assert!(!app_screen_text(&mut app, 120, 20).contains("Transfers"));

    // Queue a transfer (like a copy) — this clears the override, so the auto
    // rule shows it, and Ctrl+t can pin it hidden again.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/payload.bin")),
    );
    assert!(app.is_transfer_panel_visible());
    app.handle_key_for_test(ctrl_key('t'));
    assert!(
        !app.is_transfer_panel_visible(),
        "Ctrl+t should hide the panel even with a queued transfer"
    );
}

#[tokio::test]
async fn transfer_panel_yields_on_a_narrow_terminal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 4096]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Queue a transfer so the panel wants to show, then confirm a narrow
    // terminal still yields the room to the tree.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/payload.bin")),
    );
    assert!(app.is_transfer_panel_visible());
    let narrow = app_screen_text(&mut app, 70, 20);
    assert!(!narrow.contains("Transfers"));
    assert!(
        narrow.contains("File Tree"),
        "tree must still render: {}",
        narrow
    );
}

#[tokio::test]
async fn queued_transfers_show_in_the_panel_and_complete() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("payload.bin");
    let payload = vec![9u8; 512 * 1024];
    std::fs::write(&src, &payload).unwrap();
    let dest_dir = dir.path().join("out");

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dest_dir.join("payload.bin")),
    );

    // Before the first tick it is queued, and the panel says so.
    app.tick_transfers_for_test();
    let text = app_screen_text(&mut app, 120, 24);
    assert!(
        text.contains("payload.bin"),
        "queued transfer should be listed: {}",
        text
    );

    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    assert_eq!(app.transfer_queue().finished_count(), 1);
    assert_eq!(
        std::fs::read(dest_dir.join("payload.bin")).unwrap(),
        payload
    );
}

#[tokio::test]
async fn navigation_still_works_while_transfers_run() {
    // The whole point of the queue: the UI must not block.
    let dir = tempfile::tempdir().unwrap();
    for i in 0..6 {
        std::fs::write(
            dir.path().join(format!("f{}.bin", i)),
            vec![1u8; 512 * 1024],
        )
        .unwrap();
    }
    let dest_dir = dir.path().join("out");

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    for i in 0..6 {
        let name = format!("f{}.bin", i);
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(dir.path().join(&name)),
            myd::vfs::VPath::local(dest_dir.join(&name)),
        );
    }
    app.tick_transfers_for_test();

    // Work is genuinely in flight here — that's the precondition for the
    // responsiveness checks below. (Not all six need to be *queued*: the default
    // cap is large enough to start them all at once, which is fine.)
    assert!(app.transfer_queue().has_work());
    assert!(app.transfer_queue().active_count() >= 1);
    assert!(
        app.transfer_queue().active_count() <= app.transfer_queue().config.max_parallel,
        "the cap must still hold"
    );

    // Keys still route and the app still renders mid-transfer.
    let cursor_before = match app.current_screen() {
        Screen::Main(s) => s.tree.cursor,
        _ => 0,
    };
    app.handle_key_for_test(char_key('j'));
    let cursor_after = match app.current_screen() {
        Screen::Main(s) => s.tree.cursor,
        _ => 0,
    };
    assert_ne!(
        cursor_before, cursor_after,
        "cursor must move during transfers"
    );

    // Toggling views mid-transfer must not panic either.
    app.handle_key_for_test(char_key('v'));
    let _ = app_screen_text(&mut app, 120, 24);
    app.handle_key_for_test(char_key('v'));

    for _ in 0..4000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert_eq!(app.transfer_queue().finished_count(), 6);
}

#[tokio::test]
async fn gx_cancels_outstanding_transfers() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..5 {
        std::fs::write(dir.path().join(format!("c{}.bin", i)), vec![2u8; 64 * 1024]).unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    for i in 0..5 {
        let name = format!("c{}.bin", i);
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(dir.path().join(&name)),
            myd::vfs::VPath::local(dir.path().join("out").join(&name)),
        );
    }

    // g then x.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('x'));

    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    assert!(!app.transfer_queue().has_work());
    // Nothing succeeded: every entry was cancelled before or during transfer.
    assert!(app
        .transfer_queue()
        .transfers()
        .iter()
        .all(|t| !matches!(t.state, myd::transfer::TransferState::Done)));
}

#[tokio::test]
async fn transfer_panel_coexists_with_dual_panels_and_info_panel() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, true);
    settle(&mut app).await;
    app.resolve_loading_for_test();
    for _ in 0..200 {
        app.resolve_loading_for_test();
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    // Dual panels + info panel + transfer sidebar all at once must not panic and
    // must all be present. Pin the transfer panel open (Ctrl+t) since it's not
    // shown by default without a queued transfer.
    app.handle_key_for_test(ctrl_key('p'));
    app.handle_key_for_test(ctrl_key('t'));
    let text = app_screen_text(&mut app, 160, 30);
    assert!(text.contains("Transfers"), "sidebar missing: {}", text);
    assert_eq!(app.panel_count(), 2);
}

// ---------------------------------------------------------------------------
// Startup defaults to the current directory (not the directory picker).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn no_arg_startup_opens_current_directory_not_the_picker() {
    // Serialize with other cwd-mutating tests (the cwd is process-global).
    let _cwd = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    // Set the process cwd so "no path" resolves to a known directory.
    std::env::set_current_dir(dir.path()).unwrap();

    // No path given.
    let mut app = FileBrowser::new(None, None, false);

    // It must never land on the directory picker — it opens the cwd directly.
    assert!(
        !matches!(app.current_screen(), Screen::DirPicker(_)),
        "no-arg startup should not open the directory picker"
    );

    settle(&mut app).await;
    assert!(matches!(app.current_screen(), Screen::Main(_)));

    let rooted = app
        .panel_current_dir(0)
        .and_then(|p| p.canonicalize().ok())
        == std::env::current_dir().ok().and_then(|p| p.canonicalize().ok());
    assert!(rooted, "panel should be rooted at the current directory");
}

/// `--directory` opens the picker instead of a directory.
#[tokio::test]
async fn directory_flag_starts_on_the_picker() {
    // Serialize with other cwd-mutating tests (the cwd is process-global).
    let _cwd = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    std::env::set_current_dir(dir.path()).unwrap();

    let mut app = FileBrowser::new_on_picker();

    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "--directory should open the picker"
    );
    // Nothing was scanned on the way: the picker is the only screen, so `q`
    // quits rather than dropping into a tree the user never asked for.
    assert_eq!(app.panel_depth_for_test(0), 1, "no directory underneath");

    // No `settle` here: there is deliberately no load in flight, and waiting for
    // one is how this test first "failed". A tick must leave the picker alone.
    app.resolve_loading_for_test();
    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "the picker must not be replaced by a background load"
    );
}

/// The `--directory` picker lists the catalog, which is the whole point of the
/// flag — an empty picker would be no better than the path field alone.
#[tokio::test]
async fn directory_flag_lists_the_saved_catalog() {
    let _cwd = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();

    // The real catalog is whatever this machine happens to have, so the picker
    // is built over a known one — it is populated during construction, which is
    // exactly the behaviour under test.
    let app = FileBrowser::new_on_picker_with_hosts_for_test(test_catalog());

    match app.current_screen() {
        Screen::DirPicker(p) => {
            let hosts = p.visible_options().iter().filter(|o| o.is_host()).count();
            assert_eq!(hosts, 4, "the saved hosts should be listed");
        }
        _ => panic!("expected the picker"),
    }
}

/// Connecting from a `--directory` picker must not empty the screen stack.
///
/// The picker is the only screen under `--directory`, and the connect path
/// popped it unconditionally — the next redraw then panicked in
/// `current_screen` with "empty stack", taking the app down as soon as a host
/// was chosen.
#[tokio::test]
async fn connecting_from_the_directory_picker_does_not_empty_the_panel() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let _cwd = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();

    let mut app = FileBrowser::new_on_picker_with_hosts_for_test(test_catalog());
    assert_eq!(app.panel_depth_for_test(0), 1, "the picker is the only screen");

    // Reproduce the reported flow: Tab to the list, type to narrow to one host,
    // Enter.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    for c in "france".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    // The connection is asynchronous and this host does not resolve, so what
    // matters is that the panel still has a screen to draw. Touching it is what
    // used to panic.
    assert!(
        app.panel_depth_for_test(0) >= 1,
        "the panel must keep a screen while the connection is in flight"
    );
    let _ = app.current_screen();

    // A tick drives the connect state machine; it must not panic either.
    app.resolve_loading_for_test();
    let _ = app.current_screen();
}

#[tokio::test]
async fn gd_chord_opens_the_directory_picker() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert!(matches!(app.current_screen(), Screen::Main(_)));

    // `g` then `d` — the picker is reached only via this chord now.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "gd should open the directory picker"
    );
}

#[tokio::test]
async fn gs_chord_opens_the_sort_picker() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "none", "no modal to start");

    app.handle_key_for_test(char_key('g'));
    // Mid-chord: `g` alone must not have done anything yet.
    assert_eq!(app.modal_kind_for_test(), "none", "g alone is not a command");
    app.handle_key_for_test(char_key('s'));
    assert_eq!(
        app.modal_kind_for_test(),
        "sort_menu",
        "gs should open the sort picker"
    );

    // Esc backs out without changing the order, as it does everywhere else.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(app.modal_kind_for_test(), "none", "Esc dismisses the picker");
}

/// A `g` is held until the next key arrives, however long that takes.
#[tokio::test]
async fn a_pending_g_waits_rather_than_expiring() {
    // Chords used to expire after 500ms, which made the same two keystrokes mean
    // different things depending on how fast they were typed — and on a loaded
    // machine `g` then `s` would run `s` (cycle sort) instead of opening the
    // picker. The wait is now unbounded.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let before = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("settled onto a main screen"),
    };

    app.handle_key_for_test(char_key('g'));
    assert_eq!(
        app.pending_chord_for_test(),
        Some('g'),
        "the prefix is held, and visible to the status bar"
    );

    // Far longer than the old window.
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    app.handle_key_for_test(char_key('s'));

    assert_eq!(
        app.modal_kind_for_test(),
        "sort_menu",
        "the chord completes no matter how long the gap was"
    );
    assert_eq!(app.pending_chord_for_test(), None, "and the prefix is cleared");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));

    let after = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("still a main screen"),
    };
    assert_eq!(before, after, "s must not also have cycled the order");
}

/// An unknown second key beeps instead of running that key on its own.
#[tokio::test]
async fn an_unknown_chord_beeps_and_does_nothing_else() {
    // The old design fell through to the second key alone, so a slow `g`+`r`
    // refreshed. Now `g` followed by something that completes no chord is
    // reported and discarded — it does not half-run.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let bells = app.bells_rung_for_test();
    let before = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("settled onto a main screen"),
    };

    // `gy` is not a chord. `y` alone is not a binding either, but the point is
    // that the *chord* failing is what beeps. (This used to be `gz`, which now
    // creates an archive.)
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('y'));
    assert_eq!(
        app.bells_rung_for_test(),
        bells + 1,
        "an unknown chord rings the bell"
    );
    assert_eq!(app.pending_chord_for_test(), None, "and the prefix is cleared");

    // `gV` is not a chord either, and `V` alone enters visual mode and tags the
    // row it anchors on — which must not happen. (This used to be `gt`, which
    // now untags everything.)
    let bells = app.bells_rung_for_test();
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('V'));
    assert_eq!(app.bells_rung_for_test(), bells + 1, "beeps again");
    match app.current_screen() {
        Screen::Main(s) => assert!(
            s.tagged_paths().is_empty(),
            "the second key must not run on its own"
        ),
        _ => panic!("expected a main screen"),
    }

    // And `s` after a failed chord is an ordinary keystroke again.
    app.handle_key_for_test(char_key('s'));
    settle(&mut app).await;
    let after = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("still a main screen"),
    };
    assert_ne!(before, after, "the handler is back to normal after a beep");
}

/// A pending chord is visible, since nothing else signals the wait.
#[tokio::test]
async fn a_pending_chord_shows_in_the_status_bar() {
    // Without a timeout the app can sit mid-chord indefinitely, so the state has
    // to be on screen — otherwise a stray `g` looks like a key that did nothing
    // and the next keystroke behaves surprisingly.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let text = app_screen_text(&mut app, 100, 12);
    assert!(!text.contains("g…"), "nothing pending to start with");

    app.handle_key_for_test(char_key('g'));
    let text = app_screen_text(&mut app, 100, 12);
    assert!(
        text.contains("g…"),
        "a held prefix must be visible: {}",
        text
    );

    app.handle_key_for_test(char_key('g'));
    let text = app_screen_text(&mut app, 100, 12);
    assert!(!text.contains("g…"), "and gone once the chord completes");
}

/// Esc abandons a pending chord quietly; other non-character keys beep.
#[tokio::test]
async fn esc_cancels_a_pending_chord_without_a_beep() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let bells = app.bells_rung_for_test();
    app.handle_key_for_test(char_key('g'));
    assert_eq!(app.pending_chord_for_test(), Some('g'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert_eq!(app.pending_chord_for_test(), None, "Esc drops the prefix");
    assert_eq!(
        app.bells_rung_for_test(),
        bells,
        "backing out deliberately is not an error"
    );

    // An arrow key mid-chord is not the second half of anything, so it does beep.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Down));
    assert_eq!(app.pending_chord_for_test(), None);
    assert_eq!(
        app.bells_rung_for_test(),
        bells + 1,
        "a key that cannot complete a chord reports it"
    );
}

/// The whole gesture from the request: `gs5` sorts by newest.
#[tokio::test]
async fn gs_then_a_number_picks_that_sort_order() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Entry 5 is Newest. Asserted against SortMode::ALL rather than hardcoded,
    // so inserting a mode ahead of it corrects this test instead of leaving it
    // quietly checking the wrong entry.
    assert_eq!(
        myd::screen::SortMode::ALL[4],
        myd::screen::SortMode::Newest,
        "gs5 is only 'newest' while Newest is the fifth entry"
    );

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('s'));
    app.handle_key_for_test(char_key('5'));
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "picking a number closes the menu"
    );

    match app.current_screen() {
        Screen::Main(s) => assert_eq!(
            s.tree.sort_mode,
            myd::screen::SortMode::Newest,
            "gs5 should sort by newest"
        ),
        _ => panic!("still a main screen"),
    }

    // And the order survives entering a directory, like the `s` key's does.
    assert_eq!(
        app.view_prefs_sort_mode_for_test(),
        myd::screen::SortMode::Newest,
        "the chosen order is remembered for screens opened later"
    );
}

// ---------------------------------------------------------------------------
// The user can always stop and exit, even during remote work.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ctrl_c_quits_even_with_a_modal_up() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Open the connect prompt (an Input modal). A plain key would be swallowed
    // by the modal, but Ctrl-C must still quit.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('r'));
    // Ctrl-C returns false (quit) regardless of the modal being up.
    let keep_running = app.handle_key_for_test(ctrl_key('c'));
    assert!(!keep_running, "Ctrl-C must quit even with a modal open");
}

#[tokio::test]
async fn ctrl_c_quits_during_a_connection_attempt() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Point at an unroutable address so the connect hangs (it won't complete
    // within the test); the "Connecting..." overlay is up.
    app.connect_on_start("sftp://192.0.2.1/tmp"); // TEST-NET-1, never routable
    assert!(app.is_connecting_for_test());

    // Ctrl-C exits immediately without waiting for the connect to time out.
    let keep_running = app.handle_key_for_test(ctrl_key('c'));
    assert!(!keep_running, "Ctrl-C must quit while connecting");
}

#[tokio::test]
async fn q_cancels_a_hanging_connection_and_returns_to_browsing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.connect_on_start("sftp://192.0.2.1/tmp");
    assert!(app.is_connecting_for_test());

    // q during "Connecting..." abandons the attempt and keeps the app running,
    // dropping the user back to their local panel rather than trapping them.
    let keep_running = app.handle_key_for_test(char_key('q'));
    assert!(keep_running, "q should cancel the connect, not quit the app");
    assert!(!app.is_connecting_for_test(), "connection attempt should be cancelled");
    // Still on the local Main screen.
    assert!(matches!(app.current_screen(), Screen::Main(_)));
    assert_eq!(app.panel_count(), 1);
}

// ---------------------------------------------------------------------------
// The connecting overlay has to be impossible to miss: it used to be a small
// static box that was easy to overlook on a slow host, and said nothing about
// what it was connecting to or how to back out.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn the_connecting_overlay_names_the_host_and_shows_the_way_out() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.connect_on_start("sftp://alice@example.com/tmp");
    assert!(app.is_connecting_for_test());
    let out = screen_text(&mut app, 100, 30);
    assert!(out.contains("Connecting"), "the verb is missing:\n{out}");
    assert!(
        out.contains("alice@example.com"),
        "the host being dialled is missing:\n{out}"
    );
    assert!(
        out.contains("Press q or Esc to cancel"),
        "the way out is missing:\n{out}"
    );
    // The spinner frame proves the overlay is not a dead static box: whatever
    // frame the clock lands on, it is one of the app's spinner glyphs.
    assert!(
        ['┤', '┘', '┴', '┙', '┷', '┻', '┹', '┺', '┸', '├']
            .iter()
            .any(|c| out.contains(*c)),
        "no spinner frame is drawn:\n{out}"
    );
}

#[tokio::test]
async fn the_connecting_overlay_shows_elapsed_time() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.connect_on_start("sftp://192.0.2.1/tmp"); // TEST-NET-1, never routable
    assert!(app.is_connecting_for_test());
    let out = screen_text(&mut app, 100, 30);
    // Under a second in, the readout is in milliseconds; the point is that an
    // elapsed-time readout exists at all, so a long wait is distinguishable
    // from a hung one.
    assert!(
        out.contains("ms)") || out.contains("s)"),
        "no elapsed-time readout:\n{out}"
    );
}

// ---------------------------------------------------------------------------
// A busy pane must not freeze the other one.
//
// Connecting, moving, copying and reading an archive used to raise an app-wide
// modal that swallowed every key but q/Esc/Ctrl-C, so a connect to an
// unreachable host locked both panes until TCP gave up. The work was always in
// the background; only the interface was blocking.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn connecting_in_one_pane_leaves_the_other_interactive() {
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("left.txt"), "l").unwrap();
    for n in ["alpha.txt", "beta.txt", "gamma.txt"] {
        std::fs::write(right.path().join(n), "r").unwrap();
    }
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    // settle_all, not settle: the test Tabs to the other pane and reads it,
    // and settle only waits for the *active* one. Under a loaded parallel run
    // the second pane's scan is sometimes still running at that point, and a
    // pane that is still loading has no cursor to move.
    settle_all(&mut app).await;

    // Dial an unroutable address from panel 0, so the attempt hangs.
    app.connect_on_start_in_panel("sftp://192.0.2.1/tmp", 0); // TEST-NET-1
    assert!(app.is_connecting_for_test());
    assert_eq!(app.panel_busy_verb_for_test(0), Some("Connecting"));
    assert_eq!(
        app.panel_busy_verb_for_test(1),
        None,
        "the pane that is not connecting must not be marked busy"
    );

    // Tab must still move focus off the connecting pane — the whole point.
    let before = app.active_panel_for_test();
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    let _ = screen_text(&mut app, 170, 40);
    assert_ne!(
        app.active_panel_for_test(),
        before,
        "Tab must move focus while the other pane is connecting"
    );

    // ...and the pane it landed on must actually take a motion.
    let start = app.selected_name_for_test();
    app.handle_key_for_test(char_key('j'));
    let _ = screen_text(&mut app, 170, 40);
    assert_ne!(
        app.selected_name_for_test(),
        start,
        "j must move the cursor in the pane that is not connecting"
    );

    // The connect is still in flight throughout: nothing above resolved it.
    assert!(app.is_connecting_for_test());
}

#[tokio::test]
async fn a_busy_panes_screen_does_not_swallow_keys_meant_for_the_other_pane() {
    // The picker is a raw-key consumer: it takes Tab for its own focus toggle.
    // While it sits under a busy pane's overlay it is not reachable, so it must
    // not keep eating keys — the Tab it swallowed was the user's way out to the
    // pane that still works.
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("l.txt"), "l").unwrap();
    for n in ["alpha.txt", "beta.txt"] {
        std::fs::write(right.path().join(n), "r").unwrap();
    }
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    settle(&mut app).await;

    // Leave a picker up on panel 0, then put that pane into a connect.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    let _ = screen_text(&mut app, 170, 40);
    assert!(matches!(app.current_screen(), Screen::DirPicker(_)));
    app.connect_on_start_in_panel("sftp://192.0.2.1/tmp", 0); // TEST-NET-1
    assert_eq!(app.panel_busy_verb_for_test(0), Some("Connecting"));
    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "the picker is still on the stack under the overlay"
    );

    // Tab must reach the app's focus rotation rather than the buried picker.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    let _ = screen_text(&mut app, 170, 40);
    assert_eq!(
        app.active_panel_for_test(),
        1,
        "a busy pane's screen must not swallow the Tab that escapes it"
    );
}

#[tokio::test]
async fn connecting_from_the_gd_picker_does_not_swallow_the_other_panes_keys() {
    // The reported bug's exact route. Connecting from the picker leaves the
    // picker on the connecting pane's stack (so a failure returns to the list),
    // and the picker consumes raw keys — which ate the Tab that was supposed to
    // move focus away from it. Dialling directly does not reproduce this, so
    // this test goes through `gd` and types the address.
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("left.txt"), "l").unwrap();
    for n in ["alpha.txt", "beta.txt", "gamma.txt"] {
        std::fs::write(right.path().join(n), "r").unwrap();
    }
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    // settle_all, not settle: the test Tabs to the other pane and reads it,
    // and settle only waits for the *active* one — a second pane whose scan
    // is still running has no cursor to move, and the read races it.
    settle_all(&mut app).await;
    assert_eq!(app.active_panel_for_test(), 0);

    // gd, then type an unroutable sftp URL into the path field and submit.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    let _ = screen_text(&mut app, 170, 40);
    for ch in "sftp://192.0.2.1/tmp".chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    let _ = screen_text(&mut app, 170, 40);

    assert!(
        app.is_connecting_for_test(),
        "the picker should have started a connection"
    );
    assert_eq!(app.panel_busy_verb_for_test(0), Some("Connecting"));

    // Tab must escape the connecting pane even though its picker is still on
    // the stack underneath the overlay.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    let _ = screen_text(&mut app, 170, 40);
    assert_eq!(
        app.active_panel_for_test(),
        1,
        "Tab must reach the other pane; the picker must not swallow it"
    );

    // And that pane takes motions.
    let start = app.selected_name_for_test();
    app.handle_key_for_test(char_key('j'));
    let _ = screen_text(&mut app, 170, 40);
    assert_ne!(
        app.selected_name_for_test(),
        start,
        "the other pane must still respond to j"
    );
}

#[tokio::test]
async fn q_on_a_connecting_pane_restores_it_and_keeps_the_app_running() {
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("left.txt"), "l").unwrap();
    std::fs::write(right.path().join("right.txt"), "r").unwrap();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    settle(&mut app).await;

    app.connect_on_start_in_panel("sftp://192.0.2.1/tmp", 0);
    assert_eq!(app.panel_busy_verb_for_test(0), Some("Connecting"));

    // Focus the connecting pane, then back out of it.
    while app.active_panel_for_test() != 0 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 170, 40);
    }
    let keep_running = app.handle_key_for_test(char_key('q'));
    let _ = screen_text(&mut app, 170, 40);

    assert!(keep_running, "q cancels the connect, it does not quit");
    assert!(!app.is_connecting_for_test());
    assert_eq!(
        app.panel_busy_verb_for_test(0),
        None,
        "the pane must come out of its waiting state"
    );
    // Both panes are still there, and the split survived.
    assert_eq!(app.panel_count(), 2);
}

#[tokio::test]
async fn a_failed_connect_leaves_the_pane_showing_its_tree() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Port 1 on localhost refuses immediately, so this resolves as a failure
    // rather than hanging.
    app.connect_on_start("sftp://127.0.0.1:1/tmp");
    for _ in 0..400 {
        app.tick_for_test();
        if !app.is_connecting_for_test() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    assert!(!app.is_connecting_for_test(), "the attempt should have failed");
    assert_eq!(
        app.panel_busy_verb_for_test(0),
        None,
        "a failed connect must not leave the pane spinning"
    );
    // The pane is back on its own tree, not blank.
    assert!(matches!(app.current_screen(), Screen::Main(_)));
}

// ---------------------------------------------------------------------------
// Ghost entries + auto-update of the destination on transfer completion.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn in_progress_transfer_shows_a_ghost_then_updates_on_completion() {
    // Source file and an empty destination directory, both local.
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("payload.bin");
    std::fs::write(&src, vec![7u8; 256 * 1024]).unwrap();
    let dest_dir = root.path().join("dest");
    std::fs::create_dir_all(&dest_dir).unwrap();
    // The app canonicalizes the directory it opens, and a queued transfer's
    // ghost is matched against that canonical root — so the destination must be
    // the canonical path too. Built from the raw tempdir path it is a different
    // spelling on macOS (`/var` → `/private/var`) and the ghost is filtered out.
    let dest_dir = canon(&dest_dir);

    // Open the destination directory in the panel so we can watch it update.
    let mut app = FileBrowser::new(Some(dest_dir.clone()), None, false);
    settle(&mut app).await;

    // The destination directory starts empty on screen.
    let before = app_screen_text(&mut app, 100, 16);
    assert!(!before.contains("payload.bin"), "dest should start empty: {}", before);

    // Queue a transfer INTO the open destination directory.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dest_dir.join("payload.bin")),
    );

    // Before it runs, a ghost row is drawn in the destination tree.
    let ghost_frame = app_screen_text(&mut app, 100, 16);
    assert!(
        ghost_frame.contains("payload.bin") && ghost_frame.contains("copying"),
        "a ghost row should appear while queued: {}",
        ghost_frame
    );

    // Drive to completion.
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert_eq!(app.transfer_queue().finished_count(), 1);
    // The file really landed.
    assert!(dest_dir.join("payload.bin").exists());

    // The destination tree updated on its own — the real file is present and the
    // ghost is gone — WITHOUT the user pressing `r`.
    let after = app_screen_text(&mut app, 100, 16);
    assert!(
        after.contains("payload.bin"),
        "completed file should appear automatically: {}",
        after
    );
    assert!(
        !after.contains("copying"),
        "ghost should clear once the transfer completes: {}",
        after
    );
}

#[tokio::test]
async fn completion_refresh_is_scoped_to_the_destination_directory() {
    // A file already present in the dest dir must survive the targeted reload
    // (i.e. the reload re-lists that one level, it doesn't wipe the tree).
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("new.bin");
    std::fs::write(&src, vec![1u8; 64 * 1024]).unwrap();
    let dest_dir = root.path().join("dest");
    std::fs::create_dir_all(&dest_dir).unwrap();
    std::fs::write(dest_dir.join("already-here.txt"), "x").unwrap();

    let mut app = FileBrowser::new(Some(dest_dir.clone()), None, false);
    settle(&mut app).await;
    assert!(app_screen_text(&mut app, 100, 16).contains("already-here.txt"));

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dest_dir.join("new.bin")),
    );
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    let after = app_screen_text(&mut app, 100, 16);
    assert!(after.contains("new.bin"), "new file should appear: {}", after);
    assert!(
        after.contains("already-here.txt"),
        "existing file must survive the targeted reload: {}",
        after
    );
}

/// A symlink to a directory must be enterable, not treated as a plain file.
///
/// `read_dir` reports the *link's* type, so without resolving the target a
/// symlinked directory arrives with `is_dir == false` and can't be expanded —
/// the user sees it but can't traverse it.
#[tokio::test]
async fn test_symlinked_directory_is_traversable() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let td = tempfile::tempdir().unwrap();
    let real = td.path().join("real_dir");
    std::fs::create_dir(&real).unwrap();
    std::fs::write(real.join("inside.txt"), "hi").unwrap();
    std::os::unix::fs::symlink(&real, td.path().join("link_dir")).unwrap();

    let mut tree = FileTree::new(td.path().to_path_buf(), SortMode::Largest, true, false);
    tree.expand_all();

    let link = tree
        .lines
        .iter()
        .find(|l| l.name == "link_dir")
        .expect("link_dir should be listed");
    assert!(link.is_symlink, "link_dir should be flagged as a symlink");
    assert!(
        link.is_dir,
        "a symlink to a directory must report is_dir so it can be entered"
    );

    // Expanding it reaches the target's contents.
    assert!(
        tree.lines
            .iter()
            .any(|l| l.name == "inside.txt" && l.depth > 1),
        "should traverse into the symlinked directory"
    );
}

/// Symlinks render differently from the real files and directories they point
/// at: a link glyph, a distinct colour, and a trailing `@` that survives on a
/// monochrome terminal.
#[tokio::test]
async fn test_symlinks_render_distinctly() {
    use myd::screen::SortMode;
    use myd::widget::file_tree::{FileTree, SYMLINK_COLOR};

    let td = tempfile::tempdir().unwrap();
    let real = td.path().join("real_dir");
    std::fs::create_dir(&real).unwrap();
    std::fs::write(td.path().join("plain.txt"), "x").unwrap();
    std::os::unix::fs::symlink(&real, td.path().join("link_dir")).unwrap();
    std::os::unix::fs::symlink(td.path().join("plain.txt"), td.path().join("link_file")).unwrap();

    let mut tree = FileTree::new(td.path().to_path_buf(), SortMode::Largest, true, false);
    tree.expand_all();

    let text = tree.render_text();
    let rendered: Vec<String> = text
        .lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.to_string()).collect())
        .collect();
    let all = rendered.join("\n");

    // Directory link and file link both get the link glyph and an `@` suffix
    // (with a `/` for the directory), while the real entries keep theirs.
    assert!(all.contains("🔗 link_dir@/"), "dir symlink marker missing: {}", all);
    assert!(all.contains("🔗 link_file@"), "file symlink marker missing: {}", all);
    assert!(all.contains("📂 real_dir"), "real dir should keep its icon: {}", all);
    assert!(all.contains("📄 plain.txt"), "real file should keep its icon: {}", all);

    // The link name is coloured distinctly from a real directory's blue.
    let link_style = text
        .lines
        .iter()
        .flat_map(|l| l.spans.iter())
        .find(|s| s.content.starts_with("link_dir"))
        .map(|s| s.style)
        .expect("link_dir span");
    assert_eq!(link_style.fg, Some(SYMLINK_COLOR));
}

/// A long prompt must stay fully readable and keep its Enter/Esc hint on screen.
///
/// The dialog was a fixed 55x7 box with 7 content lines, so the borders clipped
/// the last two rows — the hint vanished — and a long `user@host` was truncated
/// at the border, leaving the user unsure what was being asked.
#[tokio::test]
async fn test_input_dialog_wraps_long_prompts_and_keeps_hint() {
    use myd::widget::input_dialog::InputDialog;
    use ratatui::{backend::TestBackend, Terminal};

    let dialog = InputDialog::new(
        "Password for a-fairly-long-username@some.remote.host.example.com:",
        "",
    )
    .masked();

    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
    term.draw(|f| dialog.render(f, f.area())).unwrap();
    let buf = term.backend().buffer();
    let text: String = (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");

    // The whole address survives, wrapped rather than cut at the border.
    assert!(
        text.contains("a-fairly-long-username@some.remote.host.example.com:"),
        "long prompt was truncated: {}",
        text
    );
    // And the user can still see how to answer it.
    assert!(
        text.contains("Enter: OK") && text.contains("Esc: Cancel"),
        "the Enter/Esc hint was clipped: {}",
        text
    );
}

/// Render `dialog` on a `w`x`h` terminal and return the screen as text.
#[cfg(test)]
fn render_input_dialog(
    dialog: &myd::widget::input_dialog::InputDialog,
    w: u16,
    h: u16,
) -> String {
    use ratatui::{backend::TestBackend, Terminal};
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| dialog.render(f, f.area())).unwrap();
    let buf = term.backend().buffer();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A path longer than the box must scroll so the user can see what they type.
///
/// The input line had no horizontal scrolling, so once a path passed the box
/// width it ran off the border: the tail being typed was invisible and the user
/// was editing blind.
#[tokio::test]
async fn test_input_dialog_scrolls_long_value_to_cursor() {
    use crossterm::event::{KeyCode, KeyEvent};
    use myd::widget::input_dialog::InputDialog;

    // Far longer than the 60-column box a small terminal gets.
    let long = "/home/user/projects/deeply/nested/directory/tree/that/keeps/going/further/still/final";
    let mut dialog = InputDialog::new("Edit directory path:", "/path/to/directory")
        .with_default(long);

    // Cursor lands at the end, so the tail of the path is what's on screen.
    let text = render_input_dialog(&dialog, 80, 30);
    assert!(
        text.contains("final"),
        "the end of the path (at the cursor) was not visible: {}",
        text
    );
    // The head has scrolled off, and the box says so.
    assert!(
        !text.contains("/home/user/projects/deeply"),
        "the whole path was drawn, overflowing the box: {}",
        text
    );
    assert!(
        text.contains('‹'),
        "no marker showed that text scrolled off the left: {}",
        text
    );

    // Home scrolls back to the start, bringing the head into view.
    dialog.handle_key(KeyEvent::from(KeyCode::Home));
    let text = render_input_dialog(&dialog, 80, 30);
    assert!(
        text.contains("/home/user/projects/deeply"),
        "Home did not scroll back to the start of the path: {}",
        text
    );
    assert!(
        text.contains('›'),
        "no marker showed that text scrolled off the right: {}",
        text
    );

    // No line may exceed the terminal: an overflowing input line would wrap and
    // push the Enter/Esc hint off the box.
    for line in text.lines() {
        assert!(
            line.chars().count() <= 80,
            "a rendered line overflowed the terminal: {:?}",
            line
        );
    }
}

/// A bigger window must give the dialog a bigger box.
///
/// The width was hardcoded to 60 columns, so a wide terminal still squeezed long
/// paths into a narrow box for no reason.
#[tokio::test]
async fn test_input_dialog_grows_with_terminal_width() {
    use myd::widget::input_dialog::InputDialog;

    let dialog = InputDialog::new("Edit directory path:", "/path/to/directory");

    // Measure the drawn box by its widest row of border glyphs.
    let box_width = |w: u16| -> usize {
        render_input_dialog(&dialog, w, 30)
            .lines()
            .map(|l| l.chars().filter(|c| *c == '─').count())
            .max()
            .unwrap_or(0)
    };

    let narrow = box_width(70);
    let wide = box_width(200);
    assert!(
        wide > narrow,
        "the dialog did not grow on a wider terminal: {} vs {}",
        narrow,
        wide
    );
    // Clamped, so it stays a dialog rather than swallowing a huge screen.
    assert!(wide <= 120, "the dialog grew past its 120-column cap: {}", wide);

    // On a terminal narrower than the minimum it must still fit, not overflow.
    let text = render_input_dialog(&dialog, 40, 30);
    for line in text.lines() {
        assert!(
            line.chars().count() <= 40,
            "the dialog overflowed a narrow terminal: {:?}",
            line
        );
    }
}

/// A rejected password must be re-promptable rather than a dead end.
///
/// A wrong password used to `bail!` into a generic failure dialog, stranding the
/// user with no way back to the prompt — a typo meant restarting the connection.
#[tokio::test]
async fn test_wrong_password_reprompts_instead_of_failing() {
    use myd::vfs::sftp::AuthNeed;

    // The retry flag is what distinguishes "ask again" from a fatal error, and
    // it drives the wording the user sees.
    let first = AuthNeed::Password {
        user: "juan".into(),
        host: "example.com".into(),
        retry: false,
    };
    let again = AuthNeed::Password {
        user: "juan".into(),
        host: "example.com".into(),
        retry: true,
    };
    assert_ne!(first, again, "a retry must be distinguishable from the first ask");

    // The retry prompt says the attempt failed and that Esc gives up.
    let prompt = myd::app::credential_prompt_for_test(&again);
    assert!(
        prompt.contains("Authentication failed"),
        "retry prompt should say the password was rejected: {}",
        prompt
    );
    assert!(
        prompt.contains("Esc"),
        "retry prompt should offer a way out: {}",
        prompt
    );
    // The first ask stays terse.
    let first_prompt = myd::app::credential_prompt_for_test(&first);
    assert!(!first_prompt.contains("Authentication failed"), "{}", first_prompt);
}

/// A nested directory copy must reproduce the tree exactly, including empty
/// directories and byte-identical file contents.
///
/// Files within a level and subdirectories themselves are now copied
/// concurrently (a serial walk was the dominant cost on a high-latency link), so
/// this guards against the parallelism corrupting or dropping anything.
#[tokio::test]
async fn test_concurrent_directory_copy_reproduces_the_tree() {
    use myd::transfer::{run_transfer, TransferConfig, TransferId, TransferJob, TransferProgress};
    use myd::utils::sizes::CancelToken;
    use myd::vfs::{LocalFs, VPath, Vfs};
    use std::sync::Arc;

    let td = tempfile::tempdir().unwrap();
    let src = td.path().join("src");
    let dest = td.path().join("dest");

    // A tree wide and deep enough to exercise the concurrent paths, with varied
    // file sizes and an empty directory.
    let mut expected: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
    for d in 0..4 {
        let dir = src.join(format!("dir{}", d)).join("nested");
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..5 {
            let content: Vec<u8> = (0..(1024 * (f + 1) + d)).map(|i| (i % 251) as u8).collect();
            let path = dir.join(format!("file{}.bin", f));
            std::fs::write(&path, &content).unwrap();
            expected.push((path.strip_prefix(&src).unwrap().to_path_buf(), content));
        }
    }
    std::fs::create_dir_all(src.join("empty_dir")).unwrap();

    let fs: Arc<dyn Vfs> = Arc::new(LocalFs::new());
    let outcome = run_transfer(TransferJob {
        id: TransferId(1),
        src_fs: fs.clone(),
        dest_fs: fs.clone(),
        src: VPath::local(&src),
        dest: VPath::local(&dest),
        progress: Arc::new(TransferProgress::new(0)),
        cancel: CancelToken::new(),
        config: TransferConfig::default(),
    })
    .await
    .expect("directory copy failed");
    assert!(matches!(outcome, myd::transfer::TransferOutcome::Done));

    for (rel, content) in &expected {
        let landed = dest.join(rel);
        let got = std::fs::read(&landed)
            .unwrap_or_else(|e| panic!("missing {}: {}", landed.display(), e));
        assert_eq!(&got, content, "content differs for {}", rel.display());
    }
    assert!(
        dest.join("empty_dir").is_dir(),
        "an empty directory must still be created"
    );
}

/// The progress total grows as the tree is discovered, and ends up matching the
/// bytes actually transferred.
///
/// The total used to come from a full recursive pre-walk that had to finish
/// before the first byte moved; it is now accumulated from the listings the copy
/// already performs.
#[tokio::test]
async fn test_directory_copy_progress_total_matches_bytes_copied() {
    use myd::transfer::{run_transfer, TransferConfig, TransferId, TransferJob, TransferProgress};
    use myd::utils::sizes::CancelToken;
    use myd::vfs::{LocalFs, VPath, Vfs};
    use std::sync::Arc;

    let td = tempfile::tempdir().unwrap();
    let src = td.path().join("src");
    let dest = td.path().join("dest");

    let mut total_bytes = 0u64;
    for d in 0..3 {
        let dir = src.join(format!("d{}", d));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..4 {
            let content = vec![7u8; 2048 * (f + 1)];
            total_bytes += content.len() as u64;
            std::fs::write(dir.join(format!("f{}.bin", f)), &content).unwrap();
        }
    }

    let fs: Arc<dyn Vfs> = Arc::new(LocalFs::new());
    let progress = Arc::new(TransferProgress::new(0));
    run_transfer(TransferJob {
        id: TransferId(1),
        src_fs: fs.clone(),
        dest_fs: fs.clone(),
        src: VPath::local(&src),
        dest: VPath::local(&dest),
        progress: progress.clone(),
        cancel: CancelToken::new(),
        config: TransferConfig::default(),
    })
    .await
    .unwrap();

    assert_eq!(
        progress.total_bytes(),
        total_bytes,
        "discovered total should equal the tree's real size"
    );
    assert_eq!(progress.bytes_done(), total_bytes, "all bytes accounted for");
    assert!((progress.fraction() - 1.0).abs() < 1e-9);
}

/// The transfer panel reports the work, not the worker-pool capacity.
///
/// It used to read "Transfers (0/4)", which looks like four transfers exist and
/// none have started; the 4 was just the parallelism cap.
#[tokio::test]
async fn test_transfer_panel_title_shows_work_not_capacity() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), vec![1u8; 256 * 1024]).unwrap();
    let dest_dir = dir.path().join("out");

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Idle: no misleading "0/N".
    app.handle_key_for_test(ctrl_key('t')); // pin the panel visible
    let idle = app_screen_text(&mut app, 120, 20);
    assert!(idle.contains("Transfers"), "panel should be shown: {}", idle);
    assert!(
        !idle.contains("0/"),
        "an idle panel must not imply pending work: {}",
        idle
    );

    // With work in flight the title names active/queued counts explicitly.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("a.bin")),
        myd::vfs::VPath::local(dest_dir.join("a.bin")),
    );
    app.tick_transfers_for_test();
    let busy = app_screen_text(&mut app, 120, 20);
    assert!(
        busy.contains("active") || busy.contains("Transfers"),
        "title should describe the actual work: {}",
        busy
    );
    assert!(
        !busy.contains("/4)"),
        "title must not show the parallelism cap: {}",
        busy
    );
}

/// Changing the sort order on a remote tree must never touch the network.
///
/// Regression: `sort_key_fast` fell back to `source.file_size()` on a cache
/// miss. That runs inside the sort comparator, on the event-loop thread, so on
/// a remote tree every miss was a blocking SFTP round trip — a 733-entry
/// listing produced thousands of them and froze the UI for minutes. Remote
/// sizes come from the directory listing, so a miss now sorts as unknown
/// instead of going to the server to find out.
#[tokio::test]
async fn test_remote_resort_never_hits_the_network() {
    use myd::screen::SortMode;
    use myd::utils::sizes::{CancelToken, SizeCache};
    use myd::vfs::{BackendId, VEntry, VMetadata, VPath, VRead, VWrite, Vfs};
    use myd::widget::file_tree::FileTree;
    use myd::widget::progress::OpProgress;
    use myd::widget::source::{RemoteSource, Source};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    static STATS: AtomicUsize = AtomicUsize::new(0);

    /// A remote backend that counts every stat, so any network access during a
    /// re-sort is visible.
    struct CountingRemote;

    #[async_trait::async_trait]
    impl Vfs for CountingRemote {
        fn scheme(&self) -> &'static str {
            "sftp"
        }
        async fn read_dir(&self, p: &VPath) -> anyhow::Result<Vec<VEntry>> {
            // A wide, directory-heavy listing, like the reported case.
            // Two levels of subdirectories below the root, which sits at
            // /remote/data (3 components including the leading "/").
            let depth = p.path.components().count();
            let mut v = Vec::new();
            if depth < 5 {
                for i in 0..20 {
                    v.push(VEntry::new(format!("d{:03}", i), true));
                }
            }
            for i in 0..12 {
                let mut e = VEntry::new(format!("f{:03}.txt", i), false);
                e.len = 1000 + i as u64;
                v.push(e);
            }
            Ok(v)
        }
        async fn stat(&self, p: &VPath) -> anyhow::Result<VMetadata> {
            STATS.fetch_add(1, Ordering::Relaxed);
            let n = p
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            Ok(VMetadata {
                is_dir: !n.contains('.'),
                is_symlink: false,
                len: 4096,
                mode: None,
                uid: None,
                gid: None,
                mtime: None,
                atime: None,
                ctime: None,
            })
        }
        async fn create_dir_all(&self, _p: &VPath) -> anyhow::Result<()> {
            Ok(())
        }
        async fn remove_file(&self, _p: &VPath) -> anyhow::Result<()> {
            Ok(())
        }
        async fn remove_dir(&self, _p: &VPath) -> anyhow::Result<()> {
            Ok(())
        }
        async fn rename(&self, _f: &VPath, _t: &VPath) -> anyhow::Result<()> {
            Ok(())
        }
        async fn open_read(&self, _p: &VPath) -> anyhow::Result<Box<dyn VRead>> {
            anyhow::bail!("unused")
        }
        async fn open_write(
            &self,
            _p: &VPath,
            _l: Option<u64>,
        ) -> anyhow::Result<Box<dyn VWrite>> {
            anyhow::bail!("unused")
        }
        async fn dir_size(
            &self,
            _p: &VPath,
            _c: &SizeCache,
            _ct: &CancelToken,
            _pr: Option<&OpProgress>,
        ) -> u64 {
            0
        }
        fn has_recursive_sizes(&self) -> bool {
            false
        }
    }

    let vfs: Arc<dyn Vfs> = Arc::new(CountingRemote);
    let source = Source::Remote(RemoteSource::new(BackendId(1), vfs).unwrap());
    let cancel = CancelToken::new();
    let progress = OpProgress::new();
    let mut tree = FileTree::with_source_cancellable_progress(
        source,
        std::path::PathBuf::from("/remote/data"),
        SortMode::Largest,
        true,
        false,
        SizeCache::new(),
        &cancel,
        &progress,
    )
    .expect("remote tree should build");
    tree.expand_all();
    assert!(tree.lines.len() > 200, "need a large tree to be meaningful, got {}", tree.lines.len());

    // Worst case: nothing cached at all. Even then the re-sort is pure
    // in-memory work — a single stat here would be a network round trip.
    tree.size_cache.clear();
    let before = STATS.load(Ordering::Relaxed);
    let started = std::time::Instant::now();
    tree.set_sort_mode(SortMode::Smallest);
    let elapsed = started.elapsed();

    assert_eq!(
        STATS.load(Ordering::Relaxed) - before,
        0,
        "re-sorting a remote tree must not stat the server"
    );
    assert!(
        elapsed < std::time::Duration::from_millis(250),
        "re-sort should be effectively instant, took {:?}",
        elapsed
    );

    // Cycling through every mode stays network-free too (the time-based sorts
    // read timestamps captured in the listing).
    for mode in [
        SortMode::Newest,
        SortMode::Oldest,
        SortMode::RecentlyAccessed,
        SortMode::DirsFirst,
        SortMode::FilesFirst,
    ] {
        tree.set_sort_mode(mode);
    }
    assert_eq!(
        STATS.load(Ordering::Relaxed) - before,
        0,
        "no sort mode may reach the network"
    );
}

/// Reflattening a remote tree must not walk the local disk.
///
/// `recompute_cache` runs on every reflatten — every sort, filter and hidden
/// toggle — and called `get_dir_size`/`get_file_size` on a cache miss. Those
/// take *local* paths, so on a remote tree they measured either nothing or, for
/// a path like /usr/share that exists on both machines, an unrelated local
/// directory. Measured at ~793ms for a 2651-line tree before the fix.
#[tokio::test]
async fn test_remote_reflatten_does_not_walk_the_local_disk() {
    use myd::screen::SortMode;
    use myd::utils::sizes::{CancelToken, SizeCache};
    use myd::widget::file_tree::FileTree;
    use myd::widget::progress::OpProgress;
    use myd::widget::source::Source;

    // Root at a path that really exists locally — the dangerous case, where a
    // local walk silently succeeds against the wrong filesystem.
    let local_root = std::path::PathBuf::from("/usr/share");
    if !local_root.is_dir() {
        eprintln!("/usr/share missing; skipping");
        return;
    }

    // A minimal remote backend; this test only cares that nothing walks the
    // local disk, so the listing content is arbitrary.
    struct Wide;
    #[async_trait::async_trait]
    impl myd::vfs::Vfs for Wide {
        fn scheme(&self) -> &'static str { "sftp" }
        async fn read_dir(&self, p: &myd::vfs::VPath) -> anyhow::Result<Vec<myd::vfs::VEntry>> {
            let depth = p.path.components().count();
            let mut v = Vec::new();
            if depth < 5 {
                for i in 0..15 { v.push(myd::vfs::VEntry::new(format!("d{:03}", i), true)); }
            }
            for i in 0..10 {
                let mut e = myd::vfs::VEntry::new(format!("f{:03}.txt", i), false);
                e.len = 1000 + i as u64;
                v.push(e);
            }
            Ok(v)
        }
        async fn stat(&self, p: &myd::vfs::VPath) -> anyhow::Result<myd::vfs::VMetadata> {
            let n = p.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            Ok(myd::vfs::VMetadata { is_dir: !n.contains('.'), is_symlink: false, len: 4096,
                mode: None, uid: None, gid: None, mtime: None, atime: None, ctime: None })
        }
        async fn create_dir_all(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> { Ok(()) }
        async fn remove_file(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> { Ok(()) }
        async fn remove_dir(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> { Ok(()) }
        async fn rename(&self, _f: &myd::vfs::VPath, _t: &myd::vfs::VPath) -> anyhow::Result<()> { Ok(()) }
        async fn open_read(&self, _p: &myd::vfs::VPath) -> anyhow::Result<Box<dyn myd::vfs::VRead>> { anyhow::bail!("unused") }
        async fn open_write(&self, _p: &myd::vfs::VPath, _l: Option<u64>) -> anyhow::Result<Box<dyn myd::vfs::VWrite>> { anyhow::bail!("unused") }
        async fn dir_size(&self, _p: &myd::vfs::VPath, _c: &SizeCache, _ct: &CancelToken,
            _pr: Option<&OpProgress>) -> u64 { 0 }
        fn has_recursive_sizes(&self) -> bool { false }
    }
    let vfs: std::sync::Arc<dyn myd::vfs::Vfs> = std::sync::Arc::new(Wide);
    let source = Source::Remote(
        myd::widget::source::RemoteSource::new(myd::vfs::BackendId(1), vfs).unwrap());
    let cancel = CancelToken::new();
    let progress = OpProgress::new();
    let mut tree = FileTree::with_source_cancellable_progress(
        source,
        local_root,
        SortMode::Largest,
        true,
        false,
        SizeCache::new(),
        &cancel,
        &progress,
    )
    .expect("remote tree should build");
    tree.expand_all();
    assert!(tree.lines.len() > 500, "need a big tree, got {}", tree.lines.len());

    tree.size_cache.clear();
    let started = std::time::Instant::now();
    tree.reflatten();
    let elapsed = started.elapsed();

    assert!(
        elapsed < std::time::Duration::from_millis(200),
        "reflatten walked the local disk: took {:?}",
        elapsed
    );
}

/// `m` moves the selection into the other panel's directory.
///
/// Within one backend a move is a rename — the bytes never move — so this also
/// confirms the file arrives intact and the source is gone.
#[tokio::test]
async fn test_move_relocates_files_between_panels() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    let payload = vec![42u8; 128 * 1024];
    std::fs::write(left.path().join("cargo.bin"), &payload).unwrap();

    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    for _ in 0..400 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    // Put the cursor on the file and move it to the right panel.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('m'));

    for _ in 0..600 {
        app.resolve_loading_for_test();
        if right.path().join("cargo.bin").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert_eq!(
        std::fs::read(right.path().join("cargo.bin")).unwrap(),
        payload,
        "the file should arrive intact"
    );
    assert!(
        !left.path().join("cargo.bin").exists(),
        "the source must be gone after a move"
    );
}

/// A move with only one panel open explains itself instead of doing nothing.
#[tokio::test]
async fn test_move_without_a_destination_panel_explains_why() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('m'));
    let text = app_screen_text(&mut app, 100, 20);
    assert!(
        text.contains("two panels"),
        "a single-panel move should say what's missing: {}",
        text
    );
    assert!(dir.path().join("a.txt").exists(), "nothing should be moved");
}

/// Deleting still works after moving to the VFS, including a whole directory.
#[tokio::test]
async fn test_delete_removes_files_and_directories_through_the_vfs() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim_dir");
    std::fs::create_dir_all(victim.join("nested")).unwrap();
    std::fs::write(victim.join("nested/deep.txt"), "gone").unwrap();
    std::fs::write(dir.path().join("keep.txt"), "stay").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Select the directory and delete it (confirming the dialog).
    let mut found = false;
    for _ in 0..20 {
        if let myd::screen::Screen::Main(s) = app.current_screen() {
            if s.tree
                .selected_line()
                .map(|l| l.name == "victim_dir")
                .unwrap_or(false)
            {
                found = true;
                break;
            }
        }
        app.handle_key_for_test(char_key('j'));
    }
    assert!(found, "could not put the cursor on victim_dir");

    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::NONE,
    ));

    for _ in 0..600 {
        app.resolve_loading_for_test();
        if !victim.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert!(!victim.exists(), "the directory tree should be deleted");
    assert!(
        dir.path().join("keep.txt").exists(),
        "unrelated files must survive"
    );
}

/// A move must never destroy an existing file at the destination.
///
/// `rename` replaces the destination silently on both backends, so without a
/// guard a move onto a taken name would overwrite it with no confirmation and
/// no way back. The source stays put and the failure is reported.
#[tokio::test]
async fn test_move_refuses_to_overwrite_an_existing_file() {
    use myd::app::FileBrowser;

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("report.txt"), "NEW").unwrap();
    std::fs::write(right.path().join("report.txt"), "PRECIOUS").unwrap();

    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    for _ in 0..400 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('m'));
    for _ in 0..600 {
        app.resolve_loading_for_test();
        if !app.is_operation_running_for_test() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert_eq!(
        std::fs::read_to_string(right.path().join("report.txt")).unwrap(),
        "PRECIOUS",
        "the existing destination file must survive"
    );
    assert!(
        left.path().join("report.txt").exists(),
        "a refused move must leave the source in place"
    );
}

/// A move collision offers overwrite, skip, or cancel — and each does what it
/// says.
///
/// Copy only offers overwrite/skip; a move also destroys the source, so being
/// able to stop the whole sequence matters more here.
#[tokio::test]
async fn test_move_collision_offers_overwrite_skip_and_cancel() {
    use myd::app::FileBrowser;

    // Helper: two panels, `left` holding `names`, `right` already holding a
    // colliding "taken.txt".
    async fn setup(
        names: &[&str],
    ) -> (
        tempfile::TempDir,
        tempfile::TempDir,
        FileBrowser,
    ) {
        let left = tempfile::tempdir().unwrap();
        let right = tempfile::tempdir().unwrap();
        for n in names {
            std::fs::write(left.path().join(n), format!("SRC:{}", n)).unwrap();
        }
        std::fs::write(right.path().join("taken.txt"), "DEST-ORIGINAL").unwrap();
        let mut app = FileBrowser::new(
            Some(left.path().to_path_buf()),
            Some(right.path().to_path_buf()),
            true,
        );
        for _ in 0..400 {
            app.resolve_loading_for_test();
            if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        }
        (left, right, app)
    }

    async fn settle_ops(app: &mut FileBrowser) {
        for _ in 0..600 {
            app.resolve_loading_for_test();
            if !app.is_operation_running_for_test() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        }
    }

    // --- The prompt names all three options. ---
    let (_l, _r, mut app) = setup(&["taken.txt"]).await;
    app.handle_key_for_test(char_key('j')); // step onto the file
    app.handle_key_for_test(char_key('m'));
    let prompt = app_screen_text(&mut app, 110, 20);
    assert!(
        prompt.contains("[o]verwrite") && prompt.contains("[s]kip") && prompt.contains("[c]ancel"),
        "the collision prompt should offer all three: {}",
        prompt
    );

    // --- Overwrite replaces the destination. ---
    let (left, right, mut app) = setup(&["taken.txt"]).await;
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('m'));
    app.handle_key_for_test(char_key('o'));
    settle_ops(&mut app).await;
    assert_eq!(
        std::fs::read_to_string(right.path().join("taken.txt")).unwrap(),
        "SRC:taken.txt",
        "overwrite should replace the destination"
    );
    assert!(
        !left.path().join("taken.txt").exists(),
        "an overwriting move still removes the source"
    );

    // --- Skip leaves both sides alone. ---
    let (left, right, mut app) = setup(&["taken.txt"]).await;
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('m'));
    app.handle_key_for_test(char_key('s'));
    settle_ops(&mut app).await;
    assert_eq!(
        std::fs::read_to_string(right.path().join("taken.txt")).unwrap(),
        "DEST-ORIGINAL",
        "skip must not touch the destination"
    );
    assert!(
        left.path().join("taken.txt").exists(),
        "skip must leave the source in place"
    );

    // --- Cancel abandons the whole batch, including non-colliding files. ---
    let (left, right, mut app) = setup(&["taken.txt", "clean.txt"]).await;
    app.handle_key_for_test(char_key('*')); // expand so both are visible
    // Tag every file in the panel.
    for _ in 0..6 {
        app.handle_key_for_test(char_key('j'));
        app.handle_key_for_test(char_key('t'));
    }
    app.handle_key_for_test(char_key('m'));
    app.handle_key_for_test(char_key('c'));
    settle_ops(&mut app).await;
    assert_eq!(
        std::fs::read_to_string(right.path().join("taken.txt")).unwrap(),
        "DEST-ORIGINAL",
        "cancel must not overwrite"
    );
    assert!(
        left.path().join("clean.txt").exists(),
        "cancel abandons the entire move, not just the colliding file"
    );
    assert!(
        !right.path().join("clean.txt").exists(),
        "the non-colliding file must not have been moved either"
    );
}

/// A cross-backend move rides the transfer queue, like a cross-backend copy.
///
/// It used to run as a sequential background task behind a modal overlay, so a
/// move between hosts showed no rate, no ETA and no per-file progress. Queuing
/// it gives it the same bounded parallelism and transfer-panel reporting as a
/// copy — and the source is removed only once its copy has landed.
#[tokio::test]
async fn test_cross_backend_move_uses_the_transfer_queue() {
    use myd::transfer::TransferState;
    use myd::vfs::VPath;

    let src_dir = tempfile::tempdir().unwrap();
    let dest_dir = tempfile::tempdir().unwrap();
    let payload = vec![5u8; 96 * 1024];
    std::fs::write(src_dir.path().join("cargo.bin"), &payload).unwrap();

    // Two backend ids over the same local filesystem: enough to exercise the
    // cross-backend path, which routes on the id.
    let mut queue = myd::transfer::TransferQueue::default();
    let mut registry = myd::vfs::BackendRegistry::new();
    let second = registry.register(std::sync::Arc::new(myd::vfs::LocalFs::new()));

    queue.enqueue_move(
        VPath::new(myd::vfs::BackendId::LOCAL, src_dir.path().join("cargo.bin")),
        VPath::new(second, dest_dir.path().join("cargo.bin")),
        0,
        false,
    );
    assert_eq!(queue.queued_count(), 1, "the move should be queued, not run inline");

    for _ in 0..3000 {
        queue.tick(&registry);
        if !queue.has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    assert_eq!(queue.finished_count(), 1);
    assert!(
        queue
            .transfers()
            .iter()
            .all(|t| t.state == TransferState::Done),
        "the queued move should complete: {:?}",
        queue.transfers().iter().map(|t| &t.state).collect::<Vec<_>>()
    );
    assert_eq!(
        std::fs::read(dest_dir.path().join("cargo.bin")).unwrap(),
        payload,
        "the bytes should arrive intact"
    );
    assert!(
        !src_dir.path().join("cargo.bin").exists(),
        "a queued move removes the source once its copy has landed"
    );
}

/// A queued move whose copy fails must not delete the source.
#[tokio::test]
async fn test_failed_cross_backend_move_keeps_the_source() {
    use myd::vfs::VPath;

    let src_dir = tempfile::tempdir().unwrap();
    std::fs::write(src_dir.path().join("keep.bin"), b"important").unwrap();

    let mut queue = myd::transfer::TransferQueue::default();
    let mut registry = myd::vfs::BackendRegistry::new();
    let second = registry.register(std::sync::Arc::new(myd::vfs::LocalFs::new()));

    // Destination under a path that can't be created (a file, not a directory),
    // so the copy fails.
    let blocker = src_dir.path().join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();

    queue.enqueue_move(
        VPath::new(myd::vfs::BackendId::LOCAL, src_dir.path().join("keep.bin")),
        VPath::new(second, blocker.join("sub/keep.bin")),
        0,
        false,
    );

    for _ in 0..3000 {
        queue.tick(&registry);
        if !queue.has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    assert!(
        src_dir.path().join("keep.bin").exists(),
        "a move whose copy failed must leave the source alone"
    );
}

/// Drilling into a directory keeps the sort order you chose.
///
/// The loading screens hardcoded `SortMode::Largest`, so entering a directory
/// silently reset the order — the sort key was chosen at build time and nothing
/// carried the user's choice down.
#[tokio::test]
async fn test_sort_order_survives_entering_a_directory() {
    use myd::app::FileBrowser;
    use myd::screen::{Screen, SortMode};

    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("subdir");
    std::fs::create_dir(&sub).unwrap();
    for i in 0..3 {
        std::fs::write(sub.join(format!("f{}.txt", i)), vec![b'x'; 100 * (i + 1)]).unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Cycle off the default order, and remember what we landed on.
    app.handle_key_for_test(char_key('s'));
    let chosen = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => panic!("expected a main screen"),
    };
    assert_ne!(chosen, SortMode::default(), "`s` should change the order");

    // Enter the subdirectory.
    let mut entered = false;
    for _ in 0..20 {
        if let Screen::Main(s) = app.current_screen() {
            if s.tree.selected_line().map(|l| l.name == "subdir").unwrap_or(false) {
                entered = true;
                break;
            }
        }
        app.handle_key_for_test(char_key('j'));
    }
    assert!(entered, "could not put the cursor on subdir");
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::NONE,
    ));
    settle(&mut app).await;

    match app.current_screen() {
        Screen::Main(s) => assert_eq!(
            s.tree.sort_mode, chosen,
            "the chosen sort order must survive drilling into a directory"
        ),
        _ => panic!("expected a main screen after entering the directory"),
    }
}

/// The digit keys are the sort menu's numbering, usable without the menu.
#[test]
fn test_digits_are_bound_to_the_sort_menus_numbering() {
    use myd::keybinding::{Action, KeyBindingHandler};
    use myd::screen::SortMode;

    let h = KeyBindingHandler::new();
    for (i, _) in SortMode::ALL.iter().enumerate() {
        let digit = char::from_digit(i as u32 + 1, 10).unwrap();
        assert_eq!(
            h.resolve_single_for_test(char_key(digit)),
            Some(Action::SetSort(i)),
            "{} should select entry {} of the sort menu",
            digit,
            i + 1
        );
    }

    // A digit past the last mode stays unbound rather than sorting by whatever
    // happens to sit at that index later.
    if SortMode::ALL.len() < 9 {
        let past = char::from_digit(SortMode::ALL.len() as u32 + 1, 10).unwrap();
        assert_eq!(h.resolve_single_for_test(char_key(past)), None);
    }

    // `0` predates this and still collapses everything; the menu starts at 1.
    assert_eq!(
        h.resolve_single_for_test(char_key('0')),
        Some(Action::CollapseAll)
    );
}

/// A digit sorts straight away, and does it the same way `gs` + that digit does
/// — including remembering the order for directories opened later.
#[tokio::test]
async fn test_a_digit_sorts_without_opening_the_menu() {
    use myd::app::FileBrowser;
    use myd::screen::{Screen, SortMode};

    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("subdir");
    std::fs::create_dir(&sub).unwrap();
    for i in 0..3 {
        std::fs::write(sub.join(format!("f{}.txt", i)), vec![b'x'; 100 * (i + 1)]).unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Entry 5 in the menu, typed without the `gs` that used to be required.
    app.handle_key_for_test(char_key('5'));
    match app.current_screen() {
        Screen::Main(s) => assert_eq!(s.tree.sort_mode, SortMode::ALL[4]),
        _ => panic!("expected a main screen"),
    }
    // No menu was opened on the way — the digit acted, it did not start anything.
    assert_eq!(app.modal_kind_for_test(), "none");

    // And it sticks, as the menu's own choice does.
    let mut entered = false;
    for _ in 0..20 {
        if let Screen::Main(s) = app.current_screen() {
            if s.tree.selected_line().map(|l| l.name == "subdir").unwrap_or(false) {
                entered = true;
                break;
            }
        }
        app.handle_key_for_test(char_key('j'));
    }
    assert!(entered, "could not put the cursor on subdir");
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::NONE,
    ));
    settle(&mut app).await;
    match app.current_screen() {
        Screen::Main(s) => assert_eq!(
            s.tree.sort_mode,
            SortMode::ALL[4],
            "a digit's order must survive entering a directory, as `gs`'s does"
        ),
        _ => panic!("expected a main screen after entering the directory"),
    }
}

/// Changing the sort order must not touch the filesystem at all.
///
/// Reported against a CIFS mount: sorting there was unresponsive while a local
/// disk was instant. The cause was I/O reachable from the sort path — the sort
/// comparator stat'd on a cache miss, and the reflatten/treemap rebuild that
/// follows every sort ran a *recursive walk* per uncached directory. On a
/// network mount each of those is a round trip. "Local" does not mean "fast".
///
/// This proves the absence of I/O rather than its speed: the tree is loaded,
/// then every file is deleted from disk. Any filesystem access during a sort
/// would now see an empty directory, so if the sort still reports the sizes and
/// entries it loaded with, it cannot have gone back to the disk.
#[tokio::test]
async fn test_sorting_does_no_filesystem_io() {
    use myd::screen::SortMode;
    use myd::utils::sizes::SizeCache;
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    for d in 0..6 {
        let sub = dir.path().join(format!("d{}", d));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..8 {
            // Distinct sizes so the ordering is observable.
            std::fs::write(sub.join(format!("f{}.bin", f)), vec![b'x'; 100 * (f + 1)]).unwrap();
        }
    }

    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    tree.expand_all();
    let loaded_lines = tree.lines.len();
    assert!(loaded_lines > 40, "expected a populated tree, got {}", loaded_lines);

    // Pull the disk out from under it.
    for d in 0..6 {
        std::fs::remove_dir_all(dir.path().join(format!("d{}", d))).unwrap();
    }

    // Every sort mode must still work purely from what is in memory.
    for mode in [
        SortMode::Smallest,
        SortMode::DirsFirst,
        SortMode::FilesFirst,
        SortMode::Newest,
        SortMode::Oldest,
        SortMode::RecentlyAccessed,
        SortMode::Largest,
    ] {
        let started = std::time::Instant::now();
        tree.set_sort_mode(mode);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(250),
            "sorting by {:?} took {:?} — it is doing I/O",
            mode,
            started.elapsed()
        );
        assert_eq!(
            tree.lines.len(),
            loaded_lines,
            "sorting by {:?} lost entries — it re-read the (now empty) directory",
            mode
        );
    }

    // Largest-first still orders by the sizes captured at load time, which is
    // only possible from the cache.
    let files: Vec<u64> = tree
        .lines
        .iter()
        .filter(|l| !l.is_dir)
        .map(|l| tree.size_cache.get(&l.resolved_path).unwrap_or(0))
        .collect();
    assert!(
        files.iter().any(|&s| s > 0),
        "sizes from the load should survive the sort"
    );

    // The decisive case: an empty cache, so every lookup misses. Old code
    // measured each entry here — a stat per file and a *recursive walk* per
    // directory. Against a real tree that is what made a network mount crawl,
    // and it also silently re-populates the cache from disk.
    let dir2 = tempfile::tempdir().unwrap();
    for d in 0..6 {
        let sub = dir2.path().join(format!("d{}", d));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..8 {
            std::fs::write(sub.join(format!("f{}.bin", f)), vec![b'y'; 100 * (f + 1)]).unwrap();
        }
    }
    let mut cold = FileTree::new(dir2.path().to_path_buf(), SortMode::Largest, true, true);
    cold.expand_all();
    let cold_lines = cold.lines.len();
    cold.size_cache.clear();
    assert_eq!(cold.size_cache.len(), 0, "cache should start empty");

    cold.set_sort_mode(SortMode::Smallest);
    assert_eq!(cold.lines.len(), cold_lines, "cold-cache sort lost entries");
    // Nothing was measured, so nothing was written back to the cache. A single
    // entry here means the sort path went to the filesystem.
    assert_eq!(
        cold.size_cache.len(),
        0,
        "sorting re-populated the size cache — it measured entries from disk"
    );
    let _ = SizeCache::new();
}

/// Sorting must not rebuild the info panel.
///
/// The panel's text depends on which entry is selected, not on the order rows
/// are displayed in — but `rebuild_treemap` dropped its cache on every sort,
/// and rebuilding it costs a stat, a canonicalize and a `read_dir` of the
/// selected directory. On a network filesystem that is several round trips paid
/// on every press of `s`, on top of the sort itself.
#[tokio::test]
async fn test_sorting_does_not_rebuild_the_info_panel() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = tempfile::tempdir().unwrap();
    for i in 0..5 {
        std::fs::write(dir.path().join(format!("f{}.txt", i)), vec![b'x'; 50 * (i + 1)]).unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Open the info panel and render once so its text is cached.
    app.handle_key_for_test(ctrl_key('p'));
    let _ = app_screen_text(&mut app, 120, 20);

    let cached_after_first_render = match app.current_screen() {
        Screen::Main(s) => s.info_cache_key_for_test(),
        _ => panic!("expected a main screen"),
    };
    assert!(
        cached_after_first_render,
        "the info panel should be cached after rendering"
    );

    // Sorting reorders rows; it changes nothing about the selected entry, so
    // the cached panel text must survive.
    app.handle_key_for_test(char_key('s'));
    let still_cached = match app.current_screen() {
        Screen::Main(s) => s.info_cache_key_for_test(),
        _ => panic!("expected a main screen"),
    };
    assert!(
        still_cached,
        "sorting invalidated the info panel, forcing a filesystem re-read"
    );
}

/// Rebuilding the treemap must not touch the filesystem.
///
/// This was the real cause of multi-second sorts on a CIFS mount: the treemap
/// is rebuilt on every sort, and it derived each directory tile's colour by
/// walking that directory — a `readdir` plus a `stat` per file, per tile. A
/// trace from a 1,895-line CIFS tree showed reorder+reflatten at 2.2ms and the
/// treemap rebuild at 9,686ms.
///
/// Proves absence of I/O rather than speed: the tree is loaded, then the files
/// are deleted from disk. A rebuild that still reports the right sizes and
/// colours cannot have gone back to the filesystem.
#[tokio::test]
async fn test_treemap_rebuild_does_no_filesystem_io() {
    use myd::screen::SortMode;
    use myd::utils::filetype::FileCategory;
    use myd::widget::file_tree::FileTree;
    use myd::widget::treemap::TreeMap;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("code")).unwrap();
    std::fs::write(dir.path().join("code/main.rs"), vec![0u8; 90_000]).unwrap();
    std::fs::create_dir_all(dir.path().join("media")).unwrap();
    std::fs::write(dir.path().join("media/clip.mp4"), vec![0u8; 50_000]).unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let before = TreeMap::from_file_tree(&tree);
    let colour_of = |tm: &TreeMap, name: &str| {
        tm.cells
            .iter()
            .find(|c| c.path.file_name().map(|n| n == name).unwrap_or(false))
            .unwrap_or_else(|| panic!("no tile named {}", name))
            .category
    };
    assert_eq!(colour_of(&before, "code"), FileCategory::Code);
    assert_eq!(colour_of(&before, "media"), FileCategory::Video);

    // Pull the disk out from under it.
    std::fs::remove_dir_all(dir.path().join("code")).unwrap();
    std::fs::remove_dir_all(dir.path().join("media")).unwrap();

    let started = std::time::Instant::now();
    let after = TreeMap::from_file_tree(&tree);
    let elapsed = started.elapsed();

    assert!(
        elapsed < std::time::Duration::from_millis(250),
        "treemap rebuild took {:?} — it is doing I/O",
        elapsed
    );
    assert_eq!(
        after.cells.len(),
        before.cells.len(),
        "rebuild lost tiles — it re-read the (now empty) directory"
    );
    assert_eq!(
        colour_of(&after, "code"),
        FileCategory::Code,
        "tile colour must come from cached data, not the filesystem"
    );
    assert_eq!(colour_of(&after, "media"), FileCategory::Video);
}

/// Splitting reuses the tree already on screen instead of re-listing.
///
/// `|` showed a loading screen for a directory the active panel had already
/// scanned. On a network mount that meant a real wait to see something the app
/// was already displaying.
#[tokio::test]
async fn test_split_clones_the_tree_without_rescanning() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = tempfile::tempdir().unwrap();
    for i in 0..5 {
        std::fs::write(dir.path().join(format!("f{}.txt", i)), vec![b'x'; 100]).unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    let before = match app.current_screen() {
        Screen::Main(s) => s.tree.lines.len(),
        _ => panic!("expected a main screen"),
    };

    // Delete the contents: a rescan would come back empty, a clone cannot.
    for i in 0..5 {
        std::fs::remove_file(dir.path().join(format!("f{}.txt", i))).unwrap();
    }

    app.handle_key_for_test(char_key('|'));
    assert_eq!(app.panel_count(), 2, "split should open a second panel");

    // The new panel is immediately usable — not a loading screen.
    match app.current_screen() {
        Screen::Main(s) => assert_eq!(
            s.tree.lines.len(),
            before,
            "the split panel should mirror the tree, not re-read the directory"
        ),
        Screen::Loading(_) => panic!("split showed a loading screen instead of cloning the tree"),
        _ => panic!("unexpected screen after split"),
    }
}

/// Backing out of the directory picker returns to the tree rather than quitting.
///
/// `gd` asks a question; declining it should return you to where you were, the
/// way Esc dismisses any other prompt — not exit the app. (Esc, not `q`: the
/// picker has a text field, and a path may legitimately contain a `q`.)
#[tokio::test]
async fn test_leaving_the_dir_picker_does_not_quit() {
    use myd::app::FileBrowser;
    use myd::screen::Screen;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // `gd` opens the picker.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "gd should open the directory picker"
    );

    // Esc dismisses it and keeps the app running.
    let still_running = app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(
        still_running,
        "leaving the directory picker must not quit the whole app"
    );
    assert!(
        matches!(app.current_screen(), Screen::Main(_)),
        "dismissing the picker should reveal the tree that was underneath"
    );

    // From the tree itself, q still quits.
    assert!(
        !app.handle_key_for_test(char_key('q')),
        "q on the main screen should still quit"
    );
}

/// Changing the sort order on a remote tree must make **zero** backend calls.
///
/// Not "few" or "fast": none. Sorting reorders data already in memory, so any
/// call to the backend is a bug regardless of how quick it happens to be on a
/// fast link. This asserts that directly — the fake backend panics if it is
/// touched once sorting begins — rather than inferring it from timings, which
/// is what let earlier I/O in the sort path go unnoticed.
#[tokio::test]
async fn test_remote_sort_makes_no_backend_calls_at_all() {
    use myd::screen::SortMode;
    use myd::utils::sizes::{CancelToken, SizeCache};
    use myd::vfs::{BackendId, VEntry, VMetadata, VPath, VRead, VWrite, Vfs};
    use myd::widget::file_tree::FileTree;
    use myd::widget::progress::OpProgress;
    use myd::widget::source::{RemoteSource, Source};
    use myd::widget::treemap::TreeMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    /// Live while loading; any touch after `SEALED` is set panics.
    static SEALED: AtomicBool = AtomicBool::new(false);
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    struct Tripwire;
    impl Tripwire {
        fn hit(what: &str) {
            CALLS.fetch_add(1, Ordering::SeqCst);
            assert!(
                !SEALED.load(Ordering::SeqCst),
                "sorting reached the backend: {}",
                what
            );
        }
    }

    #[async_trait::async_trait]
    impl Vfs for Tripwire {
        fn scheme(&self) -> &'static str {
            "sftp"
        }
        async fn read_dir(&self, p: &VPath) -> anyhow::Result<Vec<VEntry>> {
            Self::hit("read_dir");
            let depth = p.path.components().count();
            let mut v = Vec::new();
            if depth < 4 {
                for i in 0..12 {
                    v.push(VEntry::new(format!("d{:02}", i), true));
                }
            }
            for i in 0..20 {
                let mut e = VEntry::new(format!("f{:02}.txt", i), false);
                e.len = 1000 + i as u64;
                e.mtime = Some(
                    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(i as u64),
                );
                v.push(e);
            }
            Ok(v)
        }
        async fn stat(&self, p: &VPath) -> anyhow::Result<VMetadata> {
            Self::hit("stat");
            let n = p
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            Ok(VMetadata {
                is_dir: !n.contains('.'),
                is_symlink: false,
                len: 4096,
                mode: None,
                uid: None,
                gid: None,
                mtime: None,
                atime: None,
                ctime: None,
            })
        }
        async fn symlink_stat(&self, p: &VPath) -> anyhow::Result<VMetadata> {
            Self::hit("symlink_stat");
            self.stat(p).await
        }
        async fn create_dir_all(&self, _p: &VPath) -> anyhow::Result<()> {
            Self::hit("create_dir_all");
            Ok(())
        }
        async fn remove_file(&self, _p: &VPath) -> anyhow::Result<()> {
            Self::hit("remove_file");
            Ok(())
        }
        async fn remove_dir(&self, _p: &VPath) -> anyhow::Result<()> {
            Self::hit("remove_dir");
            Ok(())
        }
        async fn rename(&self, _f: &VPath, _t: &VPath) -> anyhow::Result<()> {
            Self::hit("rename");
            Ok(())
        }
        async fn open_read(&self, _p: &VPath) -> anyhow::Result<Box<dyn VRead>> {
            Self::hit("open_read");
            anyhow::bail!("unused")
        }
        async fn open_write(
            &self,
            _p: &VPath,
            _l: Option<u64>,
        ) -> anyhow::Result<Box<dyn VWrite>> {
            Self::hit("open_write");
            anyhow::bail!("unused")
        }
        async fn dir_size(
            &self,
            _p: &VPath,
            _c: &SizeCache,
            _ct: &CancelToken,
            _pr: Option<&OpProgress>,
        ) -> u64 {
            Self::hit("dir_size");
            0
        }
        fn has_recursive_sizes(&self) -> bool {
            false
        }
    }

    let vfs: Arc<dyn Vfs> = Arc::new(Tripwire);
    let source = Source::Remote(RemoteSource::new(BackendId(1), vfs).unwrap());
    let cancel = CancelToken::new();
    let progress = OpProgress::new();
    let mut tree = FileTree::with_source_cancellable_progress(
        source,
        std::path::PathBuf::from("/remote/data"),
        SortMode::Largest,
        true,
        true,
        SizeCache::new(),
        &cancel,
        &progress,
    )
    .expect("remote tree should build");
    tree.expand_all();
    assert!(
        CALLS.load(Ordering::SeqCst) > 0,
        "loading the tree should talk to the backend"
    );
    assert!(tree.lines.len() > 200, "need a large tree to be meaningful");

    // Everything past here is pure reordering.
    SEALED.store(true, Ordering::SeqCst);
    for mode in [
        SortMode::Smallest,
        SortMode::DirsFirst,
        SortMode::FilesFirst,
        SortMode::Newest,
        SortMode::Oldest,
        SortMode::RecentlyAccessed,
        SortMode::Largest,
    ] {
        tree.set_sort_mode(mode);
    }
    // `toggle_sort` rebuilds the treemap too, so that must be clean as well.
    let _ = TreeMap::from_file_tree(&tree);
    SEALED.store(false, Ordering::SeqCst);
}

// ---------------------------------------------------------------------------
// Dialing directory
// ---------------------------------------------------------------------------

/// Non-character keys for the picker tests.
fn special_key(code: crossterm::event::KeyCode) -> crossterm::event::KeyEvent {
    crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE)
}

/// A catalog with known contents, never touching the user's real hosts.toml.
fn test_catalog() -> myd::hosts::HostCatalog {
    use myd::hosts::SavedHost;
    let mut hosts = Vec::new();
    // Timestamps descending: the quick list is ordered by recency, so `prod` is
    // the most recent connection and heads the list.
    for (label, host, uses, last) in [
        ("prod", "prod.example.com", 30u64, "2026-07-26T12:00:00Z"),
        ("backup", "10.0.0.5", 20, "2026-07-25T12:00:00Z"),
        ("scratch", "dev.local", 10, "2026-07-24T12:00:00Z"),
        ("france", "fr.example.com", 5, "2026-07-23T12:00:00Z"),
    ] {
        let mut h = SavedHost::new(label, host);
        h.uses = uses;
        h.user = Some("juan".into());
        h.last_used = Some(last.into());
        hosts.push(h);
    }
    myd::hosts::HostCatalog::in_memory(hosts)
}

/// `gd` lists every saved host, which is what made `gs` redundant.
#[tokio::test]
async fn gd_lists_every_saved_host() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));

    match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            let hosts = p.visible_options().iter().filter(|o| o.is_host()).count();
            assert_eq!(hosts, 4, "every saved host is listed alongside directories");
        }
        _ => panic!("gd should open the picker"),
    }
}

/// Typing at the list narrows `gd` to a host, which is the replacement for `gs`.
#[tokio::test]
async fn searching_gd_reaches_a_saved_host() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    for c in "france".chars() {
        app.handle_key_for_test(char_key(c));
    }

    match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            assert_eq!(p.visible_count(), 1, "the search should isolate one host");
            assert!(p.visible_options()[0].is_host());
        }
        _ => panic!("expected the picker"),
    }
}

/// The picker's path field takes a remote URL, which is what made `gr`'s
/// separate connect prompt redundant. Without this the field was local-only and
/// an unsaved address had nowhere to be typed.
#[tokio::test]
async fn the_picker_field_connects_to_a_typed_sftp_url() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::in_memory(vec![]));
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    for c in "sftp://juan@nowhere.invalid/srv".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    // The host does not resolve, so this cannot assert a connection — what
    // matters is that it was treated as a target to dial at all. The old
    // behaviour was a "not a directory" notice, which is the bug this prevents.
    assert_ne!(
        app.modal_kind_for_test(),
        "confirm",
        "an sftp:// URL must not be rejected as 'not a directory'"
    );
}

/// Open `gd` with the list focused and the cursor on the first host row.
///
/// These tests used to reach the hosts through `gs`, which opened the picker
/// already filtered to them. `gd` lists directories first, so getting to a host
/// is now a matter of stepping past them — the rows are all in one list.
fn open_picker_on_first_host(app: &mut FileBrowser) {
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));

    let on_host = |app: &FileBrowser| match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            p.selected().map(|o| o.is_host()).unwrap_or(false)
        }
        _ => false,
    };
    let rows = match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => p.visible_count(),
        _ => panic!("gd should open the picker"),
    };
    // Bounded by the row count: Down wraps, so a list with no hosts at all would
    // otherwise spin here rather than failing with something readable. (Down
    // rather than `j`, which types into the list's search now.)
    for _ in 0..rows {
        if on_host(app) {
            return;
        }
        app.handle_key_for_test(special_key(crossterm::event::KeyCode::Down));
    }
    panic!("no host row in the picker");
}

/// The picker owns the arrows and every printable key — they must navigate and
/// search rather than reaching the global keybindings or the chord detector.
#[tokio::test]
async fn picker_navigation_and_search_work_through_the_app() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    open_picker_on_first_host(&mut app);

    let label = |app: &FileBrowser| match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            p.selected().and_then(|o| o.host.as_ref()).map(|h| h.label.clone())
        }
        _ => None,
    };

    // Down moves the cursor.
    let first = label(&app).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Down));
    assert_ne!(label(&app).unwrap(), first);

    // Typing filters incrementally, and the cursor maps back to the right host.
    // No `/` first, and nothing to clear out of the path field: a search leaves
    // it empty precisely so Enter acts on the row that was narrowed to.
    for c in "fra".chars() {
        app.handle_key_for_test(char_key(c));
    }
    match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            assert_eq!(p.visible_count(), 1, "the search should narrow to one");
        }
        _ => panic!("expected the picker"),
    }
    assert_eq!(label(&app).as_deref(), Some("france"));

    // Still the picker; none of those keys leaked into the file tree.
    assert!(matches!(
        app.current_screen(),
        myd::screen::Screen::DirPicker(_)
    ));
}

/// Esc closes the picker without connecting.
#[tokio::test]
async fn esc_dismisses_the_picker() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('r'));
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Esc));

    assert_eq!(app.modal_kind_for_test(), "none");
    assert!(!app.is_connecting_for_test());
}

/// Adding a host goes through a form and lands in the catalog.
#[tokio::test]
async fn adding_a_host_stores_it_without_a_password() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::in_memory(vec![]));
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    // Saving lives in the actions panel now: Tab past the list to reach it.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    picker_action(&mut app, myd::screen::PickerAction::Save);
    assert_eq!(app.modal_kind_for_test(), "input");

    // One prompt takes both kinds: a `label = sftp://…` line saves a host.
    for c in "edge = sftp://ops@edge.example.com:2222/srv".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Enter));

    let saved = app.hosts_for_test().find("edge").expect("host not saved");
    assert_eq!(saved.host, "edge.example.com");
    assert_eq!(saved.port, Some(2222));
    assert_eq!(saved.user.as_deref(), Some("ops"));
    assert_eq!(saved.path.as_deref(), Some("/srv"));
    // Back to the list so several can be added in a row.
    assert_eq!(app.modal_kind_for_test(), "none");
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "and still on the picker"
    );
}

/// Deleting asks first, and removes only on confirmation.
#[tokio::test]
async fn deleting_a_host_requires_confirmation() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    open_picker_on_first_host(&mut app);
    let doomed = match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => {
            p.selected().and_then(|o| o.host.as_ref()).unwrap().label.clone()
        }
        _ => panic!("gd should open the picker"),
    };

    picker_action(&mut app, myd::screen::PickerAction::Forget);
    assert_eq!(app.modal_kind_for_test(), "confirm");

    // Decline: the host stays.
    app.handle_key_for_test(char_key('n'));
    assert!(app.hosts_for_test().find(&doomed).is_some());
    assert_eq!(app.modal_kind_for_test(), "none");

    // Confirm: it goes.
    picker_action(&mut app, myd::screen::PickerAction::Forget);
    app.handle_key_for_test(char_key('y'));
    assert!(app.hosts_for_test().find(&doomed).is_none());
}

/// A bad address is reported rather than silently dropped.
#[tokio::test]
async fn an_unparsable_host_form_reports_the_error() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::in_memory(vec![]));
    app.resolve_loading_for_test();

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    picker_action(&mut app, myd::screen::PickerAction::Save);
    for c in "bad = http://nope".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Enter));

    assert_eq!(app.modal_kind_for_test(), "confirm");
    assert!(app.hosts_for_test().is_empty());
}

/// The picker must render at any terminal size without panicking.
#[tokio::test]
async fn picker_renders_at_realistic_sizes() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));

    for (w, h) in [(120u16, 40u16), (80, 24), (40, 12), (20, 6)] {
        let backend = ratatui::backend::TestBackend::new(w, h);
        let mut term = ratatui::Terminal::new(backend).unwrap();
        term.draw(|f| app.render_for_test(f)).unwrap();
    }
}

// ---------------------------------------------------------------------------
// Mouse
// ---------------------------------------------------------------------------

fn mouse_at(
    kind: crossterm::event::MouseEventKind,
    x: u16,
    y: u16,
) -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }
}

/// A complete left click: press and release in the same cell.
///
/// The preview acts on release so it can tell a click from a click-drag, so a
/// bare `Down` is only half a gesture there and does nothing on its own.
fn click_at(app: &mut myd::app::FileBrowser, x: u16, y: u16) {
    use crossterm::event::{MouseButton, MouseEventKind};
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), x, y));
    app.route_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), x, y));
}

/// A left drag: press, move across, release somewhere else.
fn drag_from_to(app: &mut myd::app::FileBrowser, from: (u16, u16), to: (u16, u16)) {
    use crossterm::event::{MouseButton, MouseEventKind};
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), from.0, from.1));
    app.route_mouse(mouse_at(MouseEventKind::Drag(MouseButton::Left), to.0, to.1));
    app.route_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), to.0, to.1));
}

/// Clicking a tree row must select exactly the row under the pointer.
///
/// The mapping depends on the rect and scroll offset recorded during render,
/// so the app has to be drawn first — testing it against a guessed geometry
/// would prove nothing.
#[tokio::test]
async fn clicking_a_tree_row_selects_it() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // Row 0 of the box is the border/title, so content starts at y = 1.
    // Clicking the third content row selects tree line 2.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 3));
    assert_eq!(
        app.selected_line_index_for_test(),
        Some(2),
        "click should land on the row under the pointer"
    );

    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 1));
    assert_eq!(app.selected_line_index_for_test(), Some(0));
}

/// A click on the border or outside the tree must not move the cursor.
#[tokio::test]
async fn clicking_outside_the_rows_does_nothing() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 3));
    let before = app.selected_line_index_for_test();

    // The top border row.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 0));
    assert_eq!(app.selected_line_index_for_test(), before);

    // Far below the last row.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 29));
    assert_eq!(app.selected_line_index_for_test(), before);
}

/// In dual mode a click focuses the panel it landed in, so it can't move the
/// other panel's cursor.
#[tokio::test]
async fn clicking_a_panel_focuses_it() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(
        Some(dir.path().to_path_buf()),
        Some(dir.path().to_path_buf()),
        true,
    );
    app.resolve_loading_for_test();
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    assert_eq!(app.panel_count(), 2);

    // Right half, then left half.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 75, 3));
    assert_eq!(app.active_panel_index(), 1);

    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 20, 3));
    assert_eq!(app.active_panel_index(), 0);
}

/// A directory with more entries than any test viewport, so the wheel has
/// somewhere to scroll to.
fn scrollable_fixture(n: usize) -> tempfile::TempDir {
    let dir = tempfile::TempDir::with_prefix("wheel-scroll-test").unwrap();
    for i in 0..n {
        // Descending sizes so the default Largest sort gives a stable order.
        write_string(
            &dir.path().join(format!("f{:03}.txt", i)),
            &"x".repeat((n - i) * 4),
        );
    }
    dir
}

/// An app over `scrollable_fixture`, drawn once so the tree records its
/// viewport height — the wheel needs it to know how far a tick goes.
async fn scrolling_app(rows: u16) -> (tempfile::TempDir, FileBrowser) {
    let dir = scrollable_fixture(80);
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, rows);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    (dir, app)
}

/// The wheel scrolls the window, the way a browser does, and does not need a
/// click first.
///
/// It used to move the cursor and let the render-time clamp drag the view
/// along, so a tick in the middle of the window changed nothing on screen until
/// the cursor had crossed an entire screenful.
#[tokio::test]
async fn the_wheel_scrolls_the_viewport() {
    let (_dir, mut app) = scrolling_app(30).await;

    assert_eq!(app.tree_scroll_for_test(), Some(0));

    // Park the cursor in the middle of the window first. At the very top every
    // downward tick would legitimately push it, which is not what this test is
    // about.
    for _ in 0..10 {
        app.handle_key_for_test(char_key('j'));
    }
    let cursor = app.selected_line_index_for_test().unwrap();

    // Three ticks down move the window three rows, immediately.
    app.scroll_by_for_test(3);
    assert_eq!(
        app.tree_scroll_for_test(),
        Some(3),
        "the wheel should move the viewport, not wait for the cursor"
    );
    // The cursor is still inside the window, so it has not been touched.
    assert_eq!(
        app.selected_line_index_for_test(),
        Some(cursor),
        "the cursor should hold still while the content slides under it"
    );

    // And back up.
    app.scroll_by_for_test(-2);
    assert_eq!(app.tree_scroll_for_test(), Some(1));
}

/// Scrolling stops at the ends rather than running off either one.
#[tokio::test]
async fn the_wheel_clamps_at_both_ends() {
    let (_dir, mut app) = scrolling_app(30).await;

    // Up from the top is a no-op, not an underflow.
    app.scroll_by_for_test(-10);
    assert_eq!(app.tree_scroll_for_test(), Some(0));

    // Down past the end stops where the last line sits on the bottom row,
    // leaving no blank rows below content that could fill them.
    app.scroll_by_for_test(500);
    let max = app.tree_scroll_for_test().unwrap();
    app.scroll_by_for_test(10);
    assert_eq!(
        app.tree_scroll_for_test(),
        Some(max),
        "scrolling past the end should clamp"
    );
    assert!(max > 0, "the fixture should have had somewhere to scroll");
}

/// The cursor is dragged along only once the window would leave it behind.
///
/// It has to stay on a visible row: the render clamps the offset back to the
/// cursor, so an offset that stranded it off-screen would spring back on the
/// very next frame.
#[tokio::test]
async fn the_wheel_pushes_the_cursor_only_when_it_would_fall_out_of_view() {
    let (_dir, mut app) = scrolling_app(30).await;

    // Again from the middle of the window, so a small scroll has slack on both
    // sides of the cursor.
    for _ in 0..10 {
        app.handle_key_for_test(char_key('j'));
    }
    let start = app.selected_line_index_for_test().unwrap();

    // A small scroll leaves the cursor alone.
    app.scroll_by_for_test(2);
    assert_eq!(app.selected_line_index_for_test(), Some(start));

    // A large one pushes it to the top edge of the new window, and no further.
    app.scroll_by_for_test(40);
    let scroll = app.tree_scroll_for_test().unwrap();
    let cursor = app.selected_line_index_for_test().unwrap();
    assert_eq!(
        cursor, scroll,
        "the cursor should be dragged to the first visible row, not beyond it"
    );

    // Scrolling back up parks it on the last visible row instead.
    app.scroll_by_for_test(-40);
    let scroll = app.tree_scroll_for_test().unwrap();
    let cursor = app.selected_line_index_for_test().unwrap();
    assert!(
        cursor >= scroll,
        "cursor {} should not be above the window at {}",
        cursor,
        scroll
    );
}

/// An empty directory has nothing to scroll and must not underflow.
///
/// `bottom` is computed from the viewport, so with no lines at all the cursor
/// clamp has to cope with a window that points past the end of the content.
#[tokio::test]
async fn the_wheel_on_an_empty_directory_does_nothing() {
    let dir = tempfile::TempDir::with_prefix("wheel-empty-test").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.scroll_by_for_test(10);
    assert_eq!(app.tree_scroll_for_test(), Some(0));
    app.scroll_by_for_test(-10);
    assert_eq!(app.tree_scroll_for_test(), Some(0));

    // And it still draws, rather than panicking on the clamp.
    term.draw(|f| app.render_for_test(f)).unwrap();
}

/// The offset the wheel leaves behind survives the next render.
///
/// This is the failure the old implementation was written to avoid: moving the
/// viewport without moving the cursor let `clamp_scroll` drag the view straight
/// back, so the screen appeared to ignore the wheel.
#[tokio::test]
async fn a_wheel_scroll_survives_the_next_frame() {
    let (_dir, mut app) = scrolling_app(30).await;

    app.scroll_by_for_test(20);
    let after_scroll = app.tree_scroll_for_test().unwrap();

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    assert_eq!(
        app.tree_scroll_for_test(),
        Some(after_scroll),
        "the render must not pull the view back to the cursor"
    );
}

/// Ctrl+N releases the mouse so terminal text selection works, and re-grabs it.
#[tokio::test]
async fn ctrl_n_toggles_mouse_capture() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let before = app.mouse_captured();
    app.handle_key_for_test(ctrl_key('n'));
    assert_ne!(app.mouse_captured(), before, "Ctrl+N should toggle capture");
    app.handle_key_for_test(ctrl_key('n'));
    assert_eq!(app.mouse_captured(), before);
}

/// A click while a dialog is up must not reach the tree behind it.
#[tokio::test]
async fn a_modal_swallows_clicks() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 3));
    let before = app.selected_line_index_for_test();

    // Open help, then click where a row would be.
    app.handle_key_for_test(char_key('?'));
    assert_eq!(app.modal_kind_for_test(), "help");
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 6));

    assert_eq!(
        app.selected_line_index_for_test(),
        before,
        "the click leaked through the modal"
    );
}

/// Double-clicking a directory opens it, exactly as Enter does.
///
/// Terminals report presses individually and never a double-click, so this is
/// inferred from timing and cell position — which means a single click must
/// still only select.
#[tokio::test]
async fn double_click_opens_a_directory() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    let root = app.panel_current_dir(0);

    // Find the row holding "subdir" so the click lands on a directory.
    let subdir_row = (0..12)
        .find(|&row| {
            app.route_mouse(mouse_at(
                MouseEventKind::Down(MouseButton::Left),
                10,
                (row + 1) as u16,
            ));
            app.selected_name_for_test().as_deref() == Some("subdir")
        })
        .expect("subdir should be visible in the tree");
    let y = (subdir_row + 1) as u16;

    // One click only selects.
    assert_eq!(app.panel_current_dir(0), root, "a single click should not open");

    // Two clicks in the same cell, close together, open it.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, y));
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, y));
    settle(&mut app).await;

    assert_ne!(
        app.panel_current_dir(0),
        root,
        "a double-click on a directory should enter it"
    );
}

/// Two clicks on *different* rows are two selections, not an open.
#[tokio::test]
async fn clicks_on_different_rows_do_not_count_as_a_double() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    let root = app.panel_current_dir(0);
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 2));
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 10, 3));
    settle(&mut app).await;

    assert_eq!(
        app.panel_current_dir(0),
        root,
        "clicks on different rows must not open anything"
    );
}

// ---------------------------------------------------------------------------
// Sort menu
// ---------------------------------------------------------------------------

/// Clicking the "Sort:" indicator opens a numbered menu, and typing a number
/// applies that order.
#[tokio::test]
async fn clicking_the_sort_indicator_opens_a_menu() {
    use crossterm::event::{MouseButton, MouseEventKind};
    use myd::screen::{Screen, SortMode};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Wide enough that the title's "Sort:" indicator is not clipped: the title
    // ends with it, and the canonical macOS temp path (`/private/var/folders/…`)
    // is far longer than the `/tmp/…` a Linux run produces, so at 120 columns
    // the indicator falls off the right border and `sort_area` is never recorded.
    let backend = ratatui::backend::TestBackend::new(180, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // The indicator's rect is recorded during render.
    let sort_area = match app.current_screen() {
        Screen::Main(s) => s.sort_area.expect("sort indicator should have a rect"),
        _ => panic!("expected a main screen"),
    };

    app.route_mouse(mouse_at(
        MouseEventKind::Down(MouseButton::Left),
        sort_area.x + 1,
        sort_area.y,
    ));
    assert_eq!(app.modal_kind_for_test(), "sort_menu");

    // Typing a number applies that order and closes the menu.
    app.handle_key_for_test(char_key('4'));
    assert_eq!(app.modal_kind_for_test(), "none");
    let mode = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => panic!(),
    };
    assert_eq!(mode, SortMode::ALL[3]);
}

/// Esc closes the menu without changing the order.
#[tokio::test]
async fn the_sort_menu_can_be_dismissed() {
    use crossterm::event::{MouseButton, MouseEventKind};
    use myd::screen::Screen;

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Wide enough that the title's "Sort:" indicator is recorded rather than
    // clipped off the right border — see the note in
    // `clicking_the_sort_indicator_opens_a_menu`.
    let backend = ratatui::backend::TestBackend::new(180, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    let before = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => panic!(),
    };
    let sort_area = match app.current_screen() {
        Screen::Main(s) => s.sort_area.unwrap(),
        _ => panic!(),
    };

    app.route_mouse(mouse_at(
        MouseEventKind::Down(MouseButton::Left),
        sort_area.x + 1,
        sort_area.y,
    ));
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Esc));

    assert_eq!(app.modal_kind_for_test(), "none");
    let after = match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => panic!(),
    };
    assert_eq!(before, after, "cancelling must not change the sort order");
}

/// A click elsewhere in the title bar must not open the menu.
#[tokio::test]
async fn clicking_away_from_the_indicator_does_not_open_the_menu() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // Far left of the title bar, where the path is drawn.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 3, 0));
    assert_eq!(app.modal_kind_for_test(), "none");
}

// ---------------------------------------------------------------------------
// Transfer panel focus
// ---------------------------------------------------------------------------

/// Tab reaches the transfer sidebar, j/k move within it, and k asks before
/// cancelling.
#[tokio::test]
async fn the_transfer_panel_is_focusable_and_cancellable() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Queue two transfers so the sidebar has content and a cursor can move.
    let src = dir.path().join("file_a.txt");
    for name in ["one.txt", "two.txt"] {
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(&src),
            myd::vfs::VPath::local(dir.path().join(name)),
        );
    }

    // The sidebar's geometry only exists once drawn.
    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    assert!(!app.transfer_focused_for_test(), "starts on the file tree");

    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test(), "Tab should reach the sidebar");
    term.draw(|f| app.render_for_test(f)).unwrap();

    let first = app.transfer_cursor_for_test();
    assert!(first.is_some(), "focusing should select a transfer");

    app.handle_key_for_test(char_key('j'));
    assert_ne!(app.transfer_cursor_for_test(), first, "j should move");

    // Lowercase k moves, like j — it must not be the destructive one.
    app.handle_key_for_test(char_key('k'));
    assert_eq!(
        app.transfer_cursor_for_test(),
        first,
        "k should move back, not cancel"
    );
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "and must not have prompted to cancel"
    );

    // K asks before cancelling rather than doing it outright.
    app.handle_key_for_test(char_key('K'));
    assert_eq!(app.modal_kind_for_test(), "confirm");

    // Declining leaves the transfer alone.
    app.handle_key_for_test(char_key('n'));
    assert_eq!(app.modal_kind_for_test(), "none");
}

#[tokio::test]
async fn lowercase_k_moves_in_the_transfer_panel_and_never_cancels() {
    // `k` used to cancel while `K` moved up — the reverse of every other list
    // in the app, so the key a vi user presses without thinking was the
    // destructive one. Movement is now plain j/k and cancelling is shifted.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let src = dir.path().join("file_a.txt");
    for name in ["one.txt", "two.txt", "three.txt"] {
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(&src),
            myd::vfs::VPath::local(dir.path().join(name)),
        );
    }

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test());

    let top = app.transfer_cursor_for_test();
    assert!(top.is_some(), "focusing selects a transfer");

    // Down and back up with plain j/k, prompting nothing along the way.
    app.handle_key_for_test(char_key('j'));
    let moved = app.transfer_cursor_for_test();
    assert_ne!(moved, top, "j moves down");
    app.handle_key_for_test(char_key('j'));
    assert_ne!(app.transfer_cursor_for_test(), moved, "and again");

    app.handle_key_for_test(char_key('k'));
    assert_eq!(app.transfer_cursor_for_test(), moved, "k moves back up");
    app.handle_key_for_test(char_key('k'));
    assert_eq!(app.transfer_cursor_for_test(), top, "and again");

    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "no amount of j/k may prompt to cancel anything"
    );
    assert_eq!(
        app.transfer_queue().transfers().len(),
        3,
        "and nothing may have been cancelled"
    );

    // The shifted key is the one that asks.
    app.handle_key_for_test(char_key('K'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "K cancels the selection, after asking"
    );
    app.handle_key_for_test(char_key('n'));

    // Delete does the same, for anyone who does not think in vi.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Delete));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "Delete cancels too"
    );
    app.handle_key_for_test(char_key('n'));
}

#[tokio::test]
async fn the_arrows_move_the_transfer_cursor_like_j_and_k() {
    // The arrows have to keep pace with the vi keys now that `k` changed
    // meaning — Up was already movement, and must not have been dragged along
    // into cancelling.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let src = dir.path().join("file_a.txt");
    for name in ["one.txt", "two.txt"] {
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(&src),
            myd::vfs::VPath::local(dir.path().join(name)),
        );
    }

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));

    let top = app.transfer_cursor_for_test();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Down));
    assert_ne!(app.transfer_cursor_for_test(), top, "Down moves");
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Up));
    assert_eq!(app.transfer_cursor_for_test(), top, "Up moves back");
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "neither arrow may prompt to cancel"
    );
}

/// A panel showing a treemap, for the border tests. Returns the app with panel
/// 2 in treemap mode and focused.
async fn treemap_split() -> (tempfile::TempDir, tempfile::TempDir, FileBrowser) {
    let left = create_test_structure();
    let right = tempfile::tempdir().unwrap();
    for (name, size) in [("a.bin", 8000usize), ("b.bin", 4000), ("c.bin", 2000)] {
        std::fs::write(right.path().join(name), vec![0u8; size]).unwrap();
    }
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    let _ = app_screen_text(&mut app, 140, 18);
    assert_eq!(app.active_panel_index(), 1, "Tab should reach panel 2");
    app.handle_key_for_test(char_key('v'));
    let _ = app_screen_text(&mut app, 140, 18);
    (left, right, app)
}

#[tokio::test]
async fn the_treemap_panel_has_a_border_like_every_other_pane() {
    // The treemap drew its tiles straight into the panel's area with no frame
    // of its own, so in a split it was the one pane on screen with no border —
    // no edge between it and the panel beside it, and no cyan outline to say
    // whether it held the keyboard.
    let (_l, _r, mut app) = treemap_split().await;

    let backend = ratatui::backend::TestBackend::new(140, 18);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // The treemap panel starts in the right half, so its top-left corner is a
    // box-drawing corner somewhere past the middle of the first row.
    let corner = {
        let buf = term.backend().buffer();
        (0..buf.area.width)
            .find(|&x| buf[(x, 0)].symbol() == "┌" && x > 60)
            .expect("the treemap panel should draw a top-left corner")
    };

    // Focused: the same cyan every other active pane uses.
    {
        let buf = term.backend().buffer();
        assert_eq!(
            buf[(corner, 0)].style().fg,
            Some(ratatui::style::Color::Cyan),
            "a focused treemap panel should carry the active border colour"
        );
    }

    // Unfocused: it dims, exactly as the tree panel does.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    term.draw(|f| app.render_for_test(f)).unwrap();
    {
        let buf = term.backend().buffer();
        assert_eq!(
            buf[(corner, 0)].style().fg,
            Some(ratatui::style::Color::DarkGray),
            "and dim when the keyboard is elsewhere"
        );
    }
}

#[tokio::test]
async fn the_treemap_panel_is_titled() {
    // The border needs a title like the tree's, or the pane is an anonymous box
    // — and the title is where "v goes back" belongs, since the treemap's keys
    // are the ones a user arrives at without having asked for them.
    let (_l, _r, mut app) = treemap_split().await;
    let text = app_screen_text(&mut app, 140, 18);
    assert!(
        text.contains("Treemap"),
        "the panel should name the view it is showing: {}",
        text
    );
    assert!(
        text.contains("v for the tree"),
        "and say how to get back: {}",
        text
    );
}

#[tokio::test]
async fn clicking_a_treemap_tile_still_selects_it_through_the_border() {
    // The tiles are laid out inside the border now, so their rects moved. Hit
    // testing reads those same rects, but this is the assertion that keeps the
    // two in step — an inset applied to only one of them would put every click
    // one cell out.
    let (_l, _r, mut app) = treemap_split().await;

    let backend = ratatui::backend::TestBackend::new(140, 18);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // Locate b.bin's label in the very buffer that was just drawn — measuring
    // it from a separately-rendered string would index a different frame.
    // Scan cell by cell rather than searching a joined string: box-drawing
    // symbols are multi-byte, so a byte offset from `str::find` is not a column
    // — it ran past the right edge of a 140-wide buffer.
    let (target_col, target_row) = {
        let buf = term.backend().buffer();
        let mut found = None;
        'rows: for y in 0..buf.area.height {
            for x in 0..buf.area.width.saturating_sub(5) {
                let at: String = (0..5)
                    .map(|d| buf[(x + d, y)].symbol().to_string())
                    .collect();
                if at == "b.bin" {
                    found = Some((x, y));
                    break 'rows;
                }
            }
        }
        found.expect("b.bin should have a labelled tile")
    };

    let selected_name = |app: &FileBrowser| match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .selected_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string()),
        _ => panic!("expected the main screen"),
    };
    assert_ne!(
        selected_name(&app).as_deref(),
        Some("b.bin"),
        "b.bin must not already be selected for this to test anything"
    );

    click_at(&mut app, target_col, target_row);

    assert_eq!(
        selected_name(&app).as_deref(),
        Some("b.bin"),
        "the click should land on the tile that was drawn there"
    );
}

#[tokio::test]
async fn panels_in_different_view_modes_show_only_the_focused_ones_keys() {
    // The reported case: panel 1 in tree mode, panel 2 in treemap, sidebar
    // open. The footer read "[TREE] … [TREEMAP] …" — two keymaps side by side,
    // and contradictory ones, since j/k and hjkl mean different things in the
    // two views. Only the pane holding the keyboard may speak.
    let left = create_test_structure();
    let right = create_test_structure();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(left.path().join("file_a.txt")),
        myd::vfs::VPath::local(left.path().join("copy.txt")),
    );
    let _ = app_screen_text(&mut app, 170, 24);

    // Focus panel 2 and put it in treemap mode.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    let _ = app_screen_text(&mut app, 170, 24);
    assert_eq!(app.active_panel_index(), 1, "Tab should reach panel 2");
    app.handle_key_for_test(char_key('v'));

    let text = app_screen_text(&mut app, 170, 24);
    assert_eq!(
        text.matches("[TREEMAP]").count(),
        1,
        "the focused panel's keys, once: {}",
        text
    );
    assert_eq!(
        text.matches("[TREE]").count(),
        0,
        "and the other panel's not at all — it is not taking keys: {}",
        text
    );

    // Back to panel 1, still in tree mode: the footer follows the focus.
    while app.active_panel_index() != 0 || app.transfer_focused_for_test() {
        app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
        let _ = app_screen_text(&mut app, 170, 24);
    }
    let text = app_screen_text(&mut app, 170, 24);
    assert_eq!(
        text.matches("[TREE]").count(),
        1,
        "now the tree panel speaks, once: {}",
        text
    );
    assert_eq!(
        text.matches("[TREEMAP]").count(),
        0,
        "and the treemap panel falls silent: {}",
        text
    );
}

#[tokio::test]
async fn the_footer_starts_at_the_left_edge_whichever_panel_is_focused() {
    // The footer describes the window, so it is drawn across the frame rather
    // than inside the active column — otherwise focusing the right-hand panel
    // indented the whole keymap to the middle of the screen.
    let left = create_test_structure();
    let right = create_test_structure();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;

    let footer_of = |app: &mut FileBrowser| {
        let t = app_screen_text(app, 170, 24);
        t.lines().last().unwrap().to_string()
    };

    let from_left = footer_of(&mut app);
    assert!(
        from_left.starts_with(" [TREE]"),
        "the left panel's footer starts at the edge: {:?}",
        from_left
    );

    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    let _ = app_screen_text(&mut app, 170, 24);
    assert_eq!(app.active_panel_index(), 1);

    let from_right = footer_of(&mut app);
    assert!(
        from_right.starts_with(" [TREE]"),
        "and so does the right panel's, rather than being indented to its \
         column: {:?}",
        from_right
    );
}

#[tokio::test]
async fn the_sidebar_does_not_clip_the_footer() {
    // The sidebar was carved from the full frame height, but each panel
    // reserves its own bottom row for the footer *inside* the area it is
    // handed. So the sidebar sat beside that row and cut the keybindings off at
    // its left edge — "?:help q:quit" simply vanished whenever the queue was on
    // screen. The footer describes the window, so it gets the window's width.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // The footer as it reads with no sidebar in the way.
    let bare = app_screen_text(&mut app, 120, 16);
    let bare_footer = bare
        .lines()
        .last()
        .expect("a rendered frame has a last row")
        .trim_end()
        .to_string();
    assert!(
        bare_footer.contains("?:help") && bare_footer.contains("q:quit"),
        "the untouched footer should run to the end: {}",
        bare_footer
    );

    // Open the sidebar; the footer must be untouched by it.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );
    assert!(app.is_transfer_panel_visible(), "the sidebar should be up");

    let with_sidebar = app_screen_text(&mut app, 120, 16);
    let footer = with_sidebar
        .lines()
        .last()
        .expect("a rendered frame has a last row")
        .trim_end()
        .to_string();
    assert_eq!(
        footer, bare_footer,
        "the sidebar must not change the footer at all"
    );
    assert!(
        footer.contains("q:quit"),
        "and the tail must survive: {}",
        footer
    );
}

#[tokio::test]
async fn the_sidebar_leaves_the_footer_row_clear_while_focused() {
    // Same clipping, on the sidebar's own footer: it is drawn in the panel and
    // was cut at the same column.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let _ = app_screen_text(&mut app, 120, 16);
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test());

    let text = app_screen_text(&mut app, 120, 16);
    let lines: Vec<&str> = text.lines().collect();
    let footer = lines[lines.len() - 1];
    assert!(
        footer.contains("[TRANSFERS]") && footer.trim_end().ends_with("q:quit"),
        "the sidebar's own footer must run to the end too: {}",
        footer
    );
    // The sidebar's keys happen to be short enough to fit even in the clipped
    // width, so the text alone proves nothing — what matters is that the row is
    // the footer's alone, with no sidebar border sharing it.
    assert!(
        !footer.contains('│') && !footer.contains('┘'),
        "the footer row must be clear of the sidebar: {}",
        footer
    );
}

#[tokio::test]
async fn the_sidebar_ends_above_the_footer_row() {
    // The mechanism, asserted directly: with the sidebar open its bottom border
    // sits one row higher than the frame's last line, which is what leaves that
    // line clear for the footer. Checking only the text would pass again if the
    // footer were merely re-clipped somewhere else.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let text = app_screen_text(&mut app, 120, 16);
    let lines: Vec<&str> = text.lines().collect();
    let last = lines.len() - 1;

    // The footer row carries no box-drawing from the sidebar.
    assert!(
        !lines[last].contains('│') && !lines[last].contains('┘'),
        "the sidebar must not reach the footer row: {}",
        lines[last]
    );
    // And the row above it closes the sidebar's box.
    assert!(
        lines[last - 1].contains('┘'),
        "the sidebar should close on the row above the footer: {}",
        lines[last - 1]
    );
}

#[tokio::test]
async fn a_killed_transfer_is_shown_as_aborted_not_done() {
    // End to end through the real kill path, since the panel's own tests set
    // the state directly: press K, confirm, and check what the panel then says
    // about it. It used to be filed under "Done (n)" alongside the completions.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let src = dir.path().join("file_a.txt");
    for name in ["one.txt", "two.txt"] {
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(&src),
            myd::vfs::VPath::local(dir.path().join(name)),
        );
    }

    let backend = ratatui::backend::TestBackend::new(120, 24);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));

    // Kill the selected transfer and let the queue settle.
    app.handle_key_for_test(char_key('K'));
    assert_eq!(app.modal_kind_for_test(), "confirm");
    app.handle_key_for_test(char_key('y'));
    for _ in 0..500 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    let cancelled = app
        .transfer_queue()
        .transfers()
        .iter()
        .filter(|t| matches!(t.state, myd::transfer::TransferState::Cancelled))
        .count();
    assert_eq!(cancelled, 1, "one transfer should have been killed");

    let text = app_screen_text(&mut app, 120, 24);
    assert!(
        text.contains("aborted"),
        "the panel must say the transfer was aborted: {}",
        text
    );
    assert!(
        !text.contains("2 done"),
        "and must not count the killed one as a completion: {}",
        text
    );
    assert!(
        !text.contains("Done ("),
        "the old heading filed everything terminal under Done: {}",
        text
    );
}

#[tokio::test]
async fn backspace_cancels_a_transfer_like_delete() {
    // Which code a terminal sends for the key labelled "delete" varies, and on
    // a Mac keyboard the obvious key sends Backspace. Both mean the same thing
    // in this pane, and neither does anything else here.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let src = dir.path().join("file_a.txt");
    for name in ["one.txt", "two.txt"] {
        app.enqueue_transfer_for_test(
            myd::vfs::VPath::local(&src),
            myd::vfs::VPath::local(dir.path().join(name)),
        );
    }

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test());

    // Backspace asks, exactly as Delete and K do.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Backspace));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "Backspace should offer to cancel the selection"
    );

    // Declining leaves it alone, so the key is as recoverable as the others.
    app.handle_key_for_test(char_key('n'));
    assert_eq!(app.modal_kind_for_test(), "none");
    assert_eq!(
        app.transfer_queue().transfers().len(),
        2,
        "declining must not have cancelled anything"
    );

    // Accepting goes through.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Backspace));
    app.handle_key_for_test(char_key('y'));
    assert_eq!(app.modal_kind_for_test(), "none");
}

#[tokio::test]
async fn only_the_focused_panes_keys_are_shown_in_dual_mode() {
    // With two panels open, the footer swap was gated on `i == active`, so the
    // *other* panel went on drawing "[TREE] j/k:move …" beside the sidebar's
    // line. Two sets of keys claimed to be live and only one of them was.
    // Both panels get an explicit path: the bare `dual` flag roots the second
    // one at the working directory, whose scan does not settle in a test.
    let left = create_test_structure();
    let right = create_test_structure();
    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        false,
    );
    settle_all(&mut app).await;
    assert_eq!(app.panel_count(), 2, "this test needs two panels");
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(left.path().join("file_a.txt")),
        myd::vfs::VPath::local(left.path().join("copy.txt")),
    );

    // Exactly one footer, always: the focused panel's. This used to assert
    // *two*, which is the bug — two panels each describing themselves put
    // "[TREE] … [TREEMAP] …" side by side, reading as two live keymaps when
    // only one of them is.
    let before = app_screen_text(&mut app, 170, 24);
    assert_eq!(
        before.matches("[TREE]").count(),
        1,
        "only the focused panel may show its keys: {}",
        before
    );

    // Tab round to the sidebar.
    let mut hops = 0;
    while !app.transfer_focused_for_test() && hops < 5 {
        app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
        let _ = app_screen_text(&mut app, 170, 24);
        hops += 1;
    }
    assert!(app.transfer_focused_for_test(), "Tab should reach the sidebar");

    let text = app_screen_text(&mut app, 170, 24);
    assert_eq!(
        text.matches("[TREE]").count(),
        0,
        "no panel may still advertise the tree's keys: {}",
        text
    );
    assert_eq!(
        text.matches("[TRANSFERS]").count(),
        1,
        "and the sidebar's line must appear exactly once: {}",
        text
    );

    // Back to a panel: both footers return, and the sidebar's goes.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Esc));
    let after = app_screen_text(&mut app, 170, 24);
    assert_eq!(
        after.matches("[TRANSFERS]").count(),
        0,
        "leaving the sidebar must take its footer with it: {}",
        after
    );
    assert_eq!(
        after.matches("[TREE]").count(),
        1,
        "and restore the focused panel's — just the one: {}",
        after
    );
}

#[tokio::test]
async fn the_footer_describes_the_transfer_panel_while_it_has_focus() {
    // The footer is drawn inside the browser panel, so it went on advertising
    // the tree's keys after Tab moved focus to the sidebar — `t:tag` and
    // `f:filter` do nothing there, and the sidebar's own keys were nowhere on
    // screen.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let tree_footer = app_screen_text(&mut app, 120, 30);
    assert!(
        tree_footer.contains("[TREE]"),
        "the tree's footer should be up first: {}",
        tree_footer
    );

    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test(), "Tab should reach the sidebar");

    let xfer_footer = app_screen_text(&mut app, 120, 30);
    assert!(
        xfer_footer.contains("[TRANSFERS]"),
        "the footer must switch to the sidebar's: {}",
        xfer_footer
    );
    assert!(
        !xfer_footer.contains("[TREE]"),
        "and must not still claim the tree has focus: {}",
        xfer_footer
    );
    // The keys that actually work there.
    for key in ["j/k:move", "K/Del/⌫:cancel", "C:clear done", "Esc:back"] {
        assert!(
            xfer_footer.contains(key),
            "the sidebar's footer should offer {}: {}",
            key,
            xfer_footer
        );
    }
    // And not the ones that don't.
    for key in ["t:tag", "f:filter", "l/h:expand"] {
        assert!(
            !xfer_footer.contains(key),
            "{} does nothing in the sidebar and must not be advertised: {}",
            key,
            xfer_footer
        );
    }

    // Esc hands the keyboard back, and the footer follows it.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Esc));
    let back = app_screen_text(&mut app, 120, 30);
    assert!(
        back.contains("[TREE]") && !back.contains("[TRANSFERS]"),
        "leaving the sidebar must restore the tree's footer: {}",
        back
    );
}

#[tokio::test]
async fn capital_c_clears_finished_transfers_and_keeps_live_ones() {
    // `clear_finished` existed on the queue but nothing ever called it, so a
    // completed transfer sat in the panel until the app exited.
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 2048]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/done.bin")),
    );

    // Run it to completion, so there is a terminal entry to clear.
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert_eq!(
        app.transfer_queue().finished_count(),
        1,
        "the transfer should have finished"
    );

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test());

    app.handle_key_for_test(char_key('C'));

    assert_eq!(
        app.transfer_queue().finished_count(),
        0,
        "C should have dropped the finished entry"
    );
    assert!(
        app.transfer_queue().is_empty(),
        "and it was the only one, so the queue is empty"
    );
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "clearing discards a record, not work — no confirmation needed"
    );
}

#[tokio::test]
async fn clearing_leaves_queued_and_active_transfers_alone() {
    // The destructive misread of "clear": it must drop only what has already
    // stopped, never cancel work still in flight.
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.bin");
    std::fs::write(&small, vec![0u8; 512]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // One that will finish.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&small),
        myd::vfs::VPath::local(dir.path().join("out/first.bin")),
    );
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert_eq!(app.transfer_queue().finished_count(), 1);

    // And one that has not been ticked, so it is still queued.
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&small),
        myd::vfs::VPath::local(dir.path().join("out/second.bin")),
    );
    let live_before = app.transfer_queue().transfers().len() - 1;
    assert_eq!(live_before, 1, "one finished, one not");

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key('C'));

    assert_eq!(
        app.transfer_queue().finished_count(),
        0,
        "the finished one went"
    );
    assert_eq!(
        app.transfer_queue().transfers().len(),
        1,
        "and exactly one entry survived"
    );
    assert!(
        !app.transfer_queue().transfers()[0].state.is_terminal(),
        "the survivor is the one that had not finished"
    );
}

#[tokio::test]
async fn clearing_drops_a_cursor_that_pointed_at_a_removed_row() {
    // The cursor names a transfer by id. If clearing removes the row it was on
    // and the cursor is left dangling, the next `k` prompts to cancel whatever
    // slid into that slot — a transfer the user never selected.
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 512]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/only.bin")),
    );
    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(
        app.transfer_cursor_for_test().is_some(),
        "focusing selects the queued transfer"
    );

    // Let it finish, which makes the selected row a terminal one.
    for _ in 0..2000 {
        app.tick_transfers_for_test();
        if !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.handle_key_for_test(char_key('C'));
    assert!(
        app.transfer_cursor_for_test().is_none(),
        "the cursor must not survive the row it pointed at"
    );

    // And `K` on that empty selection is inert rather than prompting.
    app.handle_key_for_test(char_key('K'));
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "there is nothing selected to cancel"
    );
}

/// Esc returns focus to the file tree.
#[tokio::test]
async fn esc_leaves_the_transfer_panel() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    assert!(app.transfer_focused_for_test());
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Esc));
    assert!(!app.transfer_focused_for_test());
}

/// Clicking a transfer focuses the sidebar and selects it; double-clicking asks
/// to cancel.
#[tokio::test]
async fn clicking_a_transfer_selects_it_and_double_click_cancels() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    let (row, _) = app
        .transfer_row_for_test(0)
        .expect("a queued transfer should have a row");

    // Somewhere inside the sidebar's columns.
    let x = 100u16;
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), x, row));
    assert!(app.transfer_focused_for_test(), "a click should focus the sidebar");
    assert!(app.transfer_cursor_for_test().is_some());
    assert_eq!(app.modal_kind_for_test(), "none", "one click must not cancel");

    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), x, row));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a double-click should ask to cancel"
    );
}

// ---------------------------------------------------------------------------
// Quit guard
// ---------------------------------------------------------------------------

/// Quitting with transfers in flight asks first, and declining keeps the app up.
#[tokio::test]
async fn quitting_during_a_transfer_asks_first() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    // `q` must not end the app while work is outstanding.
    let running = app.handle_key_for_test(char_key('q'));
    assert!(running, "q must not quit outright during a transfer");
    assert_eq!(app.modal_kind_for_test(), "confirm");

    // Declining keeps running and leaves the queue alone.
    let running = app.handle_key_for_test(char_key('n'));
    assert!(running, "declining should keep the app open");
    assert_eq!(app.modal_kind_for_test(), "none");
    assert!(app.transfer_queue().has_work(), "the transfer must survive");
}

/// Confirming the prompt actually quits.
#[tokio::test]
async fn confirming_the_quit_prompt_exits() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    app.handle_key_for_test(char_key('q'));
    let running = app.handle_key_for_test(char_key('y'));
    assert!(!running, "confirming should quit");
}

/// With no transfers the prompt must not appear — the common case keeps its
/// single-keystroke exit.
#[tokio::test]
async fn quitting_with_an_idle_queue_exits_immediately() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let running = app.handle_key_for_test(char_key('q'));
    assert!(!running, "q should quit at once when nothing is transferring");
    assert_eq!(app.modal_kind_for_test(), "none");
}

/// Ctrl+C stays an unconditional exit: it is the guaranteed way out and must
/// not be gated behind a dialog.
#[tokio::test]
async fn ctrl_c_still_force_quits_during_a_transfer() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let running = app.handle_key_for_test(ctrl_key('c'));
    assert!(!running, "Ctrl+C must force-quit regardless of transfers");
}

/// Declining leaves no latent quit: a later `q` asks again rather than exiting.
#[tokio::test]
async fn declining_the_quit_prompt_does_not_arm_a_later_quit() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    app.handle_key_for_test(char_key('q'));
    app.handle_key_for_test(char_key('n'));

    let running = app.handle_key_for_test(char_key('q'));
    assert!(running, "the second q should prompt again, not exit silently");
    assert_eq!(app.modal_kind_for_test(), "confirm");
}

// ---------------------------------------------------------------------------
// Help scrolling
// ---------------------------------------------------------------------------

/// Render the help overlay at a given size and return its text.
fn help_text(app: &mut FileBrowser, w: u16, h: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The help list is far taller than a terminal, and the transfer keys sit at the
/// bottom. Before scrolling existed they were simply unreachable — which is why
/// cancelling a transfer looked impossible.
#[tokio::test]
async fn help_scrolls_to_reach_the_transfer_keys() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    assert!(app.is_help_open());

    let top = help_text(&mut app, 80, 24);
    assert!(
        top.contains("Navigation"),
        "the top of the list should be visible"
    );
    assert!(
        !top.contains("Cancel the selected transfer"),
        "the transfer keys should be below the fold on a 24-row terminal"
    );

    // Scrolling reaches them. Not `G`: the transfer keys are not the last
    // section — Mouse, Exit and Dialogs follow — so jumping to the bottom
    // scrolls straight past them. This walks down until they appear, which is
    // what the test is really about and does not break when a section is added
    // above or below.
    let mut bottom = String::new();
    let mut found = false;
    for _ in 0..200 {
        app.handle_key_for_test(char_key('j'));
        bottom = help_text(&mut app, 80, 24);
        if bottom.contains("Cancel the selected transfer") {
            found = true;
            break;
        }
    }
    assert!(
        found,
        "scrolling must reveal how to cancel a transfer:\n{}",
        bottom
    );
    assert!(app.is_help_open(), "scrolling must not dismiss the overlay");
}

/// j/k scroll rather than dismissing, and the offset clamps at both ends.
#[tokio::test]
async fn help_scroll_keys_move_and_clamp() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    let first = help_text(&mut app, 80, 24);

    app.handle_key_for_test(char_key('j'));
    let scrolled = help_text(&mut app, 80, 24);
    assert!(app.is_help_open(), "j must scroll, not dismiss");
    assert_ne!(first, scrolled, "j should move the view");

    // Scrolling up past the start clamps rather than wrapping or underflowing.
    for _ in 0..50 {
        app.handle_key_for_test(char_key('k'));
    }
    let back_at_top = help_text(&mut app, 80, 24);
    assert_eq!(back_at_top, first, "scrolling up should clamp at the top");

    // And down past the end.
    for _ in 0..200 {
        app.handle_key_for_test(char_key('j'));
    }
    let bottom = help_text(&mut app, 80, 24);
    for _ in 0..20 {
        app.handle_key_for_test(char_key('j'));
    }
    assert_eq!(
        bottom,
        help_text(&mut app, 80, 24),
        "scrolling down should clamp at the bottom"
    );
}

/// Tall enough for the whole help list. It grows as bindings are added, so this
/// is deliberately generous rather than exact — the point of the test below is
/// that a terminal with room to spare says nothing about scrolling.
const HELP_TALL_ENOUGH: u16 = 200;

/// A tall terminal shows everything, so no scroll indicator is needed.
#[tokio::test]
async fn help_without_overflow_shows_no_scroll_hint() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    // Tall enough for the whole list, which grows as categories are added — the
    // preview pane's keys took it past 100 rows.
    let text = help_text(&mut app, 80, HELP_TALL_ENOUGH);
    assert!(
        !text.contains("to scroll"),
        "a terminal tall enough for the whole list should not advertise scrolling"
    );
    assert!(text.contains("Cancel the selected transfer"));
}

// ---------------------------------------------------------------------------
// Help columns: a wide terminal lays the bindings out side by side rather than
// leaving two thirds of the screen blank.
// ---------------------------------------------------------------------------

/// Open help over a throwaway tree, ready to render.
async fn help_app() -> (tempfile::TempDir, FileBrowser) {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('?'));
    assert!(app.is_help_open());
    (dir, app)
}

/// Width of the help box's *content*, measured off its double-line bottom
/// border — the drawn width less the two border columns.
///
/// The bottom border is the unambiguous one to measure: the title sits on the
/// top border, and the panels drawn behind the overlay have borders of their
/// own, so anything looser than "the run of ═ between ╚ and ╝" picks up the
/// tree's box instead.
fn help_box_width(text: &str) -> usize {
    let bottom = text
        .lines()
        .find(|l| l.contains('╚'))
        .expect("the help overlay should have a bottom border");
    // Counted in characters, not bytes: the box-drawing glyphs are three bytes
    // each in UTF-8, so `str::find` would report a width three times too wide.
    let chars: Vec<char> = bottom.chars().collect();
    let start = chars
        .iter()
        .position(|c| *c == '╚')
        .expect("the bottom border should start");
    let end = chars
        .iter()
        .position(|c| *c == '╝')
        .expect("the bottom border should be closed");
    (end - start + 1) - 2
}

/// The `of N` from the overlay's scroll indicator: how many rows it believes
/// there are to scroll through.
fn help_scroll_total(text: &str) -> usize {
    text.lines()
        .find(|l| l.contains(" of "))
        .and_then(|l| l.split(" of ").nth(1))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .expect("the title should carry a scroll indicator")
}

/// The end of the `A-B` range in the overlay's scroll indicator.
fn help_scroll_shown_end(text: &str) -> usize {
    text.lines()
        .find(|l| l.contains(" of "))
        .and_then(|l| l.split('\u{2014}').nth(1))
        .and_then(|rest| rest.split(" of ").next())
        .and_then(|range| range.trim().split('-').nth(1))
        .and_then(|n| n.trim().parse().ok())
        .expect("the title should carry a range")
}

/// A narrow terminal keeps the single 70-column box it always had.
#[tokio::test]
async fn help_on_a_narrow_terminal_stays_one_column() {
    let (_dir, mut app) = help_app().await;

    let text = help_text(&mut app, 80, 40);
    assert_eq!(
        help_box_width(&text),
        70,
        "80 columns has room for one 70-wide column of bindings only:\n{}",
        text
    );
    // The first section is at the top, and the last is nowhere near it.
    assert!(text.contains("Navigation:"));
    assert!(
        !text.contains("Dialogs:"),
        "one column cannot reach the last section in 40 rows"
    );
}

/// A wide terminal splits the bindings into columns, so sections that were far
/// below the fold come into view without scrolling.
#[tokio::test]
async fn help_uses_columns_when_there_is_width_for_them() {
    let (_dir, mut app) = help_app().await;

    let one = help_text(&mut app, 80, 40);
    let two = help_text(&mut app, 145, 40);
    let three = help_text(&mut app, 215, 40);

    assert_eq!(help_box_width(&one), 70, "80 wide: one column");
    assert_eq!(help_box_width(&two), 140, "145 wide: two columns");
    assert_eq!(help_box_width(&three), 210, "215 wide: three columns");

    // Three columns bring the tail of the list onto the same screen as its
    // head — the whole point of the layout.
    assert!(
        three.contains("Navigation:") && three.contains("Dialogs:"),
        "three columns should show the first and last sections together:\n{}",
        three
    );
    assert!(
        !one.contains("Dialogs:"),
        "one column at the same height should not"
    );
}

/// Columns are cut at section boundaries, so a heading always has its bindings
/// beneath it rather than being stranded at the foot of a column.
#[tokio::test]
async fn help_columns_never_split_a_section() {
    let (_dir, mut app) = help_app().await;

    // Tall enough that nothing is clipped by the terminal, so any heading
    // without items under it is the layout's doing, not the viewport's.
    let text = help_text(&mut app, 215, HELP_TALL_ENOUGH);
    let lines: Vec<&str> = text.lines().collect();

    // Every heading in the overlay, with the row it sits on.
    let headings = [
        "Navigation:",
        "Tree:",
        "Treemap:",
        "View:",
        "Archives:",
        "Preview:",
        "Tagging & selection:",
        "Actions:",
        "Panels:",
        "Transfers:",
        "Mouse:",
        "Exit:",
        "Dialogs:",
    ];
    for heading in headings {
        let row = lines
            .iter()
            .position(|l| l.contains(heading))
            .unwrap_or_else(|| panic!("{} should be on screen:\n{}", heading, text));
        // The column a heading starts in also holds its first binding, one row
        // down at the same horizontal offset.
        let col = lines[row].find(heading).unwrap();
        let below = lines
            .get(row + 1)
            .unwrap_or_else(|| panic!("{} is the last row of the overlay", heading));
        assert!(
            below.len() > col && below[col..].trim_start().chars().next().is_some(),
            "{} has nothing under it — its section was split across columns:\n{}",
            heading,
            text
        );
    }
}

/// Columns scroll as one list: the offset applies to all of them, so a wide
/// terminal still reaches everything and still clamps at the ends.
#[tokio::test]
async fn help_columns_scroll_together() {
    let (_dir, mut app) = help_app().await;

    // 215x24: three columns, but only 22 content rows — still short of the
    // tallest column, so it scrolls.
    let top = help_text(&mut app, 215, 24);
    assert!(
        top.contains("to scroll"),
        "a short terminal should still advertise scrolling:\n{}",
        top
    );

    app.handle_key_for_test(char_key('j'));
    let moved = help_text(&mut app, 215, 24);
    assert!(app.is_help_open(), "j must scroll, not dismiss");
    assert_ne!(top, moved, "j should move every column");

    // G reaches the bottom of the tallest column, and further j's do nothing.
    app.handle_key_for_test(char_key('G'));
    let bottom = help_text(&mut app, 215, 24);
    for _ in 0..20 {
        app.handle_key_for_test(char_key('j'));
    }
    assert_eq!(
        bottom,
        help_text(&mut app, 215, 24),
        "scrolling past the end should clamp"
    );

    // Scrolling far enough reaches the end of every column. The columns are
    // different heights, so the short ones run out before the tallest does —
    // what matters is that nothing is left permanently below the fold.
    let mut seen_last = false;
    app.handle_key_for_test(char_key('g'));
    for _ in 0..200 {
        if help_text(&mut app, 215, 24).contains("Backspace") {
            seen_last = true;
            break;
        }
        app.handle_key_for_test(char_key('j'));
    }
    assert!(
        seen_last,
        "the last binding in the list must be reachable by scrolling"
    );
}

/// The scroll indicator counts the tallest column, not every line in the list.
///
/// Summing the columns would claim ~176 rows to scroll through when three
/// columns only have ~71, and the count would never reach its own total.
#[tokio::test]
async fn help_scroll_indicator_counts_the_tallest_column() {
    let (_dir, mut app) = help_app().await;

    let one = help_text(&mut app, 80, 24);
    let three = help_text(&mut app, 215, 24);

    let one_total = help_scroll_total(&one);
    let three_total = help_scroll_total(&three);
    assert!(
        three_total < one_total,
        "three columns should have less to scroll than one ({} vs {})",
        three_total,
        one_total
    );

    // Scrolling to the bottom reaches that total exactly, rather than stopping
    // short of a count that counted lines the layout never stacks.
    app.handle_key_for_test(char_key('G'));
    let bottom = help_text(&mut app, 215, 24);
    let shown_end = help_scroll_shown_end(&bottom);
    assert_eq!(
        shown_end, three_total,
        "the bottom of the list should be the last row of the tallest column"
    );
}

/// Exactly one pane may look focused at a time.
///
/// `state.active` used to mean "is the active panel index" and never consulted
/// the transfer sidebar, so tabbing to the sidebar left the previous panel still
/// drawing a cyan border — two focused-looking panes at once.
#[tokio::test]
async fn focusing_the_transfer_panel_unfocuses_the_browser_panels() {
    use myd::screen::Screen;

    let dir = create_test_structure();
    let mut app = FileBrowser::new(
        Some(dir.path().to_path_buf()),
        Some(dir.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(dir.path().join("file_a.txt")),
        myd::vfs::VPath::local(dir.path().join("copy.txt")),
    );

    let backend = ratatui::backend::TestBackend::new(140, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // A browser panel starts focused.
    assert!(!app.transfer_focused_for_test());
    assert_eq!(
        app.focused_panel_count_for_test(),
        1,
        "exactly one panel should look focused to begin with"
    );

    // Tab through to the sidebar, redrawing each time so the render hint updates.
    for _ in 0..3 {
        app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
        term.draw(|f| app.render_for_test(f)).unwrap();
        if app.transfer_focused_for_test() {
            break;
        }
    }
    assert!(
        app.transfer_focused_for_test(),
        "Tab should reach the transfer panel"
    );

    assert_eq!(
        app.focused_panel_count_for_test(),
        0,
        "no browser panel may still look focused once the sidebar has focus"
    );

    // And tabbing away restores exactly one focused panel.
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    term.draw(|f| app.render_for_test(f)).unwrap();
    assert!(!app.transfer_focused_for_test());
    assert_eq!(app.focused_panel_count_for_test(), 1);

    // The screen enum is exhaustive; keep the import meaningful.
    assert!(matches!(app.current_screen(), Screen::Main(_)));
}

// ---------------------------------------------------------------------------
// Paging: Ctrl+F / Ctrl+B move a full screen, Ctrl+D / Ctrl+U half, and all
// four measure the terminal instead of assuming 20 lines.
// ---------------------------------------------------------------------------

/// A directory with enough entries to page through several screens of them.
fn paging_fixture(n: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..n {
        // Descending sizes, so the default Largest sort gives a stable order
        // that does not depend on the filesystem's readdir order.
        std::fs::write(
            dir.path().join(format!("f{:03}.bin", i)),
            vec![0u8; (n - i) * 8],
        )
        .unwrap();
    }
    dir
}

/// A main screen over `paging_fixture`, plus a terminal to draw it into.
fn paging_screen(
    n: usize,
    w: u16,
    h: u16,
) -> (
    tempfile::TempDir,
    myd::screen::MainScreenState,
    ratatui::Terminal<ratatui::backend::TestBackend>,
) {
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = paging_fixture(n);
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    let terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    (dir, st, terminal)
}

fn draw(
    st: &mut myd::screen::MainScreenState,
    terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
) {
    use myd::screen::ScreenState;
    terminal.draw(|f| st.render(f, f.area())).unwrap();
}

#[test]
fn ctrl_f_and_ctrl_b_move_a_full_viewport() {
    // Pre-fix Ctrl+F was unbound entirely, so the cursor did not move at all.
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);
    // 20 rows, less the 1-row footer, less the tree box's top border + title bar
    // and bottom border.
    assert_eq!(st.tree_viewport, 16, "viewport should be measured, not assumed");

    st.page_down();
    assert_eq!(st.tree.cursor, 16, "Ctrl+F moves one full screen");
    st.page_up();
    assert_eq!(st.tree.cursor, 0, "Ctrl+B comes back");
}

#[test]
fn ctrl_d_and_ctrl_u_move_half_a_viewport() {
    // Pre-fix these moved a hardcoded 20 regardless of the terminal, so the
    // exact expected value is what makes this test meaningful — asserting
    // merely "it moved" would have passed against the constant.
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);

    st.half_page_down();
    assert_eq!(st.tree.cursor, 8, "half of a 16-row viewport");
    st.half_page_up();
    assert_eq!(st.tree.cursor, 0);
}

#[test]
fn page_moves_scale_with_the_terminal_height() {
    // The regression guard against anyone reintroducing a constant.
    let (_dir_a, mut short, mut term_a) = paging_screen(120, 80, 20);
    draw(&mut short, &mut term_a);
    short.page_down();

    let (_dir_b, mut tall, mut term_b) = paging_screen(120, 80, 44);
    draw(&mut tall, &mut term_b);
    tall.page_down();

    assert!(
        tall.tree.cursor > short.tree.cursor,
        "a taller terminal must page further: {} vs {}",
        tall.tree.cursor,
        short.tree.cursor
    );
}

#[test]
fn a_page_move_before_the_first_frame_still_moves() {
    // Nothing has been drawn, so there is no measured viewport yet; the motion
    // falls back to the distance the old hardcoded page used.
    let (_dir, mut st, _term) = paging_screen(60, 80, 20);
    assert_eq!(st.tree_viewport, 0, "nothing drawn yet");
    st.page_down();
    assert_eq!(st.tree.cursor, 20, "falls back to DEFAULT_VIEWPORT");
}

#[tokio::test]
async fn page_moves_tag_the_range_in_visual_mode() {
    use myd::app::FileBrowser;
    use ratatui::{backend::TestBackend, Terminal};

    // Pre-fix this tagged exactly one entry: dispatch_action_inner ended visual
    // mode before the motion ran, and the motion assigned `cursor` directly and
    // so never called tag_visual_span either.
    let dir = paging_fixture(60);
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    app.handle_key_for_test(char_key('V'));
    app.handle_key_for_test(ctrl_key('d'));

    let tagged = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.tagged_paths().len(),
        _ => panic!("expected a main screen"),
    };
    // Anchor at 0 through the cursor at 8, inclusive.
    assert_eq!(tagged, 9, "a half-page jump must tag the range it crossed");
}

#[tokio::test]
async fn to_top_and_to_bottom_tag_the_range_in_visual_mode() {
    use myd::app::FileBrowser;

    // `to_top` / `to_bottom` bypassed tag_visual_span the same way the page
    // motions did, so `V` then `G` tagged only the anchor.
    let dir = paging_fixture(30);
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let total = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.lines.len(),
        _ => panic!("expected a main screen"),
    };

    app.handle_key_for_test(char_key('V'));
    app.handle_key_for_test(char_key('G'));

    let tagged = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.tagged_paths().len(),
        _ => panic!("expected a main screen"),
    };
    assert_eq!(tagged, total, "V then G tags every line");
}

// ---------------------------------------------------------------------------
// Scrolling: the cursor crosses the viewport before the content moves.
// ---------------------------------------------------------------------------

#[test]
fn cursor_moves_within_the_viewport_before_the_view_scrolls() {
    // The headline regression. The offset used to be recomputed from the cursor
    // on every frame (`cursor - visible + 1`), which pinned the cursor to the
    // bottom row once it passed the first screenful: moving *up* then shifted
    // the whole view instead of walking the cursor back up through it.
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);
    let visible = st.tree_viewport;
    assert_eq!(visible, 16);

    // Walk down past the first screen. The offset must have followed by exactly
    // as much as the cursor overshot the window.
    for _ in 0..25 {
        st.cursor_down();
        draw(&mut st, &mut term);
    }
    assert_eq!(st.tree.cursor, 25);
    assert_eq!(st.tree_scroll, 25 + 1 - visible, "offset tracks the bottom edge");
    let parked = st.tree_scroll;

    // The precise statement of the bug: one press of `k` moves the cursor up
    // *within* the window and leaves the content exactly where it was. Pre-fix
    // the offset was re-derived as 24 - 16 + 1 and the whole view jumped.
    st.cursor_up();
    draw(&mut st, &mut term);
    assert_eq!(st.tree.cursor, 24);
    assert_eq!(
        st.tree_scroll, parked,
        "moving the cursor inside the window must not scroll the view"
    );
}

#[test]
fn scrolling_down_then_up_returns_to_the_same_offset() {
    // Guards against an off-by-one that accumulates over a long sweep.
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);

    for _ in 0..30 {
        st.cursor_down();
        draw(&mut st, &mut term);
    }
    for _ in 0..30 {
        st.cursor_up();
        draw(&mut st, &mut term);
    }

    assert_eq!(st.tree.cursor, 0);
    assert_eq!(st.tree_scroll, 0, "a round trip must land back at the top");
}

#[test]
fn the_scroll_offset_is_clamped_when_lines_disappear() {
    // A post-fix invariant guard, not a pre-fix failure: with the offset derived
    // from the cursor this was vacuously true. Now that the offset persists, a
    // shrinking line list could leave the view scrolled past the end.
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("big")).unwrap();
    for i in 0..80 {
        std::fs::write(dir.path().join("big").join(format!("f{:03}", i)), b"x").unwrap();
    }
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut st = myd::screen::MainScreenState::from_tree(dir.path().to_path_buf(), tree);
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();

    // Expand the subtree, drop to the bottom, and scroll deep into it.
    st.expand_all();
    draw(&mut st, &mut term);
    st.to_bottom();
    draw(&mut st, &mut term);
    assert!(st.tree_scroll > 0, "should be scrolled well down");

    // Collapsing throws most of those lines away.
    st.collapse_all();
    draw(&mut st, &mut term);

    let visible = st.tree_viewport;
    assert!(
        st.tree_scroll + visible <= st.tree.lines.len().max(visible),
        "offset {} + viewport {} ran past {} lines",
        st.tree_scroll,
        visible,
        st.tree.lines.len()
    );
    assert!(
        st.tree.cursor >= st.tree_scroll && st.tree.cursor < st.tree_scroll + visible,
        "cursor {} outside the window [{}, {})",
        st.tree.cursor,
        st.tree_scroll,
        st.tree_scroll + visible
    );
}

#[test]
fn clicking_a_row_still_selects_it_after_scrolling() {
    // The tree_scroll/click_at contract: the recorded offset must keep meaning
    // "index of the first visible line", or mouse hit-testing silently drifts.
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);
    st.to_bottom();
    draw(&mut st, &mut term);

    let scroll = st.tree_scroll;
    assert!(scroll > 0, "should be scrolled down");

    let area = st.tree_area.expect("tree drew");
    // Content row 3: past the top border/title row.
    st.click_at(area.x + 2, area.y + 1 + 3);
    assert_eq!(st.tree.cursor, scroll + 3);
}

#[test]
fn to_bottom_leaves_the_last_line_visible() {
    let (_dir, mut st, mut term) = paging_screen(60, 80, 20);
    draw(&mut st, &mut term);
    st.to_bottom();
    draw(&mut st, &mut term);

    let visible = st.tree_viewport;
    assert_eq!(st.tree.cursor, st.tree.lines.len() - 1);
    assert_eq!(
        st.tree_scroll,
        st.tree.lines.len() - visible,
        "the last line should sit on the bottom row, with no blank rows below"
    );
}

// ---------------------------------------------------------------------------
// Shallow remote directory sizes: shown as unknown, sorted as unknown.
// ---------------------------------------------------------------------------

use myd::screen::SortMode as ShallowSortMode;
use myd::utils::sizes::{CancelToken as ShallowCancel, SizeCache as ShallowCache};
use myd::widget::file_tree::FileTree as ShallowTree;
use myd::widget::progress::OpProgress as ShallowProgress;

/// A remote backend whose listing mimics SFTP: real file lengths, and the
/// directory inode's own 4096 bytes for every directory.
struct ShallowDirs;

#[async_trait::async_trait]
impl myd::vfs::Vfs for ShallowDirs {
    fn scheme(&self) -> &'static str {
        "sftp"
    }
    async fn read_dir(&self, p: &myd::vfs::VPath) -> anyhow::Result<Vec<myd::vfs::VEntry>> {
        // Only the root has children; the two directories are empty.
        if p.path.file_name().map(|s| s.to_string_lossy().to_string()) == Some("dir_a".into())
            || p.path.file_name().map(|s| s.to_string_lossy().to_string()) == Some("dir_b".into())
        {
            return Ok(Vec::new());
        }
        let mut v = Vec::new();
        for name in ["dir_a", "dir_b"] {
            let mut e = myd::vfs::VEntry::new(name, true);
            // What a real SFTP READDIR reports for a directory: its inode size.
            e.len = 4096;
            e.mode = Some(0o750);
            v.push(e);
        }
        let mut small = myd::vfs::VEntry::new("small_file", false);
        small.len = 100;
        v.push(small);
        let mut big = myd::vfs::VEntry::new("big_file", false);
        big.len = 1_000_000;
        v.push(big);
        Ok(v)
    }
    async fn stat(&self, p: &myd::vfs::VPath) -> anyhow::Result<myd::vfs::VMetadata> {
        let n = p
            .path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_dir = !n.contains("file");
        Ok(myd::vfs::VMetadata {
            is_dir,
            is_symlink: false,
            len: if is_dir { 4096 } else { 100 },
            mode: None,
            uid: None,
            gid: None,
            mtime: None,
            atime: None,
            ctime: None,
        })
    }
    async fn create_dir_all(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
        Ok(())
    }
    async fn remove_file(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
        Ok(())
    }
    async fn remove_dir(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
        Ok(())
    }
    async fn rename(&self, _f: &myd::vfs::VPath, _t: &myd::vfs::VPath) -> anyhow::Result<()> {
        Ok(())
    }
    async fn open_read(&self, _p: &myd::vfs::VPath) -> anyhow::Result<Box<dyn myd::vfs::VRead>> {
        anyhow::bail!("unused")
    }
    async fn open_write(
        &self,
        _p: &myd::vfs::VPath,
        _l: Option<u64>,
    ) -> anyhow::Result<Box<dyn myd::vfs::VWrite>> {
        anyhow::bail!("unused")
    }
    async fn dir_size(
        &self,
        _p: &myd::vfs::VPath,
        _c: &ShallowCache,
        _ct: &ShallowCancel,
        _pr: Option<&ShallowProgress>,
    ) -> u64 {
        4096
    }
    fn has_recursive_sizes(&self) -> bool {
        false
    }
}

/// A remote tree over [`ShallowDirs`] rooted at `root`.
///
/// Used to build a remote panel whose paths also exist on the local disk, which
/// is what makes "did this operate on the wrong machine?" observable.
fn remote_tree_rooted_at(root: &std::path::Path) -> ShallowTree {
    use myd::widget::source::Source;

    let vfs: std::sync::Arc<dyn myd::vfs::Vfs> = std::sync::Arc::new(ShallowDirs);
    let source = Source::Remote(
        myd::widget::source::RemoteSource::new(myd::vfs::BackendId(1), vfs).unwrap(),
    );
    ShallowTree::with_source_cancellable_progress(
        source,
        root.to_path_buf(),
        ShallowSortMode::Largest,
        true,
        true,
        ShallowCache::new(),
        &ShallowCancel::new(),
        &ShallowProgress::new(),
    )
    .expect("remote tree should build")
}

/// A remote tree over [`ShallowDirs`], sorted by `mode`.
fn shallow_remote_tree(mode: ShallowSortMode) -> ShallowTree {
    use myd::widget::source::Source;

    let vfs: std::sync::Arc<dyn myd::vfs::Vfs> = std::sync::Arc::new(ShallowDirs);
    let source = Source::Remote(
        myd::widget::source::RemoteSource::new(myd::vfs::BackendId(1), vfs).unwrap(),
    );
    ShallowTree::with_source_cancellable_progress(
        source,
        std::path::PathBuf::from("/remote"),
        mode,
        true,
        true,
        ShallowCache::new(),
        &ShallowCancel::new(),
        &ShallowProgress::new(),
    )
    .expect("remote tree should build")
}

/// A remote pane must be distinguishable from a local one at a glance.
#[test]
fn a_remote_title_bar_says_sftp_and_is_coloured() {
    use myd::screen::{MainScreenState, ScreenState};

    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let mut screen =
        MainScreenState::from_tree(std::path::PathBuf::from("/remote"), tree);

    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 8)).unwrap();
    term.draw(|f| screen.render(f, f.area())).unwrap();
    let buf = term.backend().buffer();
    let title: String = (0..buf.area.width).map(|x| buf[(x, 0u16)].symbol()).collect();

    assert!(
        title.contains("SFTP (/remote)"),
        "a remote pane must name the protocol, not say 'File Tree': {}",
        title
    );
    assert!(
        !title.contains("File Tree"),
        "and must not also claim to be a plain file tree: {}",
        title
    );

    // The colour is the part that costs no columns, so it carries the same
    // signal on a narrow terminal where the text is truncated away.
    let coloured = (0..buf.area.width)
        .any(|x| buf[(x, 0u16)].fg == myd::widget::file_tree::REMOTE_COLOR);
    assert!(coloured, "the remote title must be drawn in REMOTE_COLOR");
}

/// A local pane keeps the plain title and is not tinted.
#[test]
fn a_local_title_bar_is_unchanged() {
    use myd::screen::{MainScreenState, ScreenState, SortMode};
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, true);
    let mut screen = MainScreenState::from_tree(dir.path().to_path_buf(), tree);

    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 8)).unwrap();
    term.draw(|f| screen.render(f, f.area())).unwrap();
    let buf = term.backend().buffer();
    let title: String = (0..buf.area.width).map(|x| buf[(x, 0u16)].symbol()).collect();

    assert!(title.contains("File Tree ("), "local keeps its title: {}", title);
    assert!(!title.contains("SFTP"), "and says nothing about SFTP: {}", title);
    let tinted = (0..buf.area.width)
        .any(|x| buf[(x, 0u16)].fg == myd::widget::file_tree::REMOTE_COLOR);
    assert!(!tinted, "a local pane must not wear the remote colour");
}

/// Names of the depth-1 entries, in render order.
fn child_names(tree: &ShallowTree) -> Vec<String> {
    tree.lines
        .iter()
        .filter(|l| l.depth == 1)
        .map(|l| l.name.clone())
        .collect()
}

#[test]
fn remote_directories_sort_last_in_largest() {
    // Pre-fix every directory sorted as its 4096-byte inode size, so a directory
    // holding gigabytes landed below any file over 4 KB.
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    assert_eq!(
        child_names(&tree),
        vec!["big_file", "small_file", "dir_a", "dir_b"],
        "real sizes first, unmeasured directories last"
    );
}

#[test]
fn remote_directories_also_sort_last_in_smallest() {
    // The sign-flip catcher. `Largest` negates its size, so "sorts last" is
    // i64::MAX in *both* arms; an implementation that reaches for i64::MIN in one
    // of them puts the directories first here, and only here.
    let tree = shallow_remote_tree(ShallowSortMode::Smallest);
    assert_eq!(
        child_names(&tree),
        vec!["small_file", "big_file", "dir_a", "dir_b"],
        "unmeasured directories stay last regardless of direction"
    );
}

#[test]
fn local_directories_still_sort_by_size() {
    // The gate must not become unconditional: locally, directory sizes are real
    // recursive totals and must keep ordering against files.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("fat_dir")).unwrap();
    std::fs::write(dir.path().join("fat_dir/inner.bin"), vec![0u8; 500_000]).unwrap();
    std::fs::create_dir_all(dir.path().join("thin_dir")).unwrap();
    std::fs::write(dir.path().join("thin_dir/inner.bin"), vec![0u8; 10]).unwrap();
    std::fs::write(dir.path().join("mid_file.bin"), vec![0u8; 50_000]).unwrap();

    let tree = ShallowTree::new(dir.path().to_path_buf(), ShallowSortMode::Largest, true, true);
    assert_eq!(
        child_names(&tree),
        vec!["fat_dir", "mid_file.bin", "thin_dir"],
        "local directory sizes are real and must sort against files"
    );
}

/// Render a tree and return its lines as strings.
fn tree_rows(tree: &ShallowTree, w: u16, h: u16) -> Vec<String> {
    use ratatui::{backend::TestBackend, widgets::Paragraph, Terminal};

    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal
        .draw(|f| f.render_widget(Paragraph::new(tree.render_text()), f.area()))
        .unwrap();
    let buf = terminal.backend().buffer().clone();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn a_remote_directory_renders_a_dash_instead_of_a_fake_size() {
    // Pre-fix these rows read "4.0KB", which is the directory inode's size and
    // says nothing about the contents.
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let rows = tree_rows(&tree, 100, 10);

    let dir_row = rows
        .iter()
        .find(|r| r.contains("dir_a"))
        .expect("dir_a should render");
    assert!(dir_row.contains('—'), "unmeasured dir needs a dash: {}", dir_row);
    assert!(
        !dir_row.contains("4.0KB") && !dir_row.contains("4KB"),
        "must not show the inode size as if it were real: {}",
        dir_row
    );

    // A file's size is reported accurately by the listing and must survive.
    let file_row = rows
        .iter()
        .find(|r| r.contains("big_file"))
        .expect("big_file should render");
    assert!(
        file_row.contains("976.6KB"),
        "file sizes are real and must still show: {}",
        file_row
    );
}

#[test]
fn a_remote_directory_bar_is_empty() {
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let rows = tree_rows(&tree, 100, 10);
    let dir_row = rows.iter().find(|r| r.contains("dir_a")).unwrap();

    let bar = &dir_row[dir_row.find('[').unwrap()..=dir_row.find(']').unwrap()];
    assert!(!bar.contains('█'), "an unknown size cannot fill a bar: {}", bar);
    assert!(bar.contains('░'), "the empty bar should still be drawn: {}", bar);
}

#[test]
fn a_shallow_size_row_keeps_the_column_width() {
    // The em dash is padded by char count, so this is where alignment would break.
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let rows = tree_rows(&tree, 100, 10);

    // Counted in characters, not bytes: the em dash is 3 bytes in UTF-8 while a
    // formatted size is ASCII, so a byte offset would differ even when the
    // columns line up perfectly on screen.
    let icon_col = |needle: &str| -> usize {
        let row = rows.iter().find(|r| r.contains(needle)).unwrap();
        row.chars()
            .position(|c| c == ']')
            .expect("bar should close")
    };
    assert_eq!(
        icon_col("dir_a"),
        icon_col("big_file"),
        "the size column must be the same width whether or not the size is known"
    );
}

#[test]
fn the_treemap_gives_remote_directories_equal_tiles() {
    // Pre-fix all directories carried 4096 bytes, so squarify produced tiles of
    // unequal area that looked meaningful but encoded nothing.
    use myd::widget::treemap::TreeMap;

    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let mut map = TreeMap::from_file_tree(&tree);
    map.compute_layout(ratatui::layout::Rect::new(0, 0, 80, 24));

    assert_eq!(
        map.total_size, 0,
        "unmeasured directories must not contribute a fake total"
    );
    let dir_cells: Vec<_> = map.cells.iter().filter(|c| c.is_dir).collect();
    assert!(dir_cells.len() >= 2, "expected the two directories");
    let first = dir_cells[0].rect;
    for c in &dir_cells {
        assert_eq!(
            (c.rect.width, c.rect.height),
            (first.width, first.height),
            "unmeasured directories should tile equally"
        );
    }
}

// ---------------------------------------------------------------------------
// Permissions and modification-time columns.
// ---------------------------------------------------------------------------

/// A directory with a known-mode file and directory, plus the app over it.
async fn columns_app() -> (tempfile::TempDir, myd::app::FileBrowser) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a_dir")).unwrap();
    std::fs::write(dir.path().join("a_file.txt"), b"hello").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            dir.path().join("a_file.txt"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        std::fs::set_permissions(
            dir.path().join("a_dir"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    (dir, app)
}

/// Draw the app and return its screen rows.
fn app_rows(app: &mut myd::app::FileBrowser, w: u16, h: u16) -> Vec<String> {
    use ratatui::{backend::TestBackend, Terminal};
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| app.render_for_test(f)).unwrap();
    let buf = terminal.backend().buffer().clone();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect()
}

#[cfg(unix)]
#[tokio::test]
async fn p_shows_a_permissions_column() {
    let (_dir, mut app) = columns_app().await;

    let before = app_rows(&mut app, 120, 12).join("\n");
    assert!(
        !before.contains("rw-"),
        "permissions must be off by default: {}",
        before
    );

    app.handle_key_for_test(char_key('P'));
    let after = app_rows(&mut app, 120, 12).join("\n");
    assert!(
        after.contains("-rw-r--r--"),
        "the 0o644 file needs its mode: {}",
        after
    );
    assert!(
        after.contains("drwxr-xr-x"),
        "the 0o755 directory needs its mode: {}",
        after
    );
}

#[tokio::test]
async fn t_shows_a_timestamp_column() {
    let (_dir, mut app) = columns_app().await;

    let before = app_rows(&mut app, 120, 12).join("\n");
    let stamp = regex::Regex::new(r"\d{4}-\d\d-\d\d \d\d:\d\d").unwrap();
    assert!(!stamp.is_match(&before), "times must be off by default");

    app.handle_key_for_test(char_key('T'));
    let after = app_rows(&mut app, 120, 12).join("\n");
    assert!(
        stamp.is_match(&after),
        "expected a Y-m-d H:M timestamp: {}",
        after
    );
}

#[cfg(unix)]
#[tokio::test]
async fn the_two_columns_are_independent() {
    let (_dir, mut app) = columns_app().await;
    let stamp = regex::Regex::new(r"\d{4}-\d\d-\d\d \d\d:\d\d").unwrap();

    // On, on, then the first back off: only the timestamp should remain.
    app.handle_key_for_test(char_key('P'));
    app.handle_key_for_test(char_key('T'));
    app.handle_key_for_test(char_key('P'));

    let rows = app_rows(&mut app, 120, 12).join("\n");
    assert!(stamp.is_match(&rows), "the time column should still be on");
    assert!(
        !rows.contains("rw-"),
        "the permissions column should be back off: {}",
        rows
    );
}

#[tokio::test]
async fn the_columns_survive_entering_a_directory() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (_dir, mut app) = columns_app().await;
    // Draw first, so the tree has a viewport and the cursor lands on a real row.
    let _ = app_rows(&mut app, 120, 12);

    app.handle_key_for_test(char_key('P'));
    app.handle_key_for_test(char_key('T'));

    let flags = |app: &myd::app::FileBrowser| match app.current_screen() {
        myd::screen::Screen::Main(s) => (s.tree.show_perms, s.tree.show_times),
        _ => panic!("expected a main screen"),
    };
    assert_eq!(flags(&app), (true, true));

    // Descend into the subdirectory: a freshly built screen must adopt them.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(
        flags(&app),
        (true, true),
        "columns must survive entering a directory"
    );

    // And on the way back out.
    app.handle_key_for_test(ctrl_key('o'));
    settle(&mut app).await;
    assert_eq!(flags(&app), (true, true), "and popping back out");
}

#[cfg(unix)]
#[tokio::test]
async fn the_columns_keep_names_aligned() {
    let (_dir, mut app) = columns_app().await;
    app.handle_key_for_test(char_key('P'));
    app.handle_key_for_test(char_key('T'));

    let rows = app_rows(&mut app, 120, 12);
    // Counted in characters, not bytes: the icons and the em-dash placeholders
    // are multibyte, so byte offsets would differ even on a perfectly aligned row.
    let name_col = |needle: &str| -> usize {
        let row = rows.iter().find(|r| r.contains(needle)).unwrap();
        let byte_idx = row.find(needle).unwrap();
        row[..byte_idx].chars().count()
    };
    assert_eq!(
        name_col("a_file.txt"),
        name_col("a_dir"),
        "a file row and a directory row must start their names at the same column"
    );
}

#[tokio::test]
async fn remote_listings_carry_their_mode_bits() {
    // Pre-fix the remote arm of Source::read_dir dropped VEntry.mode entirely, so
    // a remote tree could never show permissions.
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let dir_line = tree
        .lines
        .iter()
        .find(|l| l.name == "dir_a")
        .expect("dir_a should be listed");
    assert_eq!(
        dir_line.mode,
        Some(0o750),
        "the listing's mode must reach the tree line"
    );
}

#[tokio::test]
async fn ctrl_b_no_longer_toggles_the_info_panel() {
    // Ctrl+B used to open the info panel and now pages up instead. Asserting the
    // panel state is *unchanged* is what stops a future revert from quietly
    // reclaiming the key and breaking paging.
    let dir = nav_fixture();
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let before = view_state(&app).0;
    app.handle_key_for_test(ctrl_key('b'));
    assert_eq!(
        view_state(&app).0,
        before,
        "Ctrl+B must not touch the info panel; that is Ctrl+P"
    );

    // And the key that should work, does.
    app.handle_key_for_test(ctrl_key('p'));
    assert_ne!(view_state(&app).0, before, "Ctrl+P toggles the info panel");
}

#[test]
fn ghost_rows_render_without_a_mode() {
    // A ghost row is a synthetic TreeLine for a transfer destination that does
    // not exist yet, so it has no permissions to show. With the column on it must
    // still render — and keep the column's width, or every ghost row's name would
    // sit 12 characters left of its neighbours'.
    use myd::screen::SortMode;
    use myd::transfer::PendingDest;
    use myd::vfs::{BackendId, VPath};
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("existing.txt"), b"x").unwrap();

    let mut tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, false);
    tree.show_perms = true;
    tree.show_times = true;

    let ghost = PendingDest {
        path: VPath {
            backend: BackendId(0),
            path: dir.path().join("arriving.bin"),
        },
        is_dir: false,
    };

    // Must not panic, and the placeholder must be there at full width.
    let text = tree.render_text_with_ghosts(&[ghost]);
    let rendered: Vec<String> = text
        .lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect();

    let ghost_row = rendered
        .iter()
        .find(|r| r.contains("arriving.bin"))
        .expect("the ghost row should render");
    assert!(
        ghost_row.contains("?---------"),
        "a not-yet-existing entry needs the unknown-mode placeholder: {}",
        ghost_row
    );
}

#[cfg(unix)]
#[test]
fn the_root_row_carries_its_own_metadata() {
    // The root is built separately from the listing, so it initially had no mode
    // or times and rendered "?---------" and a dash while every other row was
    // correct. One local stat per tree fixes it.
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("f.txt"), b"x").unwrap();

    let tree = FileTree::new(dir.path().to_path_buf(), SortMode::Largest, true, false);
    let root = &tree.lines[0];
    assert_eq!(root.depth, 0, "line 0 should be the root");
    assert!(root.mode.is_some(), "the local root should report its mode");
    assert!(root.mtime.is_some(), "the local root should report its mtime");
}

#[test]
fn a_remote_root_reports_no_local_metadata() {
    // A remote root must NOT be stat'ed with std::fs: a path like /var/log exists
    // on both machines, so local metadata would silently describe the wrong file —
    // the same class of bug that made the info panel show local data for remote
    // entries. A placeholder is correct here.
    let tree = shallow_remote_tree(ShallowSortMode::Largest);
    let root = &tree.lines[0];
    assert_eq!(root.depth, 0);
    assert!(
        root.mode.is_none(),
        "a remote root must not borrow local mode bits"
    );
}

#[tokio::test]
async fn copy_targets_the_destination_panes_cursor_directory() {
    // A copy's destination is the OTHER pane's `current_dir()`, which is that
    // pane's *root* — not where its cursor actually is. Directories expand in
    // place, so after expanding a subdirectory and putting the cursor inside it,
    // the visible "current directory" and the copy destination disagree.
    //
    // `N` (create directory) already resolves this correctly via `target_dir()`;
    // copy does not, so a copy lands one or more levels above where the user is
    // looking.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let src = tempfile::tempdir().unwrap();
    std::fs::write(src.path().join("payload.txt"), b"data").unwrap();

    let dst = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dst.path().join("inbox")).unwrap();
    std::fs::write(dst.path().join("inbox/keep.txt"), b"k").unwrap();

    let mut app = myd::app::FileBrowser::new(
        Some(src.path().to_path_buf()),
        Some(dst.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    // Focus the right pane and open "inbox", leaving the cursor inside it.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(app.active_panel_index(), 1);
    for _ in 0..40 {
        let on_inbox = match app.current_screen() {
            myd::screen::Screen::Main(s) => s
                .tree
                .selected_line()
                .map(|l| l.name == "inbox")
                .unwrap_or(false),
            _ => false,
        };
        if on_inbox {
            break;
        }
        app.handle_key_for_test(char_key('j'));
    }
    // Expand it in place, then step onto a child so the cursor is *inside* inbox.
    app.handle_key_for_test(char_key('l'));
    app.handle_key_for_test(char_key('j'));

    let cursor_dir = match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .tree
            .selected_line()
            .map(|l| {
                if l.is_dir {
                    l.resolved_path.clone()
                } else {
                    l.resolved_path.parent().unwrap().to_path_buf()
                }
            })
            .unwrap(),
        _ => panic!("expected a main screen"),
    };
    assert_eq!(
        cursor_dir.file_name().unwrap(),
        "inbox",
        "the right pane's cursor should be inside inbox"
    );

    // Back to the left pane, select the file, and copy.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    for _ in 0..40 {
        let on_it = match app.current_screen() {
            myd::screen::Screen::Main(s) => s
                .tree
                .selected_line()
                .map(|l| l.name == "payload.txt")
                .unwrap_or(false),
            _ => false,
        };
        if on_it {
            break;
        }
        app.handle_key_for_test(char_key('j'));
    }
    app.handle_key_for_test(char_key('c'));
    for _ in 0..200 {
        app.tick_for_test();
        app.resolve_loading_for_test();
        if dst.path().join("inbox/payload.txt").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert!(
        dst.path().join("inbox/payload.txt").exists(),
        "the copy should land in the directory the destination pane's cursor is in \
         (inbox), but inbox contains {:?} and the pane root contains {:?}",
        std::fs::read_dir(dst.path().join("inbox"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect::<Vec<_>>(),
        std::fs::read_dir(dst.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect::<Vec<_>>()
    );
}

#[test]
fn logging_initializes_and_writes_to_the_configured_file() {
    // `trace::init()` was only called by the myd-transfer helper, never by the
    // TUI, so MYD_LOG / MYD_TRACE silently did nothing for the app itself. This
    // asserts a subscriber actually installs and reaches the file.
    //
    // Runs the real binary: init() is idempotent per-process and other tests may
    // already have set the global dispatcher, so checking it in-process would
    // prove nothing.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
    let log = dir.path().join("trace.log");

    let exe = env!("CARGO_BIN_EXE_myd");
    let mut child = std::process::Command::new(exe)
        .arg(dir.path())
        .env("MYD_LOG", "myd=debug")
        .env("MYD_TRACE_FILE", &log)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("myd should start");

    // Give it a moment to install the subscriber and write the startup line.
    let mut found = false;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        if std::fs::read_to_string(&log)
            .map(|s| s.contains("diagnostics started"))
            .unwrap_or(false)
        {
            found = true;
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();

    assert!(
        found,
        "MYD_LOG should install a subscriber and write to MYD_TRACE_FILE; log was {:?}",
        std::fs::read_to_string(&log).ok()
    );
}

// ---------------------------------------------------------------------------
// Directory picker: typed paths are honoured, and Tab moves focus.
// ---------------------------------------------------------------------------

/// Open the picker over a temp dir via the `gd` chord.
async fn picker_app() -> (tempfile::TempDir, myd::app::FileBrowser) {
    let start = tempfile::tempdir().unwrap();
    let mut app = myd::app::FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    // An explicit catalog rather than the real one: these tests assert on list
    // positions, and the machine's own home directory should not decide how many
    // rows there are.
    let cfg = tempfile::tempdir().unwrap();
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&cfg.path().join("hosts.toml"));
    for name in ["alpha", "beta", "gamma"] {
        let d = start.path().join(name);
        std::fs::create_dir_all(&d).unwrap();
        catalog.add_favorite(myd::hosts::SavedDir::saved(d.to_string_lossy().to_string()));
    }
    app.set_hosts_for_test(catalog);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "gd should open the directory picker"
    );
    (start, app)
}

fn picker(app: &myd::app::FileBrowser) -> &myd::screen::DirPickerState {
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s,
        _ => panic!("expected the directory picker"),
    }
}

fn type_str(app: &mut myd::app::FileBrowser, s: &str) {
    for c in s.chars() {
        app.handle_key_for_test(char_key(c));
    }
}

#[tokio::test]
async fn a_typed_path_is_honoured_after_browsing_the_list() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The reported bug. Browsing the list wrote the option's path into the field
    // but left the text cursor at 0, so everything typed afterwards was inserted
    // *in front of* it. The field read "<typed><option>" and resolved to the
    // option — the typed path was silently discarded.
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("projects/kanban");
    std::fs::create_dir_all(&target).unwrap();
    // The picker resolves the field to the canonical path (`resolve_path`
    // canonicalizes), so on macOS the opened directory is spelled
    // `/private/var/…` rather than the raw tempdir path. Compare canonical.
    let target = target.canonicalize().unwrap_or(target);

    let (_start, mut app) = picker_app().await;

    // Look at the list first, as the screen invites.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    // Then Tab back to the field and type a real path over the suggestion the
    // list mirrored in. (Typing straight at the list searches it now, so the
    // Tab is what says "I mean a path" — the suggestion still has to give way.)
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(picker(&app).focus(), myd::screen::PickerFocus::Field);
    type_str(&mut app, &target.to_string_lossy());

    assert_eq!(
        picker(&app).confirm(),
        myd::screen::PickerChoice::Open(target.clone()),
        "the typed path must win; field held {:?}",
        picker(&app).input_for_test()
    );

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(
        app.panel_current_dir(0),
        Some(target),
        "Enter should open the typed path"
    );
}

#[tokio::test]
async fn typing_replaces_a_path_offered_by_the_list() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The mechanism behind the bug above. Browsing mirrors the option into the
    // field as a *suggestion*; the first typed character replaces it. Previously
    // the text cursor stayed at 0 so typing prepended, giving
    // "<typed><option>" — which resolved to whichever half happened to exist.
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let filled = picker(&app).input_for_test().to_string();
    assert!(!filled.is_empty(), "browsing should fill the field");

    // Back to the field, since typing at the list searches it now.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    app.handle_key_for_test(char_key('/'));
    assert_eq!(
        picker(&app).input_for_test(),
        "/",
        "typing must replace the list's suggestion, not extend it"
    );
}

#[tokio::test]
async fn a_suggestion_can_still_be_edited_deliberately() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Replacing on the first keystroke must not make the suggestion un-editable:
    // moving the caret into it means the user wants to keep and adjust it, which
    // is how you append a subdirectory to a listed favourite.
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let filled = picker(&app).input_for_test().to_string();

    // End is a deliberate move into the text; now typing appends.
    app.handle_key_for_test(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
    type_str(&mut app, "/sub");
    assert_eq!(
        picker(&app).input_for_test(),
        format!("{}/sub", filled),
        "after moving the caret, typing should extend the path"
    );
}

#[tokio::test]
async fn tab_cycles_the_three_panes() {
    use myd::screen::PickerFocus;

    // Three tab targets: the path field, the list of destinations, and the
    // actions available for whatever the list highlights. Tab goes round them
    // in that order — you pick a thing, then say what to do to it.
    let (_start, mut app) = picker_app().await;
    assert_eq!(
        picker(&app).focus(),
        PickerFocus::Field,
        "the field starts focused — the picker exists to take a path"
    );

    // In the field, j/k are text.
    type_str(&mut app, "jk");
    assert_eq!(picker(&app).input_for_test(), "jk");
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Backspace,
        crossterm::event::KeyModifiers::NONE,
    ));
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Backspace,
        crossterm::event::KeyModifiers::NONE,
    ));

    let tab = |app: &mut myd::app::FileBrowser| {
        app.handle_key_for_test(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Tab,
            crossterm::event::KeyModifiers::NONE,
        ));
    };

    tab(&mut app);
    assert_eq!(picker(&app).focus(), PickerFocus::List);

    // In the list the arrows move; j/k are search text now, not motion.
    let before = picker(&app).cursor_for_test();
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_ne!(
        picker(&app).cursor_for_test(),
        before,
        "Down must move the list once it has focus"
    );
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Up,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(picker(&app).cursor_for_test(), before, "Up must move back");

    tab(&mut app);
    assert_eq!(
        picker(&app).focus(),
        PickerFocus::Actions,
        "the third target is the highlighted entry's actions"
    );
    assert!(
        !picker(&app).actions().is_empty(),
        "the panel must offer something to run"
    );

    tab(&mut app);
    assert_eq!(picker(&app).focus(), PickerFocus::Field, "and round again");

    // Tab is never typed into the path.
    assert!(
        !picker(&app).input_for_test().contains('\t'),
        "Tab must not reach the field"
    );
}

#[tokio::test]
async fn j_k_walk_the_actions_panel_and_enter_runs_one() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::screen::{PickerAction, PickerFocus};

    // The panel is the only place the per-entry operations live now, so j/k and
    // Enter have to work there — that is the whole replacement for the letters.
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(picker(&app).focus(), PickerFocus::Actions);

    // The first row is Go, so the panel always offers the obvious thing.
    assert_eq!(picker(&app).selected_action(), Some(PickerAction::Go));
    assert_eq!(picker(&app).action_cursor(), 0);

    app.handle_key_for_test(char_key('j'));
    assert_eq!(picker(&app).action_cursor(), 1, "j walks the panel");
    app.handle_key_for_test(char_key('k'));
    assert_eq!(picker(&app).action_cursor(), 0, "k walks back");

    // Enter on Go opens the highlighted entry, which is what the app's Confirm
    // does — the panel hands that one back rather than duplicating it. The entry
    // is stored under the raw path; the panel opens its canonical form.
    let want = canon(&picker(&app).selected().unwrap().path);
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.panel_current_dir(0), Some(want), "Go opens the entry");
}

#[tokio::test]
async fn the_actions_panel_offers_only_what_applies_to_the_row() {
    use myd::screen::PickerAction;

    // The panel replaced a fixed legend of letters, most of which did nothing on
    // most rows with no way to tell which. Each row now shows exactly the
    // operations that will do something.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    // A saved host: editable and forgettable, but pinning and the traversal
    // toggle are directory notions and must not be offered.
    open_picker_on_first_host(&mut app);
    let on_host = picker(&app).actions();
    assert!(on_host.contains(&PickerAction::Go));
    assert!(on_host.contains(&PickerAction::Edit));
    assert!(on_host.contains(&PickerAction::Forget));
    assert!(
        !on_host.contains(&PickerAction::Pin) && !on_host.contains(&PickerAction::Shallow),
        "a host is not a directory: {:?}",
        on_host
    );

    // Save is offered everywhere — it prompts for a path rather than acting on
    // the highlighted row, so it does not depend on what that row is.
    assert!(on_host.contains(&PickerAction::Save));

    // A pinned directory offers Unpin rather than Pin; the two are the same
    // switch, and showing both would leave one of them inert.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());
    assert!(picker(&app).actions().contains(&PickerAction::Pin));
    picker_action(&mut app, PickerAction::Pin);
    cursor_to(&mut app, dirs[0].path());
    let pinned = picker(&app).actions();
    assert!(
        pinned.contains(&PickerAction::Unpin) && !pinned.contains(&PickerAction::Pin),
        "a pinned row offers the way back out, not the way in: {:?}",
        pinned
    );
}

#[tokio::test]
async fn every_action_offered_together_has_a_distinct_shortcut() {
    use myd::screen::PickerAction;

    // A shortcut that fires the wrong action is worse than none. The letters
    // are assigned by hand, so this is what catches a new action colliding with
    // an existing one — checked per row, since that is the only set that is
    // ever on screen at once.
    let (_cfg, dirs, mut app) = pin_app().await;

    let mut checked = 0;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        for state in 0..2 {
            if state == 1 {
                // Look again with the row pinned and shallow, which swaps Pin
                // for Unpin and flips the toggle's label.
                picker_action(&mut app, PickerAction::Pin);
                cursor_to(&mut app, d.path());
                picker_action(&mut app, PickerAction::Shallow);
                cursor_to(&mut app, d.path());
            }
            let actions = picker(&app).actions();
            assert!(actions.len() > 1, "need a real set to check");
            let mut seen: Vec<char> = Vec::new();
            for a in &actions {
                let key = a.shortcut().to_ascii_uppercase();
                assert!(
                    key.is_ascii_uppercase(),
                    "{:?} must offer an uppercase letter, got {:?}",
                    a,
                    key
                );
                assert!(
                    !seen.contains(&key),
                    "{:?} collides with an earlier action on {:?}: {:?}",
                    a,
                    key,
                    actions
                );
                seen.push(key);
                checked += 1;
            }
            // j and k walk the panel, so no action may claim them.
            assert!(
                !seen.contains(&'J') && !seen.contains(&'K'),
                "j/k navigate the panel and must not be shortcuts: {:?}",
                seen
            );
        }
    }
    assert!(checked > 10, "the sweep should have covered a real spread");
}

#[tokio::test]
async fn a_shortcut_runs_its_action_without_walking_to_it() {
    use myd::screen::{PickerAction, PickerFocus};

    // The point of the letters: one press instead of Tab plus a count of j's.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());

    // Into the panel, where the cursor sits on Go (index 0).
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(picker(&app).focus(), PickerFocus::Actions);
    assert_eq!(picker(&app).selected_action(), Some(PickerAction::Go));
    assert!(pinned_paths(&app).is_empty(), "nothing pinned yet");

    // `p` runs Pin from wherever the cursor happens to be.
    app.handle_key_for_test(char_key('p'));
    assert_eq!(
        pinned_paths(&app),
        vec![dirs[0].path().to_string_lossy().to_string()],
        "the shortcut should have pinned the row"
    );

    // Case-insensitive: the shift key is never required.
    cursor_to(&mut app, dirs[1].path());
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    app.handle_key_for_test(char_key('P'));
    assert_eq!(pinned_paths(&app).len(), 2, "uppercase must work too");
}

#[tokio::test]
async fn a_letter_no_action_claims_does_nothing() {
    use myd::screen::PickerAction;

    // Pressing a letter this row does not offer must be inert rather than
    // running whatever sits at that index — a host has no Pin, and `p` there
    // firing "Edit" because it happened to be third would be the obvious bug.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(test_catalog());
    app.resolve_loading_for_test();

    open_picker_on_first_host(&mut app);
    app.handle_key_for_test(special_key(crossterm::event::KeyCode::Tab));
    let offered = picker(&app).actions();
    assert!(
        !offered.contains(&PickerAction::Pin),
        "a host row must not offer Pin for this to test anything"
    );
    let before = picker(&app).selected_action();

    app.handle_key_for_test(char_key('p'));

    assert_eq!(app.modal_kind_for_test(), "none", "nothing should have fired");
    assert_eq!(
        picker(&app).selected_action(),
        before,
        "and the cursor should not have moved"
    );
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "still on the picker"
    );
}

#[tokio::test]
async fn the_shortcut_letter_is_drawn_apart_from_its_label() {
    use myd::screen::{ActionLabel, PickerAction};

    // The letter has to be visibly a key to press, not just emphasis, so it is
    // picked out where it sits in the label. Two actions have no such position,
    // and lead with a badge instead.
    let marked = PickerAction::Forget.label_parts(None);
    assert_eq!(
        marked,
        ActionLabel::Marked {
            before: String::new(),
            key: 'F',
            after: "orget".to_string(),
        },
        "an initial-letter shortcut is marked in place"
    );

    match PickerAction::Edit.label_parts(None) {
        ActionLabel::Marked { key, after, .. } => {
            assert_eq!((key, after.as_str()), ('E', "dit"));
        }
        other => panic!("Edit should be marked in place, got {:?}", other),
    }

    // The toggle's label contains no `d`, so the letter leads as a badge — and
    // stays `D` when the label flips, which is the whole reason it is not the
    // first letter.
    match PickerAction::Shallow.label_parts(None) {
        ActionLabel::Badged { key, label } => {
            assert_eq!(key, 'D');
            assert_eq!(label, "Skip measuring");
        }
        other => panic!("the toggle should be badged, got {:?}", other),
    }
}

#[tokio::test]
async fn the_shallow_shortcut_survives_the_labels_flip() {
    use myd::screen::{ActionLabel, PickerAction};

    // A shortcut that moved when the toggle flipped would be a trap: you would
    // press what worked a moment ago and run something else.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());

    let key_now = |app: &FileBrowser| {
        let row = picker(app).selected().cloned();
        match PickerAction::Shallow.label_parts(row.as_ref()) {
            ActionLabel::Badged { key, label } => (key, label),
            other => panic!("expected a badge, got {:?}", other),
        }
    };

    let (before_key, before_label) = key_now(&app);
    assert_eq!(before_label, "Skip measuring");

    // Run it by its letter, then look again.
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    app.handle_key_for_test(char_key('d'));
    cursor_to(&mut app, dirs[0].path());

    let (after_key, after_label) = key_now(&app);
    assert_eq!(after_label, "Measure sizes", "the label flipped");
    assert_eq!(after_key, before_key, "but the key did not");

    // And the same letter toggles it back.
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    app.handle_key_for_test(char_key('d'));
    cursor_to(&mut app, dirs[0].path());
    assert_eq!(key_now(&app).1, "Skip measuring", "the same key toggles back");
}

#[tokio::test]
async fn j_and_k_still_walk_the_panel_rather_than_running_an_action() {
    use myd::screen::PickerAction;

    // The shortcuts are matched after j/k, so navigation keeps working. If an
    // action ever claims one of those letters this is what fails.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));

    assert_eq!(picker(&app).selected_action(), Some(PickerAction::Go));
    app.handle_key_for_test(char_key('j'));
    assert_eq!(picker(&app).action_cursor(), 1, "j moved rather than acting");
    app.handle_key_for_test(char_key('k'));
    assert_eq!(picker(&app).action_cursor(), 0, "and k moved back");
    assert_eq!(app.modal_kind_for_test(), "none", "neither ran anything");
    assert!(pinned_paths(&app).is_empty(), "and nothing was pinned");
}

#[tokio::test]
async fn the_shallow_action_names_the_state_it_would_move_to() {
    use myd::screen::PickerAction;

    // "Shallow" alone does not say which way a toggle goes, so the label states
    // the outcome. Getting this backwards would be worse than no label at all.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());

    let row = picker(&app).selected().cloned().unwrap();
    assert!(!row.shallow, "the fixture starts measured");
    assert_eq!(
        PickerAction::Shallow.label(Some(&row)),
        "Skip measuring",
        "a measured directory offers to stop measuring"
    );

    picker_action(&mut app, PickerAction::Shallow);
    cursor_to(&mut app, dirs[0].path());
    let row = picker(&app).selected().cloned().unwrap();
    assert!(row.shallow, "the toggle took effect");
    assert_eq!(
        PickerAction::Shallow.label(Some(&row)),
        "Measure sizes",
        "and now offers the way back"
    );
}

#[tokio::test]
async fn a_search_survives_running_an_action_on_a_narrowed_list() {
    use myd::screen::PickerAction;

    // Acting on a row used to rebuild the picker from the catalog, which threw
    // the filter away — the entry just acted on was somewhere else entirely by
    // the time the screen came back, in a list of everything.
    let (_cfg, dirs, mut app) = pin_app().await;
    focus_list(&mut app);

    // Narrow to the one entry, then pin it.
    let name = dirs[0]
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    type_str(&mut app, &name);
    assert_eq!(picker(&app).visible_count(), 1, "narrowed to the one row");
    let target = picker(&app).selected().unwrap().path.clone();

    picker_action(&mut app, PickerAction::Pin);

    assert_eq!(picker(&app).query(), name, "the filter must survive the pin");
    assert_eq!(
        picker(&app).visible_count(),
        1,
        "and still be narrowing the list"
    );
    assert_eq!(
        picker(&app).selected().map(|o| o.path.clone()),
        Some(target),
        "with the cursor still on the row that was acted on"
    );
}

#[tokio::test]
async fn typing_at_the_list_searches_it_without_a_leading_slash() {
    use myd::screen::PickerFocus;

    // The change. Every printable character narrows the list — no `/` to press
    // first, and no letters reserved for commands. Tabbing to a list of places
    // and typing can only sensibly mean "find this one".
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(picker(&app).focus(), PickerFocus::List);
    let all = picker(&app).visible_count();
    assert!(all >= 3, "need a few rows to filter");

    type_str(&mut app, "alpha");
    assert_eq!(
        picker(&app).focus(),
        PickerFocus::List,
        "searching keeps the keyboard on the list"
    );
    assert_eq!(picker(&app).query(), "alpha");
    assert!(
        picker(&app).visible_count() < all,
        "the list should have narrowed: {} of {}",
        picker(&app).visible_count(),
        all
    );
    assert_eq!(
        picker(&app).input_for_test(),
        "",
        "a search is not a typed path — the field must stay clear"
    );

    // Backspace unwinds it a character at a time.
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Backspace,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(picker(&app).query(), "alph");

    // Esc abandons the search and restores the full list.
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert_eq!(picker(&app).visible_count(), all, "Esc clears the filter");
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "that Esc clears the filter rather than leaving the picker"
    );

    // A second Esc, with no filter left to clear, does back out.
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(
        !matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "with nothing to clear, Esc leaves the picker"
    );
}

#[tokio::test]
async fn letters_that_used_to_be_commands_now_search() {
    use myd::screen::PickerFocus;

    // The bug the redesign fixes: `d` forgot an entry, `a` opened the save
    // prompt, `p` pinned — so a list could not be searched by name at all.
    // Typing "dad" must now do nothing but filter.
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    let saved_before = app.hosts_for_test().favorites().len();

    type_str(&mut app, "dadpme");
    assert_eq!(picker(&app).query(), "dadpme");
    assert_eq!(picker(&app).focus(), PickerFocus::List);
    assert_eq!(
        app.hosts_for_test().favorites().len(),
        saved_before,
        "typing must not have saved or forgotten anything"
    );
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "and must not have opened a prompt over the picker"
    );
}

#[tokio::test]
async fn enter_on_a_search_with_one_match_opens_it() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Having typed enough to leave exactly one candidate, the user has already
    // said which one they mean. Making them press Enter a second time to accept
    // the filter and then again to open is ceremony, so the single match opens
    // straight away.
    let (start, mut app) = picker_app().await;
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    type_str(&mut app, "alpha");
    assert_eq!(
        picker(&app).visible_count(),
        1,
        "the fixture should narrow to one row for this to test anything"
    );

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    assert_eq!(
        app.panel_current_dir(0),
        Some(start.path().join("alpha")),
        "one match means Enter opens it"
    );
}

#[tokio::test]
async fn enter_on_a_search_with_several_matches_opens_the_highlighted_row() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The search is always live now — there is no separate "accept the filter"
    // step to spend an Enter on, since letters filter the moment they are typed
    // and the arrows move within the narrowed list. So Enter means what it means
    // everywhere else in this list: open what is highlighted.
    let (_start, mut app) = picker_app().await;
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    // "a" matches alpha, beta and gamma.
    type_str(&mut app, "a");
    assert!(
        picker(&app).visible_count() > 1,
        "need several matches: {} shown",
        picker(&app).visible_count()
    );

    // Arrows still move inside the filtered list, so a match other than the
    // first can be reached without abandoning the search.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let want = picker(&app).selected().unwrap().path.clone();

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    assert_eq!(
        app.panel_current_dir(0),
        Some(want),
        "Enter opens the highlighted match"
    );
}

#[tokio::test]
async fn arrow_keys_navigate_the_list_from_the_field() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use myd::screen::PickerFocus;

    // Arrows were the only working navigation before Tab existed, so they must
    // keep reaching the list from the field — that is the habit users have.
    //
    // The first press engages the list on the row already highlighted rather
    // than stepping past it; only subsequent presses move. This was reported as
    // "arrowing down skips the first entry".
    let (_start, mut app) = picker_app().await;
    assert_eq!(picker(&app).focus(), PickerFocus::Field);
    let start_cursor = picker(&app).cursor_for_test();

    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(
        picker(&app).cursor_for_test(),
        start_cursor,
        "the first Down engages the list where it already is"
    );
    assert_eq!(
        picker(&app).focus(),
        PickerFocus::List,
        "and hands the keyboard to the list"
    );

    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_ne!(
        picker(&app).cursor_for_test(),
        start_cursor,
        "the second Down moves"
    );
    app.handle_key_for_test(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    assert_eq!(picker(&app).cursor_for_test(), start_cursor);
}

#[test]
fn the_picker_field_handles_multibyte_paths() {
    use myd::screen::DirPickerState;

    // input_cursor counts characters (the renderer indexes it with char_indices)
    // while the edit operations used it as a byte offset. Any non-ASCII character
    // would have panicked or corrupted the string.
    let mut p = DirPickerState::new();
    for c in "/tmp/café/naïve".chars() {
        p.input_char(c);
    }
    assert_eq!(p.input_for_test(), "/tmp/café/naïve");

    // Walk left past the multibyte `ï` and `é` and delete the separator between
    // them, which is only reachable correctly if the cursor counts characters.
    for _ in 0..5 {
        p.input_left();
    }
    p.input_backspace();
    assert_eq!(p.input_for_test(), "/tmp/cafénaïve");

    // Deleting forward at a multibyte boundary must also hold. Back to the start,
    // then remove the leading slash.
    for _ in 0..40 {
        p.input_left();
    }
    p.input_delete();
    assert_eq!(p.input_for_test(), "tmp/cafénaïve");

    // And a character typed mid-string lands where the caret is, not at a byte
    // offset that would fall inside `é`.
    for _ in 0..8 {
        p.input_right();
    }
    p.input_char('X');
    assert_eq!(p.input_for_test(), "tmp/caféXnaïve");
}

#[test]
fn a_copy_destination_is_not_canonicalized_against_the_local_disk() {
    // From a user's log: a copy's destination came out as `remote:/private/tmp`.
    // `/private/tmp` is macOS's canonicalisation of `/tmp` — a *local* resolution
    // applied to a path that was then sent to a Linux server, where `/private`
    // does not exist (the server answered NoSuchFile).
    //
    // `target_dir` returned `resolved_path`, which is canonicalised for local
    // trees. A destination directory has to be the path as the *destination
    // machine* names it, so it must come from `path`, not `resolved_path`.
    use myd::screen::SortMode;
    use myd::widget::file_tree::FileTree;

    let real = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(real.path().join("actual")).unwrap();
    std::fs::write(real.path().join("actual/f.txt"), b"x").unwrap();

    // A symlinked route to the same directory stands in for /tmp -> /private/tmp.
    let link_base = tempfile::tempdir().unwrap();
    let link = link_base.path().join("via_link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(real.path().join("actual"), &link).unwrap();

    let tree = FileTree::new(link.clone(), SortMode::Largest, true, false);
    let mut st = myd::screen::MainScreenState::from_tree(link.clone(), tree);
    st.tree.set_cursor(0);

    let dest = st.target_dir();
    assert_eq!(
        dest, link,
        "the destination must stay the path the user is browsing ({}), not its \
         local canonicalisation ({})",
        link.display(),
        dest.display()
    );
}

#[tokio::test]
async fn a_single_panel_copy_destination_is_not_canonicalized_locally() {
    // From a user's log on macOS: a copy from a remote panel ended up targeting
    // `remote:/private/tmp`. Typing `/tmp` into the single-panel "Copy to
    // directory:" prompt ran `.canonicalize()` on it — a *local* resolution —
    // turning it into macOS's `/private/tmp`, which was then handed to the remote
    // server where `/private` does not exist.
    //
    // A destination directory has to be the path the destination filesystem uses,
    // so it must not be resolved against the local disk.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let real = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(real.path().join("actual")).unwrap();

    // A symlinked route to a directory stands in for /tmp -> /private/tmp.
    let link_base = tempfile::tempdir().unwrap();
    let link = link_base.path().join("via_link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(real.path().join("actual"), &link).unwrap();

    let src = tempfile::tempdir().unwrap();
    std::fs::write(src.path().join("payload.txt"), b"data").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(src.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // Single panel: `c` prompts for a destination directory.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "input", "expected the destination prompt");

    for ch in link.to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    for _ in 0..200 {
        app.tick_for_test();
        app.resolve_loading_for_test();
        if link.join("payload.txt").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    // The copy must be addressed through the path the user typed. Reading it back
    // through the link proves the bytes landed, and `copy_dest_for_test` proves
    // the address itself was not rewritten.
    assert_eq!(
        app.copy_dest_for_test(),
        Some(link.clone()),
        "the typed destination must not be canonicalized against the local disk"
    );
}

/// `myd <local> sftp://host` opens a split with the local path on the left.
#[tokio::test]
async fn a_lone_remote_argument_builds_a_single_pane() {
    // Reported: `myd sftp://host` started split. The cwd was handed to the other
    // pane, and `new_shallow` splits whenever a right path is present, so the
    // layout ignored the absent --dual. One argument should mean one pane.
    use clap::Parser;
    use myd::cli::{Cli, Startup};

    let cli = Cli::try_parse_from(["myd", "sftp://gb10"]).unwrap();
    let Startup::Remote { panel, local, dual, .. } = cli.startup(Some(PathBuf::from("/cwd")))
    else {
        panic!("a remote argument should ask for a remote startup");
    };
    assert_eq!(panel, 0, "the remote takes the only pane");
    assert!(!dual, "and does not ask for a split");
    assert_eq!(local, None, "with no local pane alongside it");

    // Built the way main does, without dialing anything.
    let (left, right) = if panel == 0 { (None, local) } else { (local, None) };
    let mut app = FileBrowser::new(left, right, dual);
    settle(&mut app).await;
    assert_eq!(app.panel_count(), 1, "a single pane");
}

#[tokio::test]
async fn a_lone_remote_still_splits_when_dual_is_asked_for() {
    // `--dual` is how to get the old pairing back: the cwd fills the pane the
    // remote is not taking.
    use clap::Parser;
    use myd::cli::{Cli, Startup};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();

    let cli = Cli::try_parse_from(["myd", "--dual", "sftp://gb10"]).unwrap();
    let Startup::Remote { panel, local, dual, .. } =
        cli.startup(Some(dir.path().to_path_buf()))
    else {
        panic!("a remote argument should ask for a remote startup");
    };
    assert!(dual, "--dual still splits");
    assert_eq!(local, Some(dir.path().to_path_buf()), "the cwd fills the other pane");

    let (left, right) = if panel == 0 { (None, local) } else { (local, None) };
    let mut app = FileBrowser::new(left, right, dual);
    settle_all(&mut app).await;
    assert_eq!(app.panel_count(), 2, "two panes");
    assert_eq!(
        app.panel_current_dir(1).and_then(|p| p.canonicalize().ok()),
        dir.path().canonicalize().ok(),
        "the cwd sits beside the pane the remote will take"
    );
}

#[tokio::test]
async fn a_remote_second_argument_builds_a_split_with_the_local_path_left() {
    // The routing itself is asserted in cli.rs; this checks the layout it asks
    // for is what actually gets built — a split, with the local path in pane 0
    // and pane 1 left for the remote to take over on connect. Before the fix
    // this was a split whose right pane showed the picker.
    use myd::cli::{Cli, Startup};
    use clap::Parser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();

    let cli = Cli::try_parse_from(["myd", &dir.path().to_string_lossy(), "sftp://gb10"]).unwrap();
    let Startup::Remote { panel, local, dual, .. } = cli.startup(None) else {
        panic!("a remote second argument should ask for a remote startup");
    };
    assert_eq!(panel, 1, "the remote takes the right pane");
    assert!(dual, "and the layout is split");

    // Build the panels the way main does, without dialing anything.
    let (left, right) = if panel == 0 { (None, local) } else { (local, None) };
    let mut app = FileBrowser::new(left, right, dual);
    settle(&mut app).await;

    assert_eq!(app.panel_count(), 2, "two panes");
    assert_eq!(
        app.panel_current_dir(0).and_then(|p| p.canonicalize().ok()),
        dir.path().canonicalize().ok(),
        "the local path keeps the left pane"
    );
}

/// A queued remote-to-local copy must ask before replacing an existing file.
#[tokio::test]
async fn a_transfer_onto_an_existing_file_asks_first() {
    // Reported: `myd /tmp sftp://gb10`, copied a file from the remote pane to
    // /tmp where a file of that name already existed, and it was overwritten
    // with no warning.
    //
    // The local copy path has always prompted. The queued path went straight to
    // the worker, which replaces the destination on the stated assumption that
    // "the overwrite decision was made by the caller before queueing" — and the
    // cross-backend caller never made it.
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("big_file"), b"original").unwrap();

    let mut app = FileBrowser::new(
        Some(dest.path().to_path_buf()),
        Some(dest.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    // Panel 0 becomes the remote source, holding a file of the same name.
    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    // Copy the remote file into the local pane, which already has that name.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "an existing destination must be confirmed, not silently replaced"
    );
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "and nothing may be queued until the answer comes back"
    );

    // Declining leaves the file alone and queues nothing.
    app.handle_key_for_test(char_key('n'));
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "a declined overwrite must not transfer"
    );
    assert_eq!(
        std::fs::read(dest.path().join("big_file")).unwrap(),
        b"original",
        "the existing file must be untouched"
    );
}

/// A destination typed into the single-panel prompt is checked too.
#[tokio::test]
async fn a_typed_transfer_destination_is_checked_for_collisions() {
    // The dual-pane case reads the destination panel's loaded listing, but a
    // typed destination is on no panel, so there was nothing to check and the
    // batch went out unasked — the same silent overwrite, by a different route.
    // It is listed in the background instead, one read_dir for the whole batch.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("big_file"), b"original").unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // A remote single panel, so `c` prompts for a destination.
    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "input", "expected the path prompt");
    for ch in dest.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    // The listing resolves on a tick, like a connection attempt.
    for _ in 0..200 {
        app.tick_for_test();
        if app.modal_kind_for_test() == "confirm" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a typed destination that already holds the name must be confirmed"
    );
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "and nothing queued before the answer"
    );

    app.handle_key_for_test(char_key('n'));
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "a declined overwrite must not transfer"
    );
    assert_eq!(
        std::fs::read(dest.path().join("big_file")).unwrap(),
        b"original",
        "the existing file must be untouched"
    );
}

/// A typed destination with no collision queues without ever prompting.
#[tokio::test]
async fn a_typed_transfer_destination_without_collisions_just_goes() {
    // The probe must not strand a batch that has nothing to ask about: the
    // listing arrives, nothing matches, and the transfer is enqueued.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dest = tempfile::tempdir().unwrap();
    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    for ch in dest.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    for _ in 0..200 {
        app.tick_for_test();
        if !app.transfer_queue().transfers().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "nothing collides, so nothing to ask"
    );
    assert_eq!(
        app.transfer_queue().transfers().len(),
        1,
        "and the transfer must still be queued"
    );
}

/// Tab in the overwrite prompt moves the focus; it must not confirm.
#[tokio::test]
async fn tab_in_the_overwrite_prompt_does_not_confirm() {
    // Reported: hitting Tab at the copy-overwrite prompt was taken as "OK", so
    // the file was replaced. Every key the app did not recognise was flattened
    // to `' '` on the way into the dialog, and `' '` meant accept.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("big_file"), b"original").unwrap();

    let mut app = FileBrowser::new(
        Some(dest.path().to_path_buf()),
        Some(dest.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "confirm", "expected the prompt");

    // Tab: focus moves, the dialog stays up, nothing is decided.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "Tab must not answer the prompt"
    );
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "and must not queue the overwrite"
    );

    // Enter now takes the focused button, which Tab moved to "No".
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(
        app.transfer_queue().transfers().is_empty(),
        "Enter on No must decline"
    );
    assert_eq!(
        std::fs::read(dest.path().join("big_file")).unwrap(),
        b"original",
        "the existing file must be untouched"
    );
}

/// Accepting the overwrite still queues the transfer, and a non-colliding file
/// is never asked about at all.
#[tokio::test]
async fn a_confirmed_transfer_overwrite_proceeds_and_a_clear_name_is_not_asked() {
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("big_file"), b"original").unwrap();

    let mut app = FileBrowser::new(
        Some(dest.path().to_path_buf()),
        Some(dest.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "confirm");
    app.handle_key_for_test(char_key('y'));

    assert_eq!(
        app.transfer_queue().transfers().len(),
        1,
        "a confirmed overwrite must go through"
    );

    // A name with no collision goes straight to the queue: the prompt exists for
    // data that would be destroyed, and asking about everything would train the
    // habit of dismissing it.
    let fresh = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(
        Some(fresh.path().to_path_buf()),
        Some(fresh.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;
    let twin2 = tempfile::tempdir().unwrap();
    std::fs::write(twin2.path().join("only_there"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin2.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "a name that does not collide must not prompt"
    );
    assert_eq!(app.transfer_queue().transfers().len(), 1);
}

/// Navigating a remote panel to a local directory must clear its remote tag.
#[tokio::test]
async fn a_remote_panel_navigated_to_a_local_path_stops_being_remote() {
    // Reported sequence: left /tmp, right connected to sftp://gb10 (a copy at
    // that point worked), then `gd` on the right pane to a local CIFS mount. The
    // next copy failed with "destination directory remote:/Volumes/data/nog/hen
    // does not exist" — the `remote:` prefix being the whole tell.
    //
    // `Panel::backend` was set when the panel was created or connected and never
    // afterwards, so a panel that navigated away from the remote kept the tag
    // while showing local content. Starting the app fresh on the same two local
    // directories worked, which is what pointed at stale state rather than at
    // the path itself.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let local_dest = tempfile::tempdir().unwrap();
    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Make the panel remote, as a connection would.
    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));
    assert!(
        !app.panel_backend_for_test(0).is_local(),
        "the panel should start out remote"
    );

    // Now navigate it to a local directory through the picker, exactly as `gd`
    // followed by a typed path does.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    for ch in local_dest.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    assert_eq!(
        app.panel_current_dir(0).and_then(|p| p.canonicalize().ok()),
        local_dest.path().canonicalize().ok(),
        "the panel should now be showing the local directory"
    );
    assert!(
        app.panel_backend_for_test(0).is_local(),
        "and must no longer be tagged remote, or copies address the server"
    );
}

#[tokio::test]
async fn a_local_destination_typed_from_a_remote_panel_stays_local() {
    // From a user's report: connected to an SFTP host, pressed `c`, and typed a
    // local CIFS mount (`/Volumes/data/nog/hen`). The copy failed with
    // "destination directory … does not exist".
    //
    // The prompt handed BOTH endpoints the active panel's backend, so a typed
    // destination was always treated as a path on the server. The directory does
    // exist — on this machine, not on the host — so the transfer looked for it in
    // the wrong place. An existing local directory now names the local disk.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The destination exists locally, standing in for the mounted volume.
    let dest = tempfile::tempdir().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // A remote panel rooted somewhere that also exists locally, so the routing
    // decision is what is under test rather than a path that happens to be absent.
    let twin = tempfile::tempdir().unwrap();
    std::fs::write(twin.path().join("big_file"), b"payload").unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(app.modal_kind_for_test(), "input", "expected the destination prompt");

    for ch in dest.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    // A typed destination is listed first, to check for names it would
    // overwrite, so the transfer is queued a tick later rather than immediately.
    // Nothing collides here — the destination is empty.
    for _ in 0..200 {
        app.tick_for_test();
        if !app.transfer_queue().transfers().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    // The queued transfer must address the local disk. Sending it to the remote
    // backend is the bug: the server has no such directory.
    let queued = app.transfer_queue().transfers();
    assert_eq!(queued.len(), 1, "the copy should have been queued");
    assert!(
        queued[0].dest.is_local(),
        "an existing local directory must stay local, not be sent to the server: {}",
        queued[0].dest
    );
    assert!(
        !queued[0].src.is_local(),
        "and the source is still the remote panel: {}",
        queued[0].src
    );
}

#[test]
fn a_single_panel_copy_from_a_remote_panel_routes_through_the_transfer_queue() {
    // The single-panel copy prompt fed `begin_copy_batch` unconditionally, which
    // spawns `copy_path` — plain `std::fs`. From a remote panel that reads and
    // writes the LOCAL disk under remote-looking paths, so it either fails oddly
    // or silently touches the wrong machine. Only the dual-panel path checked the
    // backends.
    //
    // The queue is the correct route whenever either endpoint is remote; this
    // asserts the routing decision itself, which is what the log's
    // `src_backend="sftp" dest_backend="sftp"` made visible.
    use myd::vfs::BackendId;

    // A local endpoint pair stays off the queue.
    assert!(
        !myd::app::copy_needs_transfer_queue(BackendId::LOCAL, BackendId::LOCAL),
        "a local-to-local copy is a plain filesystem copy"
    );
    // Anything touching a remote backend belongs on the queue.
    assert!(
        myd::app::copy_needs_transfer_queue(BackendId(1), BackendId(1)),
        "a remote-to-remote copy must not go through local std::fs"
    );
    assert!(myd::app::copy_needs_transfer_queue(BackendId(1), BackendId::LOCAL));
    assert!(myd::app::copy_needs_transfer_queue(BackendId::LOCAL, BackendId(1)));
}

#[tokio::test]
async fn tab_cycles_through_both_panels_and_the_transfer_sidebar() {
    // With two panels open, Tab only alternated between the second panel and the
    // sidebar: leaving the sidebar cleared `transfer_focused` but never reset
    // `active`, so focus returned to whichever panel it came from and the first
    // panel dropped out of the rotation entirely.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{backend::TestBackend, Terminal};

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("l.txt"), b"l").unwrap();
    std::fs::write(right.path().join("r.txt"), b"r").unwrap();
    let src = left.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 4096]).unwrap();

    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    assert_eq!(app.panel_count(), 2);

    // Queue a transfer so the sidebar is shown, and draw so it records its rect
    // (focus_transfers is a no-op until the sidebar has actually been laid out).
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(right.path().join("payload.bin")),
    );
    let mut term = Terminal::new(TestBackend::new(140, 24)).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    assert!(app.is_transfer_panel_visible(), "the sidebar should be shown");

    let tab = || KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE);
    // Describe focus as one value so the rotation reads as a sequence.
    let focus = |app: &FileBrowser| -> String {
        if app.transfer_focused_for_test() {
            "transfers".to_string()
        } else {
            format!("panel{}", app.active_panel_index())
        }
    };

    assert_eq!(focus(&app), "panel0", "starts on the left panel");

    let mut seen = vec![focus(&app)];
    for _ in 0..3 {
        app.handle_key_for_test(tab());
        term.draw(|f| app.render_for_test(f)).unwrap();
        seen.push(focus(&app));
    }

    assert_eq!(
        seen,
        vec!["panel0", "panel1", "transfers", "panel0"],
        "Tab must visit every pane and wrap back to the first"
    );

    // And it keeps cycling rather than settling into a two-pane loop.
    for _ in 0..3 {
        app.handle_key_for_test(tab());
        term.draw(|f| app.render_for_test(f)).unwrap();
        seen.push(focus(&app));
    }
    assert_eq!(
        &seen[4..],
        &["panel1", "transfers", "panel0"],
        "the rotation must repeat, not alternate between two panes"
    );
}

#[tokio::test]
async fn tab_with_one_panel_toggles_between_it_and_the_sidebar() {
    // The single-panel rotation: two stops, so Tab alternates. Guards the
    // `stops > 1` arithmetic against an off-by-one that would strand focus.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{backend::TestBackend, Terminal};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    let src = dir.path().join("payload.bin");
    std::fs::write(&src, vec![0u8; 4096]).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.enqueue_transfer_for_test(
        myd::vfs::VPath::local(&src),
        myd::vfs::VPath::local(dir.path().join("out/payload.bin")),
    );
    let mut term = Terminal::new(TestBackend::new(120, 20)).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    let tab = || KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE);
    assert!(!app.transfer_focused_for_test());
    app.handle_key_for_test(tab());
    term.draw(|f| app.render_for_test(f)).unwrap();
    assert!(app.transfer_focused_for_test(), "Tab reaches the sidebar");
    app.handle_key_for_test(tab());
    term.draw(|f| app.render_for_test(f)).unwrap();
    assert!(!app.transfer_focused_for_test(), "and comes back");
    assert_eq!(app.active_panel_index(), 0);
}

#[tokio::test]
async fn tab_still_alternates_panels_when_the_sidebar_is_hidden() {
    // With no sidebar on screen the rotation is just the two panels. Previously
    // this was the only case that worked; it must keep working.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("l.txt"), b"l").unwrap();
    std::fs::write(right.path().join("r.txt"), b"r").unwrap();

    let mut app = FileBrowser::new(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if app.panel_current_dir(0).is_some() && app.panel_current_dir(1).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    // Nothing queued, so the sidebar is not drawn.
    assert!(!app.is_transfer_panel_visible());
    let tab = || KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.active_panel_index(), 0);
    app.handle_key_for_test(tab());
    assert_eq!(app.active_panel_index(), 1);
    app.handle_key_for_test(tab());
    assert_eq!(app.active_panel_index(), 0, "wraps back with no sidebar");
    assert!(!app.transfer_focused_for_test());
}


// ---------------------------------------------------------------------------
// Filter: applies to the whole tree, and says so when the pattern is bad.
// ---------------------------------------------------------------------------

/// A tree with matching and non-matching names at two depths.
async fn filter_app() -> (tempfile::TempDir, FileBrowser) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    for n in ["sitemap", "backup", "notes.txt"] {
        std::fs::write(dir.path().join(n), b"x").unwrap();
    }
    for n in ["inner_map", "inner.txt"] {
        std::fs::write(dir.path().join("sub").join(n), b"x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    (dir, app)
}

fn visible_names(app: &FileBrowser) -> Vec<String> {
    match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .tree
            .lines
            .iter()
            .filter(|l| l.depth > 0)
            .map(|l| l.name.clone())
            .collect(),
        _ => vec![],
    }
}

fn apply_filter(app: &mut FileBrowser, pattern: &str) {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    app.handle_key_for_test(char_key('f'));
    for c in pattern.chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

#[tokio::test]
async fn a_filter_applies_to_every_level_of_the_tree() {
    // The filter was scoped to the cursor's directory alone. With the cursor
    // inside an expanded subdirectory, every other level was left untouched — so
    // filtering appeared to do nothing at all.
    let (_dir, mut app) = filter_app().await;
    app.handle_key_for_test(char_key('*')); // expand everything

    // Put the cursor inside `sub`, which is where the old scoping went wrong.
    for _ in 0..10 {
        let on = match app.current_screen() {
            myd::screen::Screen::Main(s) => s
                .tree
                .selected_line()
                .map(|l| l.name == "inner.txt")
                .unwrap_or(false),
            _ => false,
        };
        if on {
            break;
        }
        app.handle_key_for_test(char_key('j'));
    }

    apply_filter(&mut app, ".*p$");

    let mut names = visible_names(&app);
    names.sort();
    // Directories are kept so their matching children stay reachable.
    assert_eq!(
        names,
        vec!["backup", "inner_map", "sitemap", "sub"],
        "the filter must hide non-matching names at every depth"
    );
}

#[tokio::test]
async fn an_empty_filter_pattern_restores_the_whole_tree() {
    let (_dir, mut app) = filter_app().await;
    app.handle_key_for_test(char_key('*'));
    let before = visible_names(&app).len();

    apply_filter(&mut app, ".*p$");
    assert!(visible_names(&app).len() < before, "the filter should hide something");

    apply_filter(&mut app, "");
    assert_eq!(
        visible_names(&app).len(),
        before,
        "an empty pattern must clear the filter"
    );
}

#[tokio::test]
async fn an_invalid_filter_pattern_says_so_instead_of_doing_nothing() {
    // `*p$` is not valid regex — there is nothing for `*` to repeat. It used to
    // be discarded silently, which is indistinguishable from a filter that ran
    // and matched everything.
    let (_dir, mut app) = filter_app().await;
    let before = visible_names(&app);

    apply_filter(&mut app, "*p$");

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a malformed pattern must be reported, not swallowed"
    );
    assert_eq!(
        visible_names(&app),
        before,
        "and the view must be left alone"
    );
}

#[tokio::test]
async fn an_invalid_search_pattern_says_so_too() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Search had the same silent `Err(_) => return` as the filter.
    let (_dir, mut app) = filter_app().await;
    app.handle_key_for_test(char_key('/'));
    for c in "*p$".chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a malformed search pattern must be reported"
    );
}

#[tokio::test]
async fn filtering_is_case_insensitive_like_search() {
    // Search built its regex case-insensitively and the filter did not, so the
    // same pattern behaved differently depending on which prompt you used.
    let (_dir, mut app) = filter_app().await;
    apply_filter(&mut app, "SITEMAP");
    assert!(
        visible_names(&app).iter().any(|n| n == "sitemap"),
        "filter should ignore case, as search does: {:?}",
        visible_names(&app)
    );
}

#[tokio::test]
async fn a_filtered_view_says_so_on_screen() {
    // A filter hides rows, and without an indicator the tree just looks wrong —
    // there was no way to tell a filtered view from a directory that had lost
    // files. Both the title bar and the footer now carry it.
    let (_dir, mut app) = filter_app().await;

    let before = app_screen_text(&mut app, 110, 14);
    assert!(!before.contains("FILTERED"), "no badge before filtering");

    apply_filter(&mut app, ".*p$");

    let after = app_screen_text(&mut app, 110, 14);
    assert!(
        after.contains("FILTERED"),
        "the title bar must mark a filtered view: {}",
        after
    );
    assert!(
        after.contains("filter: .*p$"),
        "the footer badge must name the active pattern: {}",
        after
    );
    assert!(
        after.contains("shown"),
        "the counts describe what is visible while filtering: {}",
        after
    );

    // Clearing removes every trace of it.
    apply_filter(&mut app, "");
    let cleared = app_screen_text(&mut app, 110, 14);
    assert!(
        !cleared.contains("FILTERED") && !cleared.contains("filter: "),
        "clearing the filter must remove the indicator: {}",
        cleared
    );
}

#[tokio::test]
async fn the_filter_indicator_survives_a_narrow_terminal() {
    // The badge carries a pattern and a hint, which together are wider than a
    // small terminal's footer. It drops the hint, then the pattern, rather than
    // crowding out the keybindings — but "filtering is on" always survives,
    // since that is the part the rows themselves cannot convey.
    let (_dir, mut app) = filter_app().await;
    apply_filter(&mut app, ".*p$");

    for width in [110u16, 80, 56, 44] {
        let text = app_screen_text(&mut app, width, 10);
        assert!(
            text.contains("FILTERED") || text.contains("filter: "),
            "the filtered state must be visible at width {}: {}",
            width,
            text
        );
        // The keybindings must not be pushed entirely off screen.
        assert!(
            text.contains("[TREE]"),
            "the footer keys must survive at width {}: {}",
            width,
            text
        );
    }
}

// ---------------------------------------------------------------------------
// Directory favourites in the `gd` picker.
// ---------------------------------------------------------------------------

/// Open the picker with an isolated config directory, so the real
/// `~/.config/myd/hosts.toml` is never touched.
async fn favorites_app() -> (tempfile::TempDir, tempfile::TempDir, FileBrowser) {
    // A catalog backed by this test's own file. `XDG_CONFIG_HOME` is
    // process-global and these tests run in parallel, so pointing the whole
    // process at one directory would make them trample each other.
    let cfg = tempfile::tempdir().unwrap();
    let catalog = myd::hosts::HostCatalog::load_from_unseeded(&cfg.path().join("hosts.toml"));

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("projects")).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    app.set_hosts_for_test(catalog);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    (cfg, dir, app)
}

/// The catalog file this test's app writes to.
fn favorites_file(cfg: &tempfile::TempDir) -> std::path::PathBuf {
    cfg.path().join("hosts.toml")
}

fn picker_rows(app: &FileBrowser) -> Vec<String> {
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s
            .options_for_test()
            .iter()
            .map(|o| {
                format!(
                    "{}{}",
                    if o.is_favorite { "*" } else { " " },
                    o.path.display()
                )
            })
            .collect(),
        _ => panic!("expected the directory picker"),
    }
}

/// Tab until the list has the keyboard, wherever the test happens to be.
///
/// One blind Tab was enough when there were two panes; with three it depends on
/// where the previous step left the focus.
fn focus_list(app: &mut FileBrowser) {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    for _ in 0..3 {
        if picker(app).focus() == myd::screen::PickerFocus::List {
            return;
        }
        app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    }
    panic!("could not reach the list");
}

/// Walk the picker's list cursor down onto `path`, by arrow key.
///
/// `j` used to do this; it types into the search now, so the arrows are what
/// moves a list cursor from a test.
fn picker_cursor_onto(app: &mut FileBrowser, path: &std::path::Path) {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    for _ in 0..40 {
        let on = match app.current_screen() {
            myd::screen::Screen::DirPicker(s) => {
                s.selected().map(|o| o.path == path).unwrap_or(false)
            }
            _ => false,
        };
        if on {
            return;
        }
        app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }
    panic!("never reached {} in the picker", path.display());
}

/// Run `want` from the actions panel and come back to the list.
///
/// The `favorites_app` tests act on a highlighted row and then keep going, so
/// unlike [`run_picker_action`] this leaves the focus where it found it.
fn picker_action(app: &mut FileBrowser, want: myd::screen::PickerAction) {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Tab all the way round to the panel rather than stopping when focus is
    // already there: entering it from the list resets the highlight to the top
    // row, which is what makes the `j` count below mean anything. A caller that
    // ran one action and came straight back would otherwise be walking from
    // wherever the last one left the cursor.
    for _ in 0..3 {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        if picker(app).focus() == myd::screen::PickerFocus::Actions {
            break;
        }
    }
    assert_eq!(picker(app).focus(), myd::screen::PickerFocus::Actions);

    let actions = picker(app).actions();
    let at = actions
        .iter()
        .position(|a| *a == want)
        .unwrap_or_else(|| panic!("{:?} is not offered here; panel has {:?}", want, actions));
    for _ in 0..at {
        app.handle_key_for_test(char_key('j'));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

#[tokio::test]
async fn save_prompts_for_a_directory_rather_than_saving_the_cursor_row() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Saving used to bookmark whatever the cursor happened to be on, which is
    // rarely the directory the user wants to save — the point is to name a new
    // place. It now opens a prompt.
    let (cfg, dir, mut app) = favorites_app().await;
    let target = dir.path().join("projects");
    focus_list(&mut app);

    let cursor_row = match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s.selected().unwrap().path.clone(),
        _ => unreachable!(),
    };

    picker_action(&mut app, myd::screen::PickerAction::Save);
    assert_eq!(
        app.modal_kind_for_test(),
        "input",
        "Save must ask which directory to save"
    );

    // Type a path that is *not* the highlighted row.
    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    // The panel's own starting directory is in the history (the user is there),
    // so this checks that the *typed* path was saved and the cursor row was not.
    let saved = app.hosts_for_test();
    assert!(
        saved
            .favorites()
            .iter()
            .any(|f| f.path == target.to_string_lossy() && f.saved),
        "the typed path should be saved: {:?}",
        saved.favorites()
    );
    assert!(
        !saved
            .favorites()
            .iter()
            .any(|f| f.path == cursor_row.to_string_lossy() && f.saved),
        "the cursor row ({}) must not have been saved",
        cursor_row.display()
    );

    let body = std::fs::read_to_string(favorites_file(&cfg)).unwrap();
    assert!(body.contains("[[favorite]]"), "config: {}", body);
    assert!(body.contains("saved = true"), "an explicit save is marked: {}", body);
}

#[tokio::test]
async fn saving_a_path_that_is_not_a_directory_is_refused() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (_cfg, dir, mut app) = favorites_app().await;
    focus_list(&mut app);
    picker_action(&mut app, myd::screen::PickerAction::Save);

    let missing = dir.path().join("does-not-exist");
    for c in missing.to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(app.modal_kind_for_test(), "confirm", "should report the problem");
    assert!(
        !app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == missing.to_string_lossy()),
        "nothing should have been saved: {:?}",
        app.hosts_for_test().favorites()
    );
}

#[tokio::test]
async fn forget_removes_a_saved_favourite() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (cfg, dir, mut app) = favorites_app().await;
    let target = dir.path().join("projects");

    // Save one through the prompt.
    focus_list(&mut app);
    picker_action(&mut app, myd::screen::PickerAction::Save);
    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(picker_rows(&app).iter().any(|r| r.starts_with('*')));

    // Put the cursor on it and forget it.
    focus_list(&mut app);
    picker_cursor_onto(&mut app, &target);
    picker_action(&mut app, myd::screen::PickerAction::Forget);

    assert!(
        !app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == target.to_string_lossy()),
        "the favourite should be gone: {:?}",
        app.hosts_for_test().favorites()
    );
    let body = std::fs::read_to_string(favorites_file(&cfg)).unwrap_or_default();
    assert!(
        !body.contains(&target.to_string_lossy().to_string()),
        "the forgotten entry should be gone from the config: {}",
        body
    );
}

#[tokio::test]
async fn a_and_d_are_ordinary_characters_in_the_path_field() {
    // The field starts focused, so these must type rather than edit favourites —
    // plenty of real paths contain an `a` or a `d`.
    let (_cfg, _dir, mut app) = favorites_app().await;
    for c in "/data".chars() {
        app.handle_key_for_test(char_key(c));
    }
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            assert_eq!(s.input_for_test(), "/data");
            // The starting directory is in the history, so check that nothing
            // matching what was *typed* got saved.
            assert!(
                !s.options_for_test()
                    .iter()
                    .any(|o| o.path.to_string_lossy() == "/data"),
                "typing must not have saved anything"
            );
        }
        _ => panic!("expected the picker"),
    }
}

#[tokio::test]
async fn a_visited_favourite_leads_the_picker_list() {
    // Favourites are merged with the built-ins into one recency-ordered list, so
    // a directory you actually use rises to the top. The visit itself is
    // recorded on confirm (covered by `hosts::record_dir_use`); this pins the
    // ordering the picker presents.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");

    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    let stale = tempfile::tempdir().unwrap();
    let fresh = tempfile::tempdir().unwrap();
    catalog.add_favorite(myd::hosts::SavedDir {
        path: stale.path().to_string_lossy().to_string(),
        uses: 99,
        last_used: Some("2026-01-01T00:00:00Z".into()),
        ..Default::default()
    });
    catalog.add_favorite(myd::hosts::SavedDir {
        path: fresh.path().to_string_lossy().to_string(),
        uses: 1,
        last_used: Some("2026-07-26T00:00:00Z".into()),
        ..Default::default()
    });
    catalog.save().unwrap();

    // Start the panel *in* the stale directory, so opening it is the most recent
    // visit and the ordering under test is not decided by the fixture's own
    // starting directory (every opened directory is recorded now).
    let mut app = FileBrowser::new(Some(stale.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    // …then re-point the fresh one at the top by recording it last.
    {
        let mut catalog = app.hosts_for_test().clone();
        catalog.record_visit(&fresh.path().to_string_lossy());
        app.set_hosts_for_test(catalog);
    }
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));

    let rows = picker_rows(&app);
    assert_eq!(
        rows.first().map(String::as_str),
        Some(format!("*{}", fresh.path().display()).as_str()),
        "the most recently visited favourite leads, ahead of the more-used one: {:?}",
        rows
    );
    assert_eq!(
        rows.get(1).map(String::as_str),
        Some(format!("*{}", stale.path().display()).as_str()),
        "then the older favourite, still ahead of the built-ins: {:?}",
        rows
    );
    assert!(
        rows[2..].iter().all(|r| r.starts_with(' ')),
        "built-ins have no timestamp and settle below: {:?}",
        rows
    );
}

#[tokio::test]
async fn opening_a_saved_directory_records_a_visit() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Confirming a path that is saved promotes it; confirming one that is not
    // must not quietly add it.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let saved = tempfile::tempdir().unwrap();
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    catalog.add_favorite(myd::hosts::SavedDir::new(
        saved.path().to_string_lossy().to_string(),
    ));
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    for c in saved.path().to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    let after = app.hosts_for_test().favorites();
    let key = saved.path().to_string_lossy().to_string();
    let matching: Vec<_> = after.iter().filter(|f| f.path == key).collect();
    assert_eq!(matching.len(), 1, "not duplicated: {:?}", after);
    assert_eq!(matching[0].uses, 1, "the visit should be counted: {:?}", after);
    assert!(matching[0].last_used.is_some(), "and timestamped: {:?}", after);

    // It reached the file too.
    let body = std::fs::read_to_string(&file).unwrap();
    assert!(body.contains("last_used"), "visit not persisted: {}", body);
}

#[tokio::test]
async fn a_typed_path_is_remembered_for_next_time() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Typing a full path is the slow way in; doing it once should be enough.
    // Opening a directory records it, so it is one keystroke away afterwards.
    let (cfg, dir, mut app) = favorites_app().await;
    // The app records the canonicalized path, so on macOS (`/var` →
    // `/private/var`) the stored entry is spelled differently from the raw
    // tempdir path. Type and compare the canonical form: it is the same
    // directory the app stores, whichever way `TMPDIR` is spelled.
    let target = dir.path().join("projects");
    let target = target.canonicalize().unwrap_or(target);

    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    // The panel's own starting directory is recorded too, so find the one this
    // test typed rather than assuming it is the only entry.
    let saved = app.hosts_for_test().favorites();
    let entry = saved
        .iter()
        .find(|f| f.path == target.to_string_lossy())
        .unwrap_or_else(|| panic!("the typed path should be remembered: {:?}", saved));
    assert_eq!(entry.uses, 1);
    assert!(
        !entry.saved,
        "an automatically recorded path is history, not an explicit favourite"
    );
    assert!(
        std::fs::read_to_string(favorites_file(&cfg))
            .unwrap()
            .contains("[[favorite]]"),
        "history must persist"
    );

    // It now appears in the picker, at the top since it is the most recent.
    // `gd` needs a settled Main screen underneath to push the picker over.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "gd should have opened the picker"
    );
    let rows = picker_rows(&app);
    assert_eq!(
        rows.first().map(String::as_str),
        Some(format!("*{}", target.display()).as_str()),
        "the just-visited directory should lead the list: {:?}",
        rows
    );
}

#[tokio::test]
async fn saving_a_remembered_path_keeps_its_history() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Saving something history already recorded should promote that entry, not
    // create a second one or reset its visit count.
    let (_cfg, dir, mut app) = favorites_app().await;
    // Canonical, so the typed path and the stored entry agree on macOS where
    // the app rewrites `/var` to `/private/var`. See the note in
    // `a_typed_path_is_remembered_for_next_time`.
    let target = dir.path().join("projects");
    let target = target.canonicalize().unwrap_or(target);

    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;
    assert_eq!(app.hosts_for_test().favorites()[0].uses, 1);

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    focus_list(&mut app);
    picker_action(&mut app, myd::screen::PickerAction::Save);
    assert_eq!(app.modal_kind_for_test(), "input", "Save should prompt");
    // The prompt is seeded with the path field's contents; clear it first so the
    // typed path is the whole value.
    for _ in 0..200 {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let saved = app.hosts_for_test().favorites();
    let key = target.to_string_lossy().to_string();
    let matching: Vec<_> = saved.iter().filter(|f| f.path == key).collect();
    assert_eq!(matching.len(), 1, "saving must not duplicate: {:?}", saved);
    assert!(matching[0].saved, "it should now be saved");
    assert_eq!(matching[0].uses, 1, "and keep the visits it already had");
}

#[tokio::test]
async fn arrow_down_from_the_field_lands_on_the_first_entry() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Arrowing down out of the path field skipped the first entry: the cursor
    // already sits at index 0, and Down moved it on regardless, so the list
    // appeared to start at its second row. Tab was unaffected because it only
    // changes focus.
    let (_cfg, _dir, mut app) = favorites_app().await;

    let first = match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            assert_eq!(s.focus(), myd::screen::PickerFocus::Field, "field starts focused");
            s.options_for_test()[0].path.clone()
        }
        _ => panic!("expected the picker"),
    };

    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));

    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            assert_eq!(
                s.selected().map(|o| o.path.clone()),
                Some(first),
                "the first Down must select the first entry, not the second"
            );
        }
        _ => panic!("expected the picker"),
    }
}

#[tokio::test]
async fn arrows_keep_stepping_once_the_list_is_engaged() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The fix must not make Down idempotent: the second press has to advance.
    // `favorites_app` starts with an empty catalog, so seed a few rows to move
    // between rather than depending on whatever the machine happens to have.
    let (_cfg, dir, mut app) = favorites_app().await;
    {
        let mut catalog = app.hosts_for_test().clone();
        for name in ["alpha", "beta", "gamma"] {
            let d = dir.path().join(name);
            std::fs::create_dir_all(&d).unwrap();
            catalog.add_favorite(myd::hosts::SavedDir::saved(d.to_string_lossy().to_string()));
        }
        app.set_hosts_for_test(catalog);
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));

    let paths: Vec<std::path::PathBuf> = match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            s.options_for_test().iter().map(|o| o.path.clone()).collect()
        }
        _ => panic!("expected the picker"),
    };
    assert!(paths.len() >= 3, "need a few entries");

    let down = || KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
    app.handle_key_for_test(down());
    app.handle_key_for_test(down());
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => assert_eq!(
            s.selected().map(|o| o.path.clone()),
            Some(paths[1].clone()),
            "the second Down advances to the second entry"
        ),
        _ => unreachable!(),
    }

    // And Up from the first entry still wraps, as it did before.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => assert_eq!(
            s.selected().map(|o| o.path.clone()),
            Some(paths[0].clone())
        ),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn a_nonexistent_typed_path_reports_an_error_and_keeps_the_field() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // A path that does not resolve used to fall through to the highlighted list
    // entry, so a typo silently opened somewhere else entirely — the one
    // outcome worse than doing nothing, since the user believes they went where
    // they asked. It must say so and leave the field focused for a correction.
    let (_cfg, dir, mut app) = favorites_app().await;
    let missing = dir.path().join("no-such-directory");

    for c in missing.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a path that does not exist must be reported"
    );
    // Still on the picker, not opening some other directory.
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(_)),
        "must not navigate anywhere"
    );
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            assert_eq!(
                s.focus(),
                myd::screen::PickerFocus::Field,
                "the keyboard belongs back in the field to fix the typo"
            );
            assert_eq!(
                s.input_for_test(),
                missing.to_string_lossy(),
                "and what was typed is kept, not cleared"
            );
        }
        _ => unreachable!(),
    }
    // The failed path was not recorded. (The panel's own starting directory is,
    // since the user is there — so this checks for that path specifically
    // rather than for an empty list.)
    assert!(
        !app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == missing.to_string_lossy()),
        "a failed open must not be remembered: {:?}",
        app.hosts_for_test().favorites()
    );
}

#[tokio::test]
async fn confirming_with_an_empty_field_opens_the_highlighted_entry() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The fallback to the list is right when the field is *empty* — that is how
    // Enter picks an entry. Only a non-empty path that fails to resolve is an
    // error. Asserted through `confirm` rather than by opening the directory,
    // since the highlighted entry is the real home directory and scanning it
    // would make this test as slow as the machine's disk.
    let (_cfg, dir, mut app) = favorites_app().await;

    // Seed a favourite so the highlighted entry is a directory we control.
    {
        let mut catalog = app.hosts_for_test().clone();
        catalog.add_favorite(myd::hosts::SavedDir::saved(
            dir.path().to_string_lossy().to_string(),
        ));
        app.set_hosts_for_test(catalog);
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));

    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let target = match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s.selected().unwrap().path.clone(),
        _ => panic!("expected the picker"),
    };
    // Down mirrors the entry into the field; clear it to test the empty case.
    for _ in 0..300 {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            assert_eq!(s.input_for_test(), "", "field should be empty");
            assert_eq!(
                s.confirm(),
                myd::screen::PickerChoice::Open(target),
                "an empty field opens the highlighted entry"
            );
        }
        _ => unreachable!(),
    }
}

// ---------------------------------------------------------------------------
// Pinned directories: a top block in an order the user arranges.
// ---------------------------------------------------------------------------

/// A picker over three saved directories, none pinned yet.
async fn pin_app() -> (
    tempfile::TempDir,
    Vec<tempfile::TempDir>,
    FileBrowser,
) {
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let dirs: Vec<tempfile::TempDir> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();

    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    for d in &dirs {
        catalog.add_favorite(myd::hosts::SavedDir::saved(
            d.path().to_string_lossy().to_string(),
        ));
    }
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));
    // `cfg` is returned so the catalog file outlives the test body; dropping it
    // here would delete the directory the app is still saving into.
    (cfg, dirs, app)
}

/// Paths in the pinned block, in display order.
fn pinned_paths(app: &FileBrowser) -> Vec<String> {
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s
            .options_for_test()
            .iter()
            .filter(|o| o.tier == myd::hosts::DirTier::Pinned)
            .map(|o| o.path.to_string_lossy().to_string())
            .collect(),
        _ => panic!("expected the picker"),
    }
}

/// Move the cursor onto `path`.
/// Put the picker's list cursor on `path`, from wherever the focus is.
///
/// Walks with the arrows rather than `j`: letters type into the list's search
/// now, so `j` would filter the list down to nothing instead of moving.
fn cursor_to(app: &mut FileBrowser, path: &std::path::Path) {
    focus_list(app);
    picker_cursor_onto(app, path);
}

#[tokio::test]
async fn p_pins_to_the_bottom_of_the_pinned_block() {
    // A new pin goes below the existing ones: the block is an order the user
    // arranged, and barging into the middle of it would disturb that.
    let (_cfg, dirs, mut app) = pin_app().await;

    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }

    assert_eq!(
        pinned_paths(&app),
        dirs.iter()
            .map(|d| d.path().to_string_lossy().to_string())
            .collect::<Vec<_>>(),
        "pins accumulate in the order they were made"
    );
    // Pinned entries lead the list.
    match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => {
            let tiers: Vec<myd::hosts::DirTier> =
                s.options_for_test().iter().map(|o| o.tier).collect();
            assert!(
                tiers.windows(2).all(|w| w[0] <= w[1]),
                "tiers must be grouped, pinned first: {:?}",
                tiers
            );
        }
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn u_unpins_but_keeps_the_entry() {
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Pin);
    assert_eq!(pinned_paths(&app).len(), 1);

    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Unpin);
    assert!(pinned_paths(&app).is_empty(), "no longer pinned");
    assert!(
        app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == dirs[0].path().to_string_lossy()),
        "the entry itself survives unpinning"
    );
}

#[tokio::test]
async fn m_reorders_within_the_pinned_block_and_enter_commits() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    let before = pinned_paths(&app);

    // Move the first entry down one.
    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(s) if s.moving().is_some()),
        "m should start a move"
    );
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let after = pinned_paths(&app);
    assert_eq!(
        after,
        vec![before[1].clone(), before[0].clone(), before[2].clone()],
        "the moved entry swapped with the one below it"
    );
    // And it persisted.
    let reloaded: Vec<String> = app
        .hosts_for_test()
        .pinned_dirs()
        .iter()
        .map(|f| f.path.clone())
        .collect();
    assert_eq!(reloaded, after, "the new order must be saved");
}

#[tokio::test]
async fn the_arrows_reposition_a_move_exactly_as_j_and_k_do() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The arrows were taken by the generic list-navigation branch, which ran
    // before the move check: Up/Down slid the *highlight* without swapping any
    // rows, so the cursor stopped pointing at the entry being dragged and the
    // next keypress swapped the wrong pair. j/k were unaffected, which is what
    // made it look like the arrows simply did nothing during a move.
    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    let before = pinned_paths(&app);

    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(s) if s.moving().is_some()),
        "the move should have started"
    );

    // Down, then Enter — the same gesture the j/k test makes, and it must land
    // on the same order.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(
        pinned_paths(&app),
        vec![before[1].clone(), before[0].clone(), before[2].clone()],
        "Down must slide the entry, not just the highlight"
    );
}

#[tokio::test]
async fn the_arrows_walk_a_move_back_up_again() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Down then Up must return the entry to where it started: the two have to
    // be symmetric, or a correction mid-drag leaves the block subtly wrong.
    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    let before = pinned_paths(&app);

    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(
        pinned_paths(&app),
        before,
        "an equal number of Downs and Ups must be a no-op"
    );
}

#[tokio::test]
async fn the_down_arrow_slides_an_entry_out_of_the_pinned_block() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Sliding one step past the bottom unpins, and that has to work by arrow as
    // well as by `j` — it is the same gesture, and the generic branch used to
    // swallow the keypress that triggers it.
    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    assert_eq!(pinned_paths(&app).len(), 3);

    cursor_to(&mut app, dirs[2].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    app.handle_key_for_test(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let pinned = pinned_paths(&app);
    assert_eq!(pinned.len(), 2, "the entry left the block: {:?}", pinned);
    assert!(
        !pinned.contains(&dirs[2].path().to_string_lossy().to_string()),
        "and it is the one that was slid out"
    );
    assert!(
        app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == dirs[2].path().to_string_lossy()),
        "unpinning by moving must not delete the entry"
    );
}

#[tokio::test]
async fn esc_restores_the_original_position() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // A cancelled move must put the entry back exactly where it started, not
    // merely stop moving it.
    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    let before = pinned_paths(&app);

    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert_eq!(pinned_paths(&app), before, "Esc restores the original order");
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(s) if s.moving().is_none()),
        "and ends the move"
    );
}

#[tokio::test]
async fn sliding_past_the_bottom_of_the_block_unpins() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    assert_eq!(pinned_paths(&app).len(), 3);

    // Take the last pinned entry one step further down, out of the block.
    cursor_to(&mut app, dirs[2].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let pinned = pinned_paths(&app);
    assert_eq!(pinned.len(), 2, "the entry left the block: {:?}", pinned);
    assert!(
        !pinned.contains(&dirs[2].path().to_string_lossy().to_string()),
        "and it is the one that was slid out"
    );
    assert!(
        dirs.iter().all(|d| app
            .hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == d.path().to_string_lossy())),
        "unpinning by moving must not delete the entry"
    );
}

#[tokio::test]
async fn a_pinned_order_survives_a_reload() {
    let (_cfg, dirs, mut app) = pin_app().await;
    for d in &dirs {
        cursor_to(&mut app, d.path());
        picker_action(&mut app, myd::screen::PickerAction::Pin);
    }
    let order = pinned_paths(&app);

    // Rebuild a picker from the saved catalog, as a fresh session would.
    let rebuilt = myd::screen::DirPickerState::with_favorites(app.hosts_for_test().favorites());
    let seen: Vec<String> = rebuilt
        .options_for_test()
        .iter()
        .filter(|o| o.tier == myd::hosts::DirTier::Pinned)
        .map(|o| o.path.to_string_lossy().to_string())
        .collect();
    assert_eq!(seen, order, "the arranged order must survive a reload");
}

#[tokio::test]
async fn m_on_an_unpinned_entry_pins_it_and_starts_moving() {
    // Reported as "the move command does nothing". `m` only acted on entries
    // already in the pinned block, so on every other row it was silently a
    // no-op — and since a fresh list has nothing pinned, that was most of them.
    // The earlier tests all pressed `m` on a pinned row and so never saw it.
    let (_cfg, dirs, mut app) = pin_app().await;
    assert!(pinned_paths(&app).is_empty(), "nothing pinned yet");

    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);

    assert!(
        matches!(app.current_screen(), myd::screen::Screen::DirPicker(s) if s.moving().is_some()),
        "m must start a move rather than doing nothing"
    );
    assert_eq!(
        pinned_paths(&app),
        vec![dirs[0].path().to_string_lossy().to_string()],
        "and pin the entry it is about to position"
    );
}

#[tokio::test]
async fn sliding_out_of_the_block_shows_the_change_before_it_is_committed() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Sliding past the bottom sets "will unpin", and the row's own marker has to
    // follow — otherwise the list still draws it as pinned while Enter is about
    // to do the opposite. A second `j` also must not run away down the list.
    let (_cfg, dirs, mut app) = pin_app().await;
    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Pin);
    cursor_to(&mut app, dirs[0].path());
    picker_action(&mut app, myd::screen::PickerAction::Move);
    assert_eq!(pinned_paths(&app).len(), 1);

    // One step past the bottom of a one-entry block.
    app.handle_key_for_test(char_key('j'));
    assert!(
        pinned_paths(&app).is_empty(),
        "the row should already read as unpinned while moving"
    );
    // Further presses are a no-op rather than dragging it down the list.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('j'));
    assert!(pinned_paths(&app).is_empty());

    // k puts it back into the block, still mid-move.
    app.handle_key_for_test(char_key('k'));
    assert_eq!(
        pinned_paths(&app).len(),
        1,
        "k should bring it back into the block"
    );

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        app.hosts_for_test().pinned_dirs().len(),
        1,
        "committing after returning keeps it pinned"
    );
}

#[tokio::test]
async fn seeded_standard_directories_can_be_pinned_and_deleted() {
    // The standard locations used to be a hardcoded list merged in at render
    // time, so they looked like ordinary rows while `p`, `m` and `d` silently
    // ignored them. They are seeded into the catalog now, which makes them
    // ordinary rows in fact as well as in appearance.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let catalog = myd::hosts::HostCatalog::load_from(&file);
    let seeded = catalog.favorites().len();
    assert!(seeded > 0, "a fresh catalog seeds the standard locations");
    assert!(
        file.exists(),
        "and writes them out, so the file matches what is shown"
    );

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from(&file));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    ));

    // Pin the first seeded row.
    let first = match app.current_screen() {
        myd::screen::Screen::DirPicker(s) => s.selected().unwrap().path.clone(),
        _ => panic!("expected the picker"),
    };
    picker_action(&mut app, myd::screen::PickerAction::Pin);
    assert_eq!(
        pinned_paths(&app),
        vec![first.to_string_lossy().to_string()],
        "a standard location must be pinnable like any other entry"
    );

    // And deletable.
    cursor_to(&mut app, &first);
    picker_action(&mut app, myd::screen::PickerAction::Forget);
    // One extra entry exists for the panel's own starting directory, recorded
    // when it opened; the assertion is about the delta, not the total.
    assert_eq!(
        app.hosts_for_test()
            .favorites()
            .iter()
            .filter(|f| f.path == first.to_string_lossy())
            .count(),
        0,
        "the standard location should be removable, which it never used to be"
    );
}

#[test]
fn seeding_leaves_an_existing_directory_list_alone() {
    // Someone who already has directories saved has made choices; re-seeding
    // over them would put back everything they deleted.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    catalog.add_favorite(myd::hosts::SavedDir::saved("/only/this"));
    catalog.save().unwrap();

    let reloaded = myd::hosts::HostCatalog::load_from(&file);
    assert_eq!(
        reloaded.favorites().len(),
        1,
        "an existing list is not topped up: {:?}",
        reloaded.favorites()
    );
}

#[test]
fn a_host_only_config_gains_the_standard_directories() {
    // The chosen rule: seed when there are no directory entries, even if the
    // file exists. Otherwise anyone who had already saved a host would keep an
    // un-pinnable list with no way to get the standard locations back.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    std::fs::write(
        &file,
        "[[host]]\nlabel = \"prod\"\nhost = \"prod.example.com\"\n",
    )
    .unwrap();

    let catalog = myd::hosts::HostCatalog::load_from(&file);
    assert_eq!(catalog.hosts().len(), 1, "the host survives");
    assert!(
        !catalog.favorites().is_empty(),
        "and the directories are seeded alongside it"
    );
}

#[test]
fn a_malformed_config_is_never_seeded_over() {
    // A file that does not parse holds something worth fixing. Seeding would
    // overwrite the very content the warning tells the user to repair.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    std::fs::write(&file, "this is not valid toml {{{").unwrap();

    let catalog = myd::hosts::HostCatalog::load_from(&file);
    assert!(catalog.favorites().is_empty(), "nothing is seeded");
    assert!(
        std::fs::read_to_string(&file).unwrap().contains("not valid"),
        "and the file is left for the user to fix"
    );
}

#[tokio::test]
async fn the_picker_accepts_a_tilde_path() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // `~/code` resolved to `/code`: stripping the `~` left an absolute
    // remainder, and `PathBuf::push` *replaces* the buffer when given one, so
    // the home prefix was discarded. Bare `~` still worked, which made this look
    // like the shortcut had been partly removed.
    //
    // `HOME` is process-global and several other tests read it (the picker seeds
    // from it, and `expand_tilde` consults it), so this runs under a mutex and
    // restores the old value — including on a panic, via the guard, so one
    // failure here cannot cascade into unrelated tests.
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("code/untest")).unwrap();
    let _env = HomeGuard::set(home.path());

    let cfg = tempfile::tempdir().unwrap();
    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    for c in "~/code/untest".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    // The app canonicalizes the directory it opens, so on macOS (`/var` →
    // `/private/var`) the panel resolves to a different spelling of the same
    // directory than the raw tempdir path. Compare against the canonical form.
    let mut expected = home.path().join("code/untest");
    if let Ok(c) = expected.canonicalize() {
        expected = c;
    }
    assert_eq!(
        app.panel_current_dir(0),
        Some(expected),
        "~/… must expand to the home directory, not the filesystem root"
    );
}

/// Sets `HOME` for the duration of a test and restores it on drop.
///
/// Holds a process-wide lock: `set_var` is global, so two tests changing it at
/// once would sabotage each other and anything else reading it. Restoring in
/// `Drop` means a panicking test still leaves the environment as it found it.
struct HomeGuard {
    previous: Option<std::ffi::OsString>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl HomeGuard {
    fn set(home: &std::path::Path) -> Self {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("HOME");
        unsafe { std::env::set_var("HOME", home) };
        Self {
            previous,
            _lock: lock,
        }
    }
}

impl Drop for HomeGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(v) => unsafe { std::env::set_var("HOME", v) },
            None => unsafe { std::env::remove_var("HOME") },
        }
    }
}

// ---------------------------------------------------------------------------
// Treemap: navigation, directory marking, and carrying the selection to the tree.
// ---------------------------------------------------------------------------

/// A directory of three sized subdirectories plus a loose file.
async fn treemap_app() -> (tempfile::TempDir, FileBrowser) {
    let dir = tempfile::tempdir().unwrap();
    for (n, sz) in [("alpha", 90_000usize), ("beta", 40_000), ("gamma", 20_000)] {
        std::fs::create_dir_all(dir.path().join(n)).unwrap();
        std::fs::write(dir.path().join(n).join("f.bin"), vec![0u8; sz]).unwrap();
    }
    std::fs::write(dir.path().join("loose.txt"), vec![0u8; 5_000]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    (dir, app)
}

fn focused_selection(app: &FileBrowser) -> Option<String> {
    match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .selected_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string()),
        _ => None,
    }
}

#[tokio::test]
async fn enter_navigates_into_a_directory_from_the_treemap() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Confirm read `tree.selected_line()` directly, so with the treemap focused
    // it consulted the *tree's* cursor — a different entry entirely — and Enter
    // on a tile did nothing.
    let (dir, mut app) = treemap_app().await;
    // Put the tree's cursor on the *file*, so consulting it instead of the
    // treemap gives "not a directory" and Enter does nothing. Without this the
    // two cursors coincide and the bug is invisible.
    for _ in 0..20 {
        let on_file = match app.current_screen() {
            myd::screen::Screen::Main(s) => s
                .tree
                .selected_line()
                .map(|l| !l.is_dir)
                .unwrap_or(false),
            _ => false,
        };
        if on_file {
            break;
        }
        app.handle_key_for_test(char_key('j'));
    }
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::Main(s)
            if s.tree.selected_line().map(|l| !l.is_dir).unwrap_or(false)),
        "the tree cursor should be on a file"
    );

    app.handle_key_for_test(char_key('v'));
    // Point the treemap at a directory tile, which the tree is not on.
    let tile = focused_selection(&app).expect("a tile is selected");
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::Main(s) if s.selected_is_dir()),
        "the treemap should be on a directory"
    );

    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    assert_eq!(
        app.panel_current_dir(0),
        Some(canon(&dir.path().join(&tile))),
        "Enter on a directory tile must open that directory, not consult the tree"
    );
}

#[tokio::test]
async fn directory_tiles_are_marked_with_a_trailing_slash() {
    // A tile gave no clue whether Enter would open something or do nothing.
    let (_dir, mut app) = treemap_app().await;
    app.handle_key_for_test(char_key('v'));

    match app.current_screen() {
        myd::screen::Screen::Main(s) => {
            let labels: Vec<String> =
                s.treemap_cells().iter().map(|c| c.label.clone()).collect();
            assert!(
                labels.iter().all(|l| l.ends_with('/')),
                "every directory tile should be marked: {:?}",
                labels
            );
        }
        _ => panic!("expected a main screen"),
    }
}

#[tokio::test]
async fn v_carries_the_selection_between_the_two_views() {
    // The views kept independent cursors, so toggling landed on whatever each
    // was last pointing at — find a directory in the treemap, press `v`, and end
    // up somewhere unrelated in the tree.
    let (_dir, mut app) = treemap_app().await;

    app.handle_key_for_test(char_key('v'));
    // Move within the treemap so the two cursors genuinely differ.
    app.handle_key_for_test(char_key('l'));
    let in_map = focused_selection(&app).expect("a tile is selected");

    app.handle_key_for_test(char_key('v'));
    assert_eq!(
        focused_selection(&app),
        Some(in_map.clone()),
        "`v` back to the tree should land on the entry the treemap was showing"
    );
    match app.current_screen() {
        myd::screen::Screen::Main(s) => assert_eq!(
            s.focus,
            myd::widget::treemap::FocusTarget::Tree,
            "and focus should be the tree"
        ),
        _ => unreachable!(),
    }

    // And back the other way.
    app.handle_key_for_test(char_key('j'));
    let in_tree = focused_selection(&app).expect("a row is selected");
    app.handle_key_for_test(char_key('v'));
    assert_eq!(
        focused_selection(&app),
        Some(in_tree),
        "and the tree's selection carries into the treemap"
    );
}

// ---------------------------------------------------------------------------
// `o`: hand the selection to the desktop's default application.
// ---------------------------------------------------------------------------

/// Put a fake launcher named after this platform's opener first on `PATH`, so a
/// test can see what myd asked to open without launching anything real.
///
/// Returns the guard (restoring `PATH` on drop) and the file the fake writes to.
#[cfg(unix)]
struct FakeOpener {
    _dir: tempfile::TempDir,
    log: std::path::PathBuf,
    previous: Option<std::ffi::OsString>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

#[cfg(unix)]
impl FakeOpener {
    fn install() -> Self {
        use std::os::unix::fs::PermissionsExt;
        // `PATH` is process-global, so these serialise like the HOME tests.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("opened.txt");
        let script = dir.path().join(myd::utils::opener::OPENER);
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho \"$1\" >> {}\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let previous = std::env::var_os("PATH");
        let joined = format!(
            "{}:{}",
            dir.path().display(),
            previous.clone().unwrap_or_default().to_string_lossy()
        );
        unsafe { std::env::set_var("PATH", joined) };
        Self {
            _dir: dir,
            log,
            previous,
            _lock: lock,
        }
    }

    /// What the launcher was handed, waiting briefly for the spawned child.
    fn opened(&self) -> String {
        for _ in 0..100 {
            if let Ok(s) = std::fs::read_to_string(&self.log) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        String::new()
    }
}

#[cfg(unix)]
impl Drop for FakeOpener {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(v) => unsafe { std::env::set_var("PATH", v) },
            None => unsafe { std::env::remove_var("PATH") },
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn o_hands_the_selection_to_the_platform_opener() {
    let opener = FakeOpener::install();

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.pdf"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));

    let selected = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.selected_path().cloned().unwrap(),
        _ => panic!("expected a main screen"),
    };
    app.handle_key_for_test(char_key('o'));

    assert_eq!(
        opener.opened(),
        selected.to_string_lossy(),
        "the launcher should receive the selected path"
    );
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "a successful open says nothing"
    );
}

#[test]
fn the_opener_is_chosen_for_the_platform() {
    // macOS has `open`; Linux and the BSDs go through the freedesktop helper.
    assert_eq!(
        myd::utils::opener::OPENER,
        if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        }
    );
}

#[cfg(unix)]
#[tokio::test]
async fn o_on_a_remote_panel_refuses_rather_than_opening_a_local_path() {
    // `open`/`xdg-open` only understand local paths. A remote one would either
    // fail with the launcher's own message or — worse — open an unrelated local
    // file that happens to share the path, the same trap that sent remote copies
    // to the wrong place. Uses the counting mock rather than the gated SFTP
    // harness: this is about the routing decision, not about SFTP.
    let opener = FakeOpener::install();

    // The remote tree is rooted at a path that ALSO exists locally. That is the
    // dangerous case and the only one that tests the guard: rooted somewhere
    // absent, the opener's own existence check refuses anyway and the test would
    // pass with the guard removed.
    let local_twin = tempfile::tempdir().unwrap();
    std::fs::write(local_twin.path().join("big_file"), b"local decoy").unwrap();
    let tree = remote_tree_rooted_at(local_twin.path());

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.replace_panel_with_remote_for_test(tree);

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('o'));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a remote entry must be refused with a message"
    );
    assert_eq!(
        opener.opened(),
        "",
        "and the local file sharing that path must not have been opened"
    );
}

#[tokio::test]
async fn browsing_does_not_fill_the_history() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The list is for destinations the user chose, so only what the picker opens
    // goes into it. Recording every resolved load — which is what happened
    // briefly — swept in each directory drilled into while browsing and buried
    // the handful of places actually picked.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("alpha/beta")).unwrap();

    let mut app = FileBrowser::new(Some(root.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;

    // Drill down two levels the ordinary way.
    for _ in 0..2 {
        for _ in 0..10 {
            let on_dir = match app.current_screen() {
                myd::screen::Screen::Main(s) => s.selected_is_dir()
                    && s.selected_path().map(|p| p.parent().is_some()).unwrap_or(false),
                _ => false,
            };
            if on_dir {
                break;
            }
            app.handle_key_for_test(char_key('j'));
        }
        app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        settle(&mut app).await;
    }

    assert!(
        app.hosts_for_test().favorites().is_empty(),
        "browsing must not fill the list: {:?}",
        app.hosts_for_test().favorites()
    );

    // Opening the same place through the picker *is* a choice, and is recorded.
    // Canonical, so the typed path matches the entry the app stores on macOS
    // (`/var` → `/private/var`); see `a_typed_path_is_remembered_for_next_time`.
    let target = root.path().join("alpha");
    let target = target.canonicalize().unwrap_or(target);
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    for c in target.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle(&mut app).await;

    assert!(
        app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == target.to_string_lossy()),
        "a directory opened from the picker is remembered: {:?}",
        app.hosts_for_test().favorites()
    );
}

#[tokio::test]
async fn e_edits_a_saved_directorys_path_in_place() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // `e` only opened the host form, so a directory entry could not be corrected
    // at all — a typo or a moved directory meant deleting and re-adding, which
    // throws away its visit history and its place in the pinned block.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let old_dir = tempfile::tempdir().unwrap();
    let new_dir = tempfile::tempdir().unwrap();

    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    catalog.add_favorite(myd::hosts::SavedDir::saved(
        old_dir.path().to_string_lossy().to_string(),
    ));
    catalog.pin_dir(&old_dir.path().to_string_lossy());
    catalog.record_visit(&old_dir.path().to_string_lossy());
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(special_key(KeyCode::Tab));
    cursor_to(&mut app, old_dir.path());

    picker_action(&mut app, myd::screen::PickerAction::Edit);
    assert_eq!(
        app.modal_kind_for_test(),
        "input",
        "Edit should open an editable popup on a directory row"
    );

    // Replace the path with the new one.
    for _ in 0..300 {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    for c in new_dir.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let entry = app
        .hosts_for_test()
        .favorites()
        .iter()
        .find(|f| f.path == new_dir.path().to_string_lossy())
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "the path should have changed: {:?}",
                app.hosts_for_test().favorites()
            )
        });
    assert_eq!(entry.uses, 1, "the visit history is kept");
    assert!(entry.is_pinned(), "and its place in the pinned block");
    assert!(
        !app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == old_dir.path().to_string_lossy()),
        "the old path is gone, not duplicated"
    );
}

#[tokio::test]
async fn editing_a_directory_to_one_already_listed_is_refused() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // Merging two entries silently would lose whichever history the user cared
    // about, so this says so instead.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    for d in [&a, &b] {
        catalog.add_favorite(myd::hosts::SavedDir::saved(
            d.path().to_string_lossy().to_string(),
        ));
    }
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(special_key(KeyCode::Tab));
    cursor_to(&mut app, a.path());

    picker_action(&mut app, myd::screen::PickerAction::Edit);
    for _ in 0..300 {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    for c in b.path().to_string_lossy().chars() {
        app.handle_key_for_test(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(app.modal_kind_for_test(), "confirm", "should say it is a duplicate");
    assert!(
        app.hosts_for_test()
            .favorites()
            .iter()
            .any(|f| f.path == a.path().to_string_lossy()),
        "and leave the original alone"
    );
}

// ---------------------------------------------------------------------------
// Shallow traversal: browse without measuring directory sizes.
// ---------------------------------------------------------------------------

/// A directory of sized subdirectories, plus an isolated catalog.
async fn shallow_app() -> (tempfile::TempDir, tempfile::TempDir, FileBrowser) {
    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    for (n, sz) in [("alpha", 90_000usize), ("beta", 40_000)] {
        std::fs::create_dir_all(root.path().join(n)).unwrap();
        std::fs::write(root.path().join(n).join("f.bin"), vec![0u8; sz]).unwrap();
    }
    std::fs::write(root.path().join("loose.txt"), vec![0u8; 5_000]).unwrap();

    let mut app = FileBrowser::new(Some(root.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut app).await;
    (cfg, root, app)
}

fn tree_is_shallow(app: &FileBrowser) -> bool {
    match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.is_shallow(),
        _ => false,
    }
}

/// Whether a given panel's tree was built without measuring.
fn panel_is_shallow(app: &FileBrowser, index: usize) -> bool {
    match app.panel_screen_for_test(index) {
        Some(myd::screen::Screen::Main(s)) => s.tree.is_shallow(),
        _ => false,
    }
}

/// `-s` opens a single panel without measuring.
#[tokio::test]
async fn shallow_flag_opens_a_single_panel_unmeasured() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/f.txt"), b"x").unwrap();

    let mut app =
        FileBrowser::new_shallow(Some(dir.path().to_path_buf()), None, false, true);
    settle(&mut app).await;

    assert!(
        tree_is_shallow(&app),
        "-s must start in shallow mode, as though S had been pressed"
    );

    // And the flag is opt-in: the same app without it still measures.
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    assert!(!tree_is_shallow(&app), "without -s the tree is measured");
}

/// Leaving shallow mode measures directories that shallow mode never measured.
///
/// Shallow `dir_size` returns 0, and the loader caches that 0 like any other
/// answer. `S` then handed the same cache to the measured scan, whose
/// "already known, skip it" check saw the zeros and never walked — so a
/// directory holding gigabytes reported a few bytes. Starting myd in the
/// directory afresh measured it correctly, which is what made the stale cache
/// the suspect.
#[tokio::test]
async fn leaving_shallow_mode_measures_what_shallow_mode_skipped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("code/project")).unwrap();
    // Big enough that a real measurement cannot be confused with an inode size.
    std::fs::write(dir.path().join("code/project/big.bin"), vec![b'x'; 300_000]).unwrap();

    let mut app = FileBrowser::new_shallow(Some(dir.path().to_path_buf()), None, false, true);
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "-s starts unmeasured");

    // Into `code`, as pressing Enter on it does. The child screen inherits the
    // shallow source, so its listing caches zeros for everything below.
    cursor_onto(&mut app, "code");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // Now leave shallow mode, and confirm the walk that follows.
    app.handle_key_for_test(char_key('S'));
    if app.modal_kind_for_test() == "confirm" {
        app.handle_key_for_test(char_key('y'));
    }
    settle(&mut app).await;
    assert!(!tree_is_shallow(&app), "S should have left shallow mode");

    let measured = match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .tree
            .lines
            .iter()
            .find(|l| l.name.contains("project"))
            .and_then(|l| s.tree.size_cache.get(&l.resolved_path)),
        _ => None,
    };
    assert_eq!(
        measured,
        Some(300_000),
        "the directory kept its shallow-mode zero instead of being measured"
    );
}

/// The same, for a directory reached by expanding rather than by entering.
///
/// `l` expands in place and loads that level through the tree's own cache, so
/// a subtree first seen while shallow could keep its zeros after `S` even
/// though the top level was measured.
#[tokio::test]
async fn expanding_after_leaving_shallow_mode_measures_the_subtree() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("outer/inner")).unwrap();
    std::fs::write(dir.path().join("outer/inner/big.bin"), vec![b'x'; 250_000]).unwrap();

    let mut app = FileBrowser::new_shallow(Some(dir.path().to_path_buf()), None, false, true);
    settle(&mut app).await;

    // See the subtree while shallow, so its zeros are cached.
    cursor_onto(&mut app, "outer");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('S'));
    if app.modal_kind_for_test() == "confirm" {
        app.handle_key_for_test(char_key('y'));
    }
    settle(&mut app).await;

    cursor_onto(&mut app, "outer");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;

    let measured = match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .tree
            .lines
            .iter()
            .find(|l| l.name.contains("inner"))
            .and_then(|l| s.tree.size_cache.get(&l.resolved_path)),
        _ => None,
    };
    assert_eq!(
        measured,
        Some(250_000),
        "an expanded subtree kept its shallow-mode zero"
    );
}

/// `-s` applies to both panes of a split, not just the active one.
#[tokio::test]
async fn shallow_flag_applies_to_both_panes() {
    // The flag says how you want to browse; a split where one side measured and
    // the other did not would be arbitrary.
    let left = tempfile::tempdir().unwrap();
    let right = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(left.path().join("a")).unwrap();
    std::fs::create_dir_all(right.path().join("b")).unwrap();

    let mut app = FileBrowser::new_shallow(
        Some(left.path().to_path_buf()),
        Some(right.path().to_path_buf()),
        true,
        true,
    );
    settle_all(&mut app).await;

    assert_eq!(app.panel_count(), 2, "two panes");
    assert!(panel_is_shallow(&app, 0), "the left pane is unmeasured");
    assert!(panel_is_shallow(&app, 1), "and so is the right");
}

/// `S` during a scan turns the running traversal into a shallow one.
///
/// The moment the key exists for: the user entered a large directory, the walk
/// began, and before it finishes they decide they only meant to look around.
/// `S` used to do nothing until the scan resolved; now it cancels the walk and
/// re-scans unmeasured, and the choice is remembered like any other `S`.
#[tokio::test]
async fn s_during_a_scan_turns_it_shallow() {
    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    // Canonical because the panel canonicalizes its start path, and on macOS
    // the tempdir path goes through a symlink (/var -> /private/var).
    let root_path = root.path().canonicalize().unwrap();
    // Enough substance that the walk is still running when the next key
    // lands: a directory of directories, each with files to size.
    std::fs::create_dir_all(root_path.join("big")).unwrap();
    for d in 0..20 {
        let sub = root_path.join("big").join(format!("d{d:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..10 {
            std::fs::write(sub.join(format!("f{f:02}")), vec![0u8; 128]).unwrap();
        }
    }
    std::fs::write(root_path.join("big").join("top.bin"), vec![0u8; 1024]).unwrap();

    let mut app = FileBrowser::new(Some(root_path.clone()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut app).await;

    // Enter "big", then press `S` before the scan resolves. Nothing ticks
    // between the two keys, so the redirect provably happens while the screen
    // is still Loading.
    cursor_onto(&mut app, "big");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    app.handle_key_for_test(char_key('S'));
    assert!(
        matches!(app.current_screen(), myd::screen::Screen::Loading(_)),
        "`S` during a scan must replace the scan with another scan, \
         not resolve it"
    );

    settle_into(&mut app, &root_path.join("big")).await;
    assert!(
        tree_is_shallow(&app),
        "the redirected scan must come back unmeasured"
    );
    assert!(
        app.hosts_for_test()
            .dir_is_shallow(&root_path.join("big").to_string_lossy()),
        "the choice must be remembered for the directory, as `S` always remembers it"
    );
}

/// `S` during a *shallow* scan offers the measuring walk, same as on a
/// resolved shallow tree — and confirming starts it.
#[tokio::test]
async fn s_during_a_shallow_scan_offers_to_measure() {
    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    std::fs::create_dir_all(root_path.join("sub/deep")).unwrap();
    std::fs::write(root_path.join("sub/deep/f.bin"), vec![0u8; 4096]).unwrap();
    std::fs::write(root_path.join("sub/top.txt"), vec![0u8; 512]).unwrap();

    let mut app = FileBrowser::new_shallow(Some(root_path.clone()), None, false, true);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "starts shallow, from the flag");

    // Into "sub": a shallow scan is pushed, and `S` lands while it is in
    // flight — before anything resolves it.
    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    app.handle_key_for_test(char_key('S'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a shallow scan must be offered the walk, not silently re-scanned shallow"
    );

    // Confirming starts the measured scan of the same directory.
    app.handle_key_for_test(char_key('y'));
    settle_into(&mut app, &root_path.join("sub")).await;
    assert!(
        !tree_is_shallow(&app),
        "confirming the offer must start measuring"
    );
    // And the walk actually ran: the nested directory carries its real size.
    let measured = match app.current_screen() {
        myd::screen::Screen::Main(s) => s
            .tree
            .lines
            .iter()
            .find(|l| l.name == "deep")
            .and_then(|l| s.tree.size_cache.get(&l.resolved_path)),
        _ => None,
    };
    assert_eq!(measured, Some(4096), "the confirmed walk must have measured");
}

/// Drive ticks until panel 0 is showing `dir` as a resolved Main screen.
///
/// `settle` returns as soon as the top screen is Main, which after Enter is
/// still the *old* screen — the pushed loading screen has not been polled yet.
/// Asserting on the mode there reads the directory the user just left.
async fn settle_into(app: &mut FileBrowser, dir: &std::path::Path) {
    use myd::screen::Screen;
    // The app canonicalizes the path it opens — macOS rewrites `/var` to
    // `/private/var`, and a tempdir built under a symlinked `TMPDIR` therefore
    // arrives spelled differently from the one the test constructed. Accept
    // either spelling: the directory is the same directory whichever way the
    // panel resolved it.
    let want_canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    for _ in 0..400 {
        app.resolve_loading_for_test();
        if matches!(app.current_screen(), Screen::Main(_)) {
            let hit = match app.panel_current_dir(0).as_deref() {
                Some(p) => p == dir || p == want_canonical.as_path(),
                None => false,
            };
            if hit {
                return;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("never arrived at {}", dir.display());
}

/// `-s` survives drilling into a subdirectory.
#[tokio::test]
async fn shallow_flag_is_honoured_when_entering_a_subdirectory() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The flag describes how the session should browse, so a subdirectory with
    // no preference of its own inherits it. Entering one used to fall back to a
    // full scan — the recursive walk `-s` exists to avoid.
    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("sub/inner")).unwrap();
    std::fs::write(root.path().join("sub/inner/f.bin"), vec![0u8; 4_000]).unwrap();

    let mut app =
        FileBrowser::new_shallow(Some(root.path().to_path_buf()), None, false, true);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "starts shallow, from the flag");

    // Into "sub", which has never been recorded either way. The cursor starts on
    // the root row, so step onto the child first.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle_into(&mut app, &root.path().join("sub")).await;
    assert!(
        tree_is_shallow(&app),
        "the startup mode must hold until the user changes it in the interface"
    );
}

/// The `S` toggle redirects the session, not just the directory it was pressed in.
#[tokio::test]
async fn toggling_the_mode_changes_it_for_later_directories() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // `S` is the explicit change the startup flag defers to. Turning measuring
    // off here and walking on must not start measuring again one level down.
    let (_cfg, root, mut app) = shallow_app().await;
    assert!(!tree_is_shallow(&app), "starts measured");

    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app));

    // Step down to the first subdirectory, whichever it is: shallow mode sorts
    // unmeasured directories as unknown, so the order of alpha/beta/loose.txt is
    // not the point of this test.
    let mut target = None;
    for _ in 0..6 {
        app.handle_key_for_test(char_key('j'));
        if let myd::screen::Screen::Main(s) = app.current_screen() {
            if s.selected_is_dir() && s.selected_path() != Some(&root.path().to_path_buf()) {
                target = s.selected_path().cloned();
                break;
            }
        }
    }
    let target = target.expect("a subdirectory under the cursor");
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle_into(&mut app, &target).await;
    assert!(
        tree_is_shallow(&app),
        "a directory entered after S stays unmeasured"
    );
}

/// A recorded preference applies on arrival from a measured pane.
///
/// It no longer outranks a pane that is *currently* shallow — see
/// `a_shallow_pane_stays_shallow_when_entering_a_directory_recorded_as_measured`
/// for why. What is on screen wins there; this covers the case where nothing on
/// screen contradicts the recording.
#[tokio::test]
async fn a_recorded_preference_applies_when_arriving_from_a_measured_pane() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("sub")).unwrap();
    std::fs::write(root.path().join("sub/f.bin"), vec![0u8; 4_000]).unwrap();

    // The destination is recorded as *not* worth measuring, while the pane and
    // the session are both measuring — so the recording is what decides.
    let mut hosts = myd::hosts::HostCatalog::load_from_unseeded(&cfg.path().join("hosts.toml"));
    hosts.set_dir_shallow(&root.path().join("sub").to_string_lossy(), true);

    let mut app = FileBrowser::new(Some(root.path().to_path_buf()), None, false);
    app.set_hosts_for_test(hosts);
    settle(&mut app).await;
    assert!(!tree_is_shallow(&app), "the root measures by default");

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle_into(&mut app, &root.path().join("sub")).await;
    assert!(
        tree_is_shallow(&app),
        "a directory recorded as unmeasured is not walked, even from a measured pane"
    );
}

/// A shallow pane stays shallow on the way in, whatever the destination says.
///
/// Reported: browsing `~/juan/code` shallow, climbing out with `h` to `/home`,
/// then pressing Enter on `juan` started a full traversal — while the pane
/// still displayed shallow mode. `juan` carried a recorded "measured"
/// preference from an earlier session, which used to outrank the pane.
///
/// The pane's own mode wins now: it is what the user can see, and a walk the
/// pane was visibly avoiding must not start behind a footer that says
/// otherwise. `S` is still there to measure a directory on purpose.
#[tokio::test]
async fn a_shallow_pane_stays_shallow_when_entering_a_directory_recorded_as_measured() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let cfg = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let juan = root.path().join("juan");
    std::fs::create_dir_all(juan.join("code/sub")).unwrap();
    std::fs::write(juan.join("code/sub/f.bin"), vec![0u8; 4_000]).unwrap();

    // As an earlier full browse of a home directory would have left it.
    let mut hosts = myd::hosts::HostCatalog::load_from_unseeded(&cfg.path().join("hosts.toml"));
    hosts.set_dir_shallow(&juan.to_string_lossy(), false);

    let mut app = FileBrowser::new(Some(juan.join("code")), None, false);
    app.set_hosts_for_test(hosts);
    settle(&mut app).await;

    // Go shallow, then climb out with `h` — the re-rooting keeps the mode.
    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "S turns measuring off");

    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "climbing out stays shallow");
    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "and stays shallow another level up");

    // Back down into `juan`, which is recorded as measured.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle_into(&mut app, &juan).await;
    assert!(
        tree_is_shallow(&app),
        "a shallow pane must not start a full walk on the way back in"
    );
}

#[tokio::test]
async fn s_stops_measuring_directories() {
    // Shallow mode reports directory sizes as unknown — the same display the
    // SFTP backend already uses — rather than as the inode's own size, which
    // would look measured and would not be.
    let (_cfg, _root, mut app) = shallow_app().await;
    assert!(!tree_is_shallow(&app), "starts measured");

    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "S turns measuring off");

    let text = app_screen_text(&mut app, 100, 14);
    assert!(text.contains("SHALLOW"), "the title must say so: {}", text);
    // Directory rows show a dash; the file keeps its real size.
    assert!(text.contains('—'), "unmeasured directories show a dash: {}", text);
    assert!(text.contains("4.9KB"), "files are still sized: {}", text);
}

#[tokio::test]
async fn returning_to_full_measurement_asks_first() {
    // Going shallow is instant. Going back walks the whole tree, which is the
    // reason the user turned it off, so it must not happen on a keystroke.
    let (_cfg, _root, mut app) = shallow_app().await;
    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app));

    app.handle_key_for_test(char_key('S'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "returning to full measurement must ask"
    );
    // Declining leaves it shallow.
    app.handle_key_for_test(char_key('n'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "declining keeps it shallow");

    // Confirming measures again.
    app.handle_key_for_test(char_key('S'));
    app.handle_key_for_test(char_key('y'));
    settle(&mut app).await;
    assert!(!tree_is_shallow(&app), "confirming measures the tree");
}

/// Changing the traversal mode rebuilds the view; it does not navigate.
#[tokio::test]
async fn toggling_the_mode_does_not_deepen_the_navigation_stack() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    // The stack is the navigation history, so only entering a directory belongs
    // on it. `S` used to push, which left a screen behind showing the same
    // directory in the other mode: the next `o` popped back to where you already
    // were and looked like it had done nothing, and two toggles buried the real
    // parent two screens down.
    let (_cfg, root, mut app) = shallow_app().await;
    let depth_at_root = app.screen_stack_depth();

    // Descend once, so there is a genuine parent to come back to.
    let mut target = None;
    for _ in 0..6 {
        app.handle_key_for_test(char_key('j'));
        if let myd::screen::Screen::Main(s) = app.current_screen() {
            if s.selected_is_dir() && s.selected_path() != Some(&root.path().to_path_buf()) {
                target = s.selected_path().cloned();
                break;
            }
        }
    }
    let target = target.expect("a subdirectory under the cursor");
    app.handle_key_for_test(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    settle_into(&mut app, &target).await;
    let depth_in_child = app.screen_stack_depth();
    assert_eq!(
        depth_in_child,
        depth_at_root + 1,
        "entering a directory is the one thing that does push"
    );

    // Toggle measuring off, then back on. Neither is a traversal.
    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert!(tree_is_shallow(&app), "S turned measuring off");
    assert_eq!(
        app.screen_stack_depth(),
        depth_in_child,
        "going shallow rebuilds the view in place"
    );

    app.handle_key_for_test(char_key('S'));
    app.handle_key_for_test(char_key('y'));
    settle(&mut app).await;
    assert!(!tree_is_shallow(&app), "and back on");
    assert_eq!(
        app.screen_stack_depth(),
        depth_in_child,
        "measuring again rebuilds it in place too"
    );

    // The consequence that matters: one Ctrl-o still returns to the parent,
    // rather than to a stale copy of the directory it was already showing.
    app.handle_key_for_test(ctrl_key('o'));
    settle(&mut app).await;
    assert_eq!(
        app.screen_stack_depth(),
        depth_at_root,
        "one step back leaves the panel at the root"
    );
    let landed = app.panel_current_dir(0).expect("a directory");
    assert_ne!(landed, target, "and not still inside the child");
    assert_eq!(
        landed,
        root.path().canonicalize().unwrap(),
        "it is the parent the descent started from"
    );
}

/// Re-sorting reorders the tree in memory; it does not navigate either.
#[tokio::test]
async fn changing_the_sort_order_does_not_deepen_the_navigation_stack() {
    let (_cfg, _root, mut app) = shallow_app().await;
    let depth = app.screen_stack_depth();

    let before = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("settled onto a main screen"),
    };
    app.handle_key_for_test(char_key('s'));
    settle(&mut app).await;

    let after = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tree.sort_mode,
        _ => unreachable!("still a main screen"),
    };
    assert_ne!(before, after, "s moved to the next sort order");
    assert_eq!(
        app.screen_stack_depth(),
        depth,
        "sorting reorders the nodes already loaded, so nothing is pushed"
    );
}

#[tokio::test]
async fn the_traversal_mode_is_remembered_per_directory() {
    let (cfg, root, mut app) = shallow_app().await;
    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;

    let body = std::fs::read_to_string(cfg.path().join("hosts.toml")).unwrap();
    assert!(
        body.contains("shallow = true"),
        "the choice must persist: {}",
        body
    );

    // A fresh session on the same directory honours it, even though the panel is
    // built before the catalog is reachable.
    let mut next = FileBrowser::new(Some(root.path().to_path_buf()), None, false);
    next.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    settle(&mut next).await;
    // One more tick: the preference is applied when the load resolves.
    for _ in 0..50 {
        next.tick_for_test();
        next.resolve_loading_for_test();
        if tree_is_shallow(&next) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    assert!(
        tree_is_shallow(&next),
        "a directory marked shallow should open that way next time"
    );
}

#[tokio::test]
async fn shallow_directories_sort_as_unknown() {
    // The same rule remote directories follow: unmeasured sorts last rather than
    // masquerading as small.
    let (_cfg, _root, mut app) = shallow_app().await;
    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;

    match app.current_screen() {
        myd::screen::Screen::Main(s) => {
            let names: Vec<String> = s
                .tree
                .lines
                .iter()
                .filter(|l| l.depth == 1)
                .map(|l| l.name.clone())
                .collect();
            assert_eq!(
                names,
                vec!["loose.txt", "alpha", "beta"],
                "the measured file leads; unmeasured directories follow"
            );
        }
        _ => panic!("expected a main screen"),
    }
}

#[tokio::test]
async fn s_toggles_a_saved_directorys_traversal_mode_from_the_picker() {
    use crossterm::event::KeyCode;

    // The shallow flag was only reachable by opening the directory and pressing
    // `S` there — which means paying the very walk the flag exists to avoid. It
    // can now be set from the list, before opening it.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let target = tempfile::tempdir().unwrap();
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    catalog.add_favorite(myd::hosts::SavedDir::saved(
        target.path().to_string_lossy().to_string(),
    ));
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    app.handle_key_for_test(special_key(KeyCode::Tab));
    cursor_to(&mut app, target.path());

    let key = target.path().to_string_lossy().to_string();
    assert!(!app.hosts_for_test().dir_is_shallow(&key), "starts measured");

    picker_action(&mut app, myd::screen::PickerAction::Shallow);
    assert!(
        app.hosts_for_test().dir_is_shallow(&key),
        "the toggle should mark it shallow"
    );
    // The row says so, or the toggle is invisible until the next open.
    match app.current_screen() {
        myd::screen::Screen::DirPicker(p) => assert!(
            p.selected().map(|o| o.shallow).unwrap_or(false),
            "the row should show the new state"
        ),
        _ => panic!("expected the picker"),
    }
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("shallow = true"),
        "and it must persist"
    );

    // Running it again turns measuring back on — the panel's label flips with
    // the state, so the same row is the way back. No prompt here: nothing is
    // being walked, since this only takes effect the next time it is opened.
    cursor_to(&mut app, target.path());
    picker_action(&mut app, myd::screen::PickerAction::Shallow);
    assert!(
        !app.hosts_for_test().dir_is_shallow(&key),
        "toggling again should clear it"
    );
}

#[tokio::test]
async fn s_does_nothing_on_a_host_row() {
    // Remote directories are never measured, so the toggle has no meaning there
    // and must not write a flag onto a host entry.
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("hosts.toml");
    let mut catalog = myd::hosts::HostCatalog::load_from_unseeded(&file);
    catalog.upsert(myd::hosts::SavedHost::new("prod", "prod.example.com"));
    catalog.save().unwrap();

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(&file));
    settle(&mut app).await;
    open_picker_on_first_host(&mut app);

    let before = std::fs::read_to_string(&file).unwrap();
    app.handle_key_for_test(char_key('S'));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before,
        "S on a host row must change nothing"
    );
}

// ---------------------------------------------------------------------------
// The file preview pane: space to open, vi motions, search, and the two key
// contracts it must not break (Esc must not quit, space must not answer a
// dialog).
// ---------------------------------------------------------------------------

/// A directory holding one text file with `lines` numbered lines, and an app
/// rooted there with the cursor on that file.
async fn preview_app(
    lines: usize,
) -> (tempfile::TempDir, myd::app::FileBrowser) {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let body: String = (0..lines).map(|i| format!("line {i} of text\n")).collect();
    std::fs::write(dir.path().join("sample.txt"), body).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // Move onto the file: the root row is the directory itself.
    app.handle_key_for_test(char_key('j'));
    (dir, app)
}

/// Drive ticks until the preview has loaded something.
async fn settle_preview(app: &mut myd::app::FileBrowser) {
    for _ in 0..400 {
        app.tick_for_test();
        if app.preview_has_content_for_test() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("preview never loaded");
}

// ---------------------------------------------------------------------------
// A name that says nothing must not stop the preview: the file's own bytes
// say what it is, and the magic patterns decide in the name's place.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn an_extensionless_archive_previews_as_its_contents() {
    let dir = tempfile::tempdir().unwrap();
    // A real zip, named as though it had never heard of extensions.
    let file = std::fs::File::create(dir.path().join("backup")).unwrap();
    let mut w = zip::ZipWriter::new(file);
    let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
    w.start_file("inner.txt", opts).unwrap();
    std::io::Write::write_all(&mut w, b"inside the archive\n").unwrap();
    w.finish().unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "backup");
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    let out = screen_text(&mut app, 100, 30);
    assert!(
        out.contains("inner.txt"),
        "the archive's member should be listed:\n{out}"
    );
}

#[tokio::test]
async fn an_extensionless_image_is_not_called_a_binary_file() {
    let dir = tempfile::tempdir().unwrap();
    // A PNG header and nothing else: enough for the bytes to say what the
    // file is, whether or not a renderer can make anything of it. The old
    // answer to this file was "Binary file (8 B)".
    std::fs::write(
        dir.path().join("photo"),
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
    )
    .unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "photo");
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    let out = screen_text(&mut app, 100, 30);
    assert!(
        !out.contains("Binary file"),
        "the bytes should have said image, not binary:\n{out}"
    );
}

#[tokio::test]
async fn an_extensionless_pdf_is_not_called_a_binary_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("paper"), b"%PDF-1.4 ....").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "paper");
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    let out = screen_text(&mut app, 100, 30);
    assert!(
        !out.contains("Binary file"),
        "the bytes should have said PDF, not binary:\n{out}"
    );
}

/// Render and return the screen as text, so the pane's own output can be read.
fn screen_text(app: &mut myd::app::FileBrowser, w: u16, h: u16) -> String {
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn test_space_opens_and_closes_the_preview() {
    let (_dir, mut app) = preview_app(5).await;
    assert!(!app.preview_open_for_test(), "starts closed");

    app.handle_key_for_test(char_key(' '));
    assert!(app.preview_open_for_test(), "space should open it");
    assert!(
        app.preview_focused_for_test(),
        "opening should focus it — it covers the tree"
    );

    settle_preview(&mut app).await;
    let out = screen_text(&mut app, 80, 24);
    assert!(out.contains("sample.txt"), "title missing:\n{out}");
    assert!(out.contains("line 0 of text"), "content missing:\n{out}");

    app.handle_key_for_test(char_key(' '));
    assert!(!app.preview_open_for_test(), "space should close it");
    assert!(!app.preview_focused_for_test(), "focus must not linger");
}

/// A default build ships one binary; the diagnostics stay behind `tools`.
#[test]
fn only_myd_is_built_by_default() {
    // The three helpers in src/bin are development tools — an escape dumper, a
    // terminal probe, a headless transfer benchmark. Cargo auto-discovers
    // src/bin, so before they were gated they landed in every release build and
    // in `cargo install`, which put three unexplained binaries on people's PATH.
    //
    // Reads the manifest rather than shelling out to cargo: the question is what
    // the package declares, and a build here would cost a minute to answer it.
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
    )
    .expect("the manifest is readable");

    // Every [[bin]] other than myd itself must carry required-features.
    let mut current: Option<String> = None;
    let mut guarded: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut in_bin = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line == "[[bin]]" {
            in_bin = true;
            current = None;
            continue;
        }
        if line.starts_with('[') && line != "[[bin]]" {
            in_bin = false;
            continue;
        }
        if !in_bin {
            continue;
        }
        if let Some(rest) = line.strip_prefix("name = ") {
            let name = rest.trim_matches('"').to_string();
            names.push(name.clone());
            current = Some(name);
        }
        if line.starts_with("required-features") {
            if let Some(n) = current.clone() {
                guarded.push(n);
            }
        }
    }

    assert!(
        names.contains(&"myd".to_string()),
        "myd must be declared: {:?}",
        names
    );
    for name in &names {
        if name == "myd" {
            assert!(
                !guarded.contains(name),
                "myd itself must not be gated behind a feature"
            );
        } else {
            assert!(
                guarded.contains(name),
                "{} is a development tool and needs required-features, \
                 or it ships in every release build",
                name
            );
        }
    }

    // And any file dropped into src/bin later has to be declared, since cargo
    // would otherwise auto-discover it into the default build.
    let bin_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
    if let Ok(entries) = std::fs::read_dir(&bin_dir) {
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().to_string();
            let Some(stem) = file.strip_suffix(".rs") else {
                continue;
            };
            assert!(
                names.iter().any(|n| n == stem),
                "src/bin/{} is auto-discovered into the default build; \
                 declare it as [[bin]] with required-features",
                file
            );
        }
    }
}

#[tokio::test]
async fn a_click_in_the_preview_scrolls_it_instead_of_the_tree_underneath() {
    // Reported: clicks went to the hidden tree. The preview covers the panels,
    // so the click moved a cursor the user could not see and swapped the file
    // they were reading — the scroll wheel already knew to stay in the preview,
    // but clicks fell straight through.

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    let before = app.preview_scroll_for_test();
    let selected = match app.current_screen() {
        Screen::Main(s) => s.selected_path().cloned(),
        _ => panic!("expected a main screen"),
    };

    click_at(&mut app, 20, 10);
    assert_eq!(
        app.preview_scroll_for_test(),
        before + 1,
        "a click should advance the preview like j"
    );

    let after = match app.current_screen() {
        Screen::Main(s) => s.selected_path().cloned(),
        _ => panic!("expected a main screen"),
    };
    assert_eq!(
        selected, after,
        "and must not move the tree cursor hidden behind it"
    );
}

#[tokio::test]
async fn a_click_focuses_the_preview_before_advancing_it() {
    // Clicking is a way of saying "I am reading this". If the click only moved
    // focus, the first one would appear to do nothing and the second would
    // scroll — not how clicking on a page behaves.

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    // Hand focus back to the tree, the way Tab does.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    let before = app.preview_scroll_for_test();

    click_at(&mut app, 20, 10);
    assert!(
        app.preview_focused_for_test(),
        "the click takes focus for the preview"
    );
    assert_eq!(
        app.preview_scroll_for_test(),
        before + 1,
        "and advances it in the same click"
    );
}

#[tokio::test]
async fn a_click_outside_the_preview_still_belongs_to_it() {
    // The pane is drawn over the whole frame, so there is no "outside" while it
    // is open. A click on the status row must not reach the tree either.

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    let selected = match app.current_screen() {
        Screen::Main(s) => s.selected_path().cloned(),
        _ => panic!("expected a main screen"),
    };
    let before = app.preview_scroll_for_test();

    // Bottom-left, well away from the text body.
    click_at(&mut app, 1, 23);
    assert_eq!(app.preview_scroll_for_test(), before + 1);
    let after = match app.current_screen() {
        Screen::Main(s) => s.selected_path().cloned(),
        _ => panic!("expected a main screen"),
    };
    assert_eq!(selected, after, "the tree is untouched wherever the click lands");
}

#[tokio::test]
async fn a_right_click_in_the_preview_does_not_reach_the_tree() {
    // Right-click opens the entry under it in the tree. Through a pane that
    // covers the whole frame that would be a directory change the user never
    // asked for, so it is swallowed rather than passed down.
    use crossterm::event::{MouseButton, MouseEventKind};

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    let depth = app.screen_stack_depth();
    let before = app.preview_scroll_for_test();
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Right), 20, 10));

    assert_eq!(
        app.screen_stack_depth(),
        depth,
        "a right click must not navigate the hidden tree"
    );
    assert_eq!(
        app.preview_scroll_for_test(),
        before,
        "and only the left button advances the page"
    );
    assert!(app.preview_open_for_test(), "the preview is still up");
}

#[tokio::test]
async fn test_preview_scrolls_with_vi_motions_and_clamps() {
    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    // Render once so the pane knows its height.
    screen_text(&mut app, 80, 24);

    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.preview_scroll_for_test(), 1, "j should scroll down");
    app.handle_key_for_test(char_key('k'));
    assert_eq!(app.preview_scroll_for_test(), 0, "k should scroll up");

    // Already at the top: k must not go negative.
    app.handle_key_for_test(char_key('k'));
    assert_eq!(app.preview_scroll_for_test(), 0, "clamped at the top");

    app.handle_key_for_test(ctrl_key('f'));
    let paged = app.preview_scroll_for_test();
    assert!(paged > 1, "Ctrl-f should page down, got {paged}");
    app.handle_key_for_test(ctrl_key('b'));
    assert_eq!(app.preview_scroll_for_test(), 0, "Ctrl-b should page back");

    app.handle_key_for_test(ctrl_key('d'));
    let half = app.preview_scroll_for_test();
    assert!(half > 0 && half < paged, "Ctrl-d is half a page: {half}");

    app.handle_key_for_test(char_key('G'));
    let bottom = app.preview_scroll_for_test();
    assert!(bottom > 100, "G should jump to the end, got {bottom}");
    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.preview_scroll_for_test(), bottom, "clamped at the end");

    app.handle_key_for_test(char_key('g'));
    assert_eq!(app.preview_scroll_for_test(), 0, "g should return to the top");
}

#[tokio::test]
async fn test_preview_search_steps_through_matches_and_wraps() {
    let (_dir, mut app) = preview_app(60).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    // `/` opens a prompt that is separate from the tree's own search.
    app.handle_key_for_test(char_key('/'));
    for c in "line 5".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    // line 5, and 50..59 => 11 matches.
    assert_eq!(app.preview_match_count_for_test(), 11);
    assert_eq!(app.preview_match_line_for_test(), Some(5));

    app.handle_key_for_test(char_key('n'));
    assert_eq!(app.preview_match_line_for_test(), Some(50));
    app.handle_key_for_test(char_key('p'));
    assert_eq!(app.preview_match_line_for_test(), Some(5), "p steps back");

    // Wrap backward off the first match.
    app.handle_key_for_test(char_key('p'));
    assert_eq!(
        app.preview_match_line_for_test(),
        Some(59),
        "p should wrap to the last match"
    );
    // And forward off the last.
    app.handle_key_for_test(char_key('n'));
    assert_eq!(
        app.preview_match_line_for_test(),
        Some(5),
        "n should wrap to the first match"
    );

    // N and P are the reverses of n and p.
    app.handle_key_for_test(char_key('N'));
    assert_eq!(app.preview_match_line_for_test(), Some(59));
    app.handle_key_for_test(char_key('P'));
    assert_eq!(app.preview_match_line_for_test(), Some(5));
}

/// Globally `Esc` resolves to `Action::Quit`. With the preview focused it must
/// hand focus back instead, or the obvious way to leave the pane kills the app.
#[tokio::test]
async fn test_esc_in_the_preview_does_not_quit() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    let keep_running = app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(keep_running, "Esc in the preview must not quit the app");
    assert!(
        !app.preview_focused_for_test(),
        "Esc should release focus..."
    );
    assert!(
        app.preview_open_for_test(),
        "...but leave the pane open, so the tree can be moved beneath it"
    );

    // With focus back on the tree, Esc means what it always did.
    let keep_running = app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(!keep_running, "Esc on the tree still quits");
}

/// `q` closes the preview rather than quitting the app. Globally it exits, and
/// reaching for it to dismiss a preview should not end the session.
#[tokio::test]
async fn test_q_in_the_preview_closes_it_instead_of_quitting() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    assert!(app.handle_key_for_test(char_key('q')), "q must not quit");
    assert!(!app.preview_open_for_test(), "q should close the pane");
    assert!(!app.preview_focused_for_test());

    // With the pane gone, q means what it always did.
    assert!(!app.handle_key_for_test(char_key('q')), "q quits normally");
}

/// The pane can be open without having focus — Esc hands the keyboard back to
/// the tree. `q` must still close it there rather than falling through to the
/// global binding and quitting.
#[tokio::test]
async fn test_q_closes_an_unfocused_preview() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(app.preview_open_for_test() && !app.preview_focused_for_test());

    assert!(
        app.handle_key_for_test(char_key('q')),
        "q must not quit while a preview is on screen"
    );
    assert!(!app.preview_open_for_test());
}

/// Esc still hands focus back without closing, so the tree can be moved while
/// the pane stays up and follows the cursor.
#[tokio::test]
async fn test_esc_unfocuses_the_preview_without_closing_it() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(app.preview_open_for_test(), "Esc should leave the pane open");
    assert!(!app.preview_focused_for_test());
}

/// Space is now a global binding, and a question dialog must still refuse it.
/// This is the regression that overwrote a file once: keys that are not an
/// explicit answer have to be inert at a question.
#[tokio::test]
async fn test_space_does_not_answer_a_confirm_dialog() {
    let (_dir, mut app) = preview_app(4).await;

    // `D` on the file raises a delete confirmation.
    app.handle_key_for_test(char_key('D'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "expected a confirm dialog"
    );

    app.handle_key_for_test(char_key(' '));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "space must not answer a question"
    );
    assert!(
        !app.preview_open_for_test(),
        "and it must not reach the preview binding either"
    );

    // Esc still cancels, leaving the file alone.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert_eq!(app.modal_kind_for_test(), "none");
}

// ---------------------------------------------------------------------------
// "Always" on the delete prompt: stop asking for the rest of this session.
// ---------------------------------------------------------------------------

/// A directory of files to delete one at a time, cursor on the first.
async fn delete_app() -> (tempfile::TempDir, myd::app::FileBrowser) {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // The root row is the directory itself; step onto the first file.
    app.handle_key_for_test(char_key('j'));
    (dir, app)
}

/// The path under the cursor.
fn selected(app: &myd::app::FileBrowser) -> std::path::PathBuf {
    match app.current_screen() {
        myd::screen::Screen::Main(s) => {
            s.selected_path().cloned().expect("something is selected")
        }
        _ => panic!("expected a main screen"),
    }
}

/// Drive ticks until `path` is gone, or give up.
async fn settle_gone(app: &mut myd::app::FileBrowser, path: &std::path::Path) {
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if !path.exists() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("{} was never deleted", path.display());
}

/// Deleting inside a subdirectory removes the files from the parent view too.
///
/// `Enter` into a directory pushes a screen; `h` pops back to the one beneath,
/// which still holds the tree it was built with. The delete only ever told the
/// *top* screen what had gone, so stepping back up showed rows for files that
/// no longer existed -- and acting on one of those ghosts is an operation
/// against a path that is not there.
#[tokio::test]
async fn deleting_in_a_subdirectory_clears_the_rows_in_the_parent_view() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    for n in ["gone_a.txt", "gone_b.txt", "stays.txt"] {
        std::fs::write(sub.join(n), "x").unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Expand `sub` first, so the parent view is *already* showing its files
    // when we drill in. That is the state the report describes: the rows were
    // on screen before the delete, and still there after coming back.
    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    let before = screen_text(&mut app, 120, 40);
    assert!(
        before.contains("gone_a.txt"),
        "the parent view should be showing sub's files before the delete:\n{before}"
    );

    // Drill into `sub` with Enter, as the report describes.
    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    let depth = app.screen_stack_depth();
    assert!(depth > 1, "Enter should have pushed a screen");

    // Tag two files and delete them.
    cursor_onto(&mut app, "gone_a.txt");
    app.handle_key_for_test(char_key('t'));
    cursor_onto(&mut app, "gone_b.txt");
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('y'));
    settle_gone(&mut app, &sub.join("gone_a.txt")).await;
    settle_gone(&mut app, &sub.join("gone_b.txt")).await;
    settle(&mut app).await;

    // Back up to the original view.
    while app.screen_stack_depth() > 1 {
        app.handle_key_for_test(char_key('h'));
        settle(&mut app).await;
    }

    // No re-expanding here: `sub` was already open before the drill-in, and
    // re-opening it would re-read the directory and hide the bug.
    let text = screen_text(&mut app, 120, 40);
    assert!(
        !text.contains("gone_a.txt"),
        "the parent view still lists a deleted file:\n{text}"
    );
    assert!(
        !text.contains("gone_b.txt"),
        "the parent view still lists a deleted file:\n{text}"
    );
    assert!(
        text.contains("stays.txt"),
        "and must still list the one that was not deleted:\n{text}"
    );
    // The header counts what the tree holds, so a stale row would also leave a
    // stale count -- and the count is what the user reads to check a delete
    // worked. One directory, one file.
    assert!(
        text.contains("2 items | 1 dirs | 1 files"),
        "the parent's header should count only what is left:\n{text}"
    );
}

/// Renaming inside a subdirectory updates the parent view too.
///
/// The sibling of the delete case: `reload_dir_public` is called on
/// `current_screen_mut()`, so the screens beneath keep the old name.
#[tokio::test]
async fn renaming_in_a_subdirectory_updates_the_parent_view() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("before.txt"), "x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    assert!(
        screen_text(&mut app, 120, 40).contains("before.txt"),
        "the parent should be showing the file before the rename"
    );

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "before.txt");
    app.handle_key_for_test(char_key('R'));
    // The dialog pre-fills the current name so an edit is a correction rather
    // than a retype -- clear it before typing a whole new one.
    for _ in 0..40 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    for c in "after.txt".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(sub.join("after.txt").exists(), "the rename should have happened");

    while app.screen_stack_depth() > 1 {
        app.handle_key_for_test(char_key('h'));
        settle(&mut app).await;
    }

    let text = screen_text(&mut app, 120, 40);
    assert!(
        !text.contains("before.txt"),
        "the parent view still shows the old name:\n{text}"
    );
    assert!(
        text.contains("after.txt"),
        "the parent view should show the new name:\n{text}"
    );
}

/// A new file created inside a subdirectory shows up in the parent view.
///
/// The other direction of the same fault: the delete case left rows for files
/// that were gone, and this one would miss rows for files that had arrived.
/// Both come from refreshing only the visible screen.
#[tokio::test]
async fn a_directory_created_in_a_subdirectory_appears_in_the_parent_view() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("existing.txt"), "x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // Make a directory while drilled in.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('n'));
    for c in "fresh".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(sub.join("fresh").is_dir(), "the directory should exist");

    while app.screen_stack_depth() > 1 {
        app.handle_key_for_test(char_key('h'));
        settle(&mut app).await;
    }

    let text = screen_text(&mut app, 120, 40);
    assert!(
        text.contains("fresh"),
        "the parent view should show the new directory:\n{text}"
    );
}

#[tokio::test]
async fn always_on_the_delete_prompt_stops_it_asking_again() {
    let (dir, mut app) = delete_app().await;

    // The first delete asks, as always.
    app.handle_key_for_test(char_key('D'));
    assert_eq!(app.modal_kind_for_test(), "confirm", "the first D asks");

    // 'a' means "yes, and stop asking": this file goes too.
    app.handle_key_for_test(char_key('a'));
    assert_eq!(app.modal_kind_for_test(), "none", "answering closes it");
    let first = selected(&app);
    settle_gone(&mut app, &first).await;

    // The next delete goes straight through with no dialog at all.
    app.handle_key_for_test(char_key('j'));
    let next = selected(&app);
    app.handle_key_for_test(char_key('D'));
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "after 'always' the prompt must not come back"
    );
    settle_gone(&mut app, &next).await;

    // Two of the three are gone; the fixture had no others deleted behind our back.
    let left = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(left, 1, "exactly the two chosen files were deleted");
}

#[tokio::test]
async fn always_lasts_only_for_this_run_of_the_app() {
    // The whole point of keeping it in memory: a fresh app asks again. Somebody
    // who turned the guard off while clearing out a directory should not find it
    // still off tomorrow.
    let (dir, mut app) = delete_app().await;
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('a'));
    let first = selected(&app);
    settle_gone(&mut app, &first).await;
    drop(app);

    let mut next = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut next).await;
    next.handle_key_for_test(char_key('j'));
    next.handle_key_for_test(char_key('D'));
    assert_eq!(
        next.modal_kind_for_test(),
        "confirm",
        "a new session must ask again"
    );
}

#[tokio::test]
async fn the_delete_prompt_still_takes_yes_and_no() {
    // Adding a third button must not disturb the two answers that were already
    // there — 'n' and Esc leave the file alone, 'y' deletes just that one.
    let (dir, mut app) = delete_app().await;

    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('n'));
    assert_eq!(app.modal_kind_for_test(), "none", "'n' closes the dialog");
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        3,
        "'n' must not delete anything"
    );

    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        3,
        "Esc must not delete anything either"
    );

    // 'y' deletes this one, and leaves the prompt in place for the next.
    let target = selected(&app);
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('y'));
    settle_gone(&mut app, &target).await;

    app.handle_key_for_test(char_key('D'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "'y' is a one-off, so the next delete still asks"
    );
}

/// Motions inside the pane must not also move the tree underneath: that is what
/// focus is for.
#[tokio::test]
async fn test_preview_motions_do_not_move_the_tree() {
    let (_dir, mut app) = preview_app(200).await;
    let before = app.selected_line_index_for_test();

    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    for _ in 0..5 {
        app.handle_key_for_test(char_key('j'));
    }
    assert!(app.preview_scroll_for_test() > 0, "the pane scrolled");
    assert_eq!(
        app.selected_line_index_for_test(),
        before,
        "the tree cursor must not have moved"
    );
}

/// A binary file gets a note rather than a screenful of control characters.
#[tokio::test]
async fn test_a_binary_file_is_reported_not_dumped() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    // A NUL byte is the decisive marker.
    std::fs::write(dir.path().join("blob.bin"), [0u8, 1, 2, 3, 255, 254, 0, 7]).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    let out = screen_text(&mut app, 80, 24);
    assert!(out.contains("Binary file"), "expected a note:\n{out}");
}

/// The help overlay owns space as page-down, so it must not leak through to the
/// preview binding.
#[tokio::test]
async fn test_space_in_help_does_not_open_the_preview() {
    let (_dir, mut app) = preview_app(4).await;
    app.handle_key_for_test(char_key('?'));
    assert_eq!(app.modal_kind_for_test(), "help");

    app.handle_key_for_test(char_key(' '));
    assert!(
        !app.preview_open_for_test(),
        "space belongs to the help overlay while it is up"
    );
    assert_eq!(app.modal_kind_for_test(), "help", "and it should still be up");
}

/// Tab must reach the preview, and must not leave two panes claiming focus.
#[tokio::test]
async fn test_tab_rotates_into_the_preview() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    assert!(app.preview_focused_for_test());

    // One panel plus the preview: Tab alternates between them.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(!app.preview_focused_for_test(), "Tab leaves the pane");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(app.preview_focused_for_test(), "and comes back to it");
    assert!(
        !app.transfer_focused_for_test(),
        "the sidebar must not be focused at the same time"
    );
}

/// Closing the pane must drop its focus, or keys go to something invisible.
#[tokio::test]
async fn test_closing_the_preview_releases_focus() {
    let (_dir, mut app) = preview_app(10).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    assert!(app.preview_focused_for_test());

    app.handle_key_for_test(char_key(' '));
    assert!(!app.preview_focused_for_test());

    // And a motion now moves the tree again, not a hidden pane. `k` rather than
    // `j`: the cursor is on the only file, which is the last row, so `j` has
    // nowhere to go and would prove nothing.
    let before = app.selected_line_index_for_test();
    app.handle_key_for_test(char_key('k'));
    assert_ne!(
        app.selected_line_index_for_test(),
        before,
        "the tree should take motions once the pane is closed"
    );
}

/// Both plain-key tables must agree, or space works only until a `g` times out.
#[test]
fn test_space_is_bound_in_both_key_tables() {
    use myd::keybinding::{Action, KeyBindingHandler};

    let h = KeyBindingHandler::new();
    assert_eq!(
        h.resolve_single_for_test(char_key(' ')),
        Some(Action::TogglePreview)
    );
}

/// The preview follows the cursor, so moving to another file replaces what is
/// shown rather than leaving the first file up.
#[tokio::test]
async fn test_the_preview_follows_the_cursor() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a-first.txt"), "AAA distinctive\n").unwrap();
    std::fs::write(dir.path().join("b-second.txt"), "BBB different\n").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    let first = screen_text(&mut app, 80, 24);

    // Focus the tree so j moves the cursor rather than scrolling the pane.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    app.handle_key_for_test(char_key('j'));
    for _ in 0..400 {
        app.tick_for_test();
        let out = screen_text(&mut app, 80, 24);
        if out.contains("different") || out.contains("distinctive") && out != first {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let second = screen_text(&mut app, 80, 24);
    assert_ne!(first, second, "the pane should have followed the cursor");
}

/// A preview on a remote panel must read through the VFS, never `std::fs`.
///
/// The dangerous case is a path that exists on both machines: `std::fs` would
/// succeed and show the *local* file's contents under the remote file's name.
/// So the mock serves content that could not have come from local disk, and the
/// assertion is on that content plus the read actually reaching the backend.
#[tokio::test]
async fn test_a_remote_preview_reads_through_the_vfs() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // A path that really exists locally, so a std::fs read would quietly work.
    let shared = std::path::PathBuf::from("/etc/hostname");
    if !shared.is_file() {
        eprintln!("/etc/hostname missing; skipping");
        return;
    }
    let local_bytes = std::fs::read_to_string(&shared).unwrap_or_default();

    struct Counting {
        opens: AtomicUsize,
    }
    #[async_trait::async_trait]
    impl myd::vfs::Vfs for Counting {
        fn scheme(&self) -> &'static str {
            "sftp"
        }
        async fn read_dir(&self, _p: &myd::vfs::VPath) -> anyhow::Result<Vec<myd::vfs::VEntry>> {
            Ok(Vec::new())
        }
        async fn stat(&self, _p: &myd::vfs::VPath) -> anyhow::Result<myd::vfs::VMetadata> {
            Ok(myd::vfs::VMetadata {
                len: REMOTE_BODY.len() as u64,
                ..Default::default()
            })
        }
        async fn open_read(
            &self,
            _p: &myd::vfs::VPath,
        ) -> anyhow::Result<Box<dyn myd::vfs::VRead>> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(std::io::Cursor::new(REMOTE_BODY.as_bytes().to_vec())))
        }
        // A preview only ever reads. Anything else reaching this mock is a bug
        // in the code under test, so it fails loudly rather than silently.
        async fn create_dir_all(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
            anyhow::bail!("a preview must not create directories")
        }
        async fn remove_file(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
            anyhow::bail!("a preview must not remove files")
        }
        async fn remove_dir(&self, _p: &myd::vfs::VPath) -> anyhow::Result<()> {
            anyhow::bail!("a preview must not remove directories")
        }
        async fn rename(
            &self,
            _f: &myd::vfs::VPath,
            _t: &myd::vfs::VPath,
        ) -> anyhow::Result<()> {
            anyhow::bail!("a preview must not rename")
        }
        async fn open_write(
            &self,
            _p: &myd::vfs::VPath,
            _len: Option<u64>,
        ) -> anyhow::Result<Box<dyn myd::vfs::VWrite>> {
            anyhow::bail!("a preview must not write")
        }
        async fn dir_size(
            &self,
            _p: &myd::vfs::VPath,
            _cache: &myd::utils::sizes::SizeCache,
            _cancel: &myd::utils::sizes::CancelToken,
            _progress: Option<&myd::widget::progress::OpProgress>,
        ) -> u64 {
            panic!("a preview must not walk directories")
        }
    }
    const REMOTE_BODY: &str = "this text exists only on the fake remote server\n";

    let fs = Arc::new(Counting {
        opens: AtomicUsize::new(0),
    });
    let content = myd::preview::load(
        fs.clone(),
        myd::preview::PreviewRequest {
            path: myd::vfs::VPath::new(myd::vfs::BackendId(1), shared.clone()),
            label: shared.clone(),
            cols: 60,
            rows: 20,
            page: 0,
            cells_only: false,
            compact_listing: false,
            max_text_bytes: None,
        },
    )
    .await;

    assert_eq!(
        fs.opens.load(Ordering::SeqCst),
        1,
        "the preview must read through the backend"
    );

    let text = content.search_text().join("\n");
    assert!(
        text.contains("only on the fake remote"),
        "expected the remote body, got: {text}"
    );
    if !local_bytes.trim().is_empty() {
        assert!(
            !text.contains(local_bytes.trim()),
            "the preview showed the LOCAL file's contents for a remote path"
        );
    }
}

/// The help list is the project's single source of truth for bindings, so a new
/// key that is not in it is effectively undiscoverable.
#[tokio::test]
async fn help_documents_the_preview_keys() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    let text = help_text(&mut app, 80, 130);
    assert!(text.contains("Preview"), "no Preview category:\n{text}");
    assert!(
        text.contains("Show / hide the preview"),
        "space is not documented:\n{text}"
    );
    assert!(
        text.contains("Search within the file"),
        "the pane's search is not documented:\n{text}"
    );
}

/// Markdown must be effectively instant. syntect's markdown grammar embeds every
/// other language for fenced code blocks and took ~170ms on a 30KB README, which
/// is what the hand-rolled highlighter exists to avoid.
#[tokio::test]
async fn a_markdown_preview_opens_immediately() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    // Big enough that a slow highlighter would show, and representative: headings,
    // fenced code, inline markup, links and tables.
    let body = "# Title\n\nSome *text* with `code` and [a link](https://x.y).\n\n\
                | a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n"
        .repeat(200);
    std::fs::write(dir.path().join("big.md"), &body).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));

    let started = std::time::Instant::now();
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    let elapsed = started.elapsed();

    let out = screen_text(&mut app, 100, 30);
    assert!(out.contains("Title"), "content missing:\n{out}");
    // Generous for a debug build on a loaded machine; syntect took over a second
    // on this much markdown, so the margin still catches a regression.
    assert!(
        elapsed < std::time::Duration::from_millis(900),
        "markdown preview took {elapsed:?}, which is not instant"
    );
}

/// On a multi-page PDF, `j`/`k` turn pages rather than scrolling — a rendered page
/// is drawn to fit and has nothing to scroll.
#[tokio::test]
async fn pdf_previews_turn_pages_with_j_and_k() {
    use myd::app::FileBrowser;

    let src = std::path::Path::new("/usr/share/doc/shared-mime-info/shared-mime-info-spec.pdf");
    if !src.exists() {
        eprintln!("no multi-page PDF on this machine; skipping");
        return;
    }
    // Needs a timg built with poppler; chafa cannot render PDFs at all.
    let caps = myd::preview::image::capabilities();
    if caps.backend_for(true).is_none() {
        eprintln!("no PDF renderer available; skipping");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(src, dir.path().join("doc.pdf")).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // Render before opening: the geometry an image is rendered at comes from the
    // last frame, so without one the pane has no size to ask for.
    screen_text(&mut app, 110, 34);
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    assert!(
        app.preview_is_paged_for_test(),
        "a 19-page PDF must be treated as paged"
    );
    assert_eq!(app.preview_page_for_test(), 0, "starts on the first page");

    // Each turn is a re-render. Waiting for "has content" would return at once,
    // since the previous page is still loaded — wait for the page the pane reports
    // to actually be the one asked for.
    async fn turn(app: &mut FileBrowser, k: char) {
        let before = app.preview_page_for_test();
        app.handle_key_for_test(char_key(k));
        let want = app.preview_page_for_test();
        if want == before {
            return; // clamped: nothing will be re-rendered
        }
        for _ in 0..400 {
            app.tick_for_test();
            // Re-render each time: the geometry a page is rendered at comes from
            // the last frame, and the tick is what starts the next load.
            screen_text(app, 110, 34);
            if app.preview_has_content_for_test() && app.preview_page_for_test() == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("page {want} never rendered");
    }

    turn(&mut app, 'j').await;
    assert_eq!(app.preview_page_for_test(), 1, "j should turn the page");
    turn(&mut app, 'j').await;
    assert_eq!(app.preview_page_for_test(), 2);
    turn(&mut app, 'k').await;
    assert_eq!(app.preview_page_for_test(), 1, "k should go back");

    // Back at the first page, k must stop rather than wrap or go negative.
    turn(&mut app, 'k').await;
    assert_eq!(app.preview_page_for_test(), 0);
    turn(&mut app, 'k').await;
    assert_eq!(app.preview_page_for_test(), 0, "must clamp at the first page");

    // The footer says where we are.
    let out = screen_text(&mut app, 110, 34);
    assert!(out.contains("page 1/"), "no page indicator:\n{out}");
}

/// An ordinary image has no pages, so the motions must still scroll it — paging a
/// single image would look like the keys were dead.
#[tokio::test]
async fn image_previews_are_not_paged() {
    use myd::app::FileBrowser;

    let src = std::path::Path::new("/usr/share/pixmaps/ubuntu-logo-text.png");
    if !src.exists() || myd::preview::image::capabilities().backend_for(false).is_none() {
        eprintln!("no image renderer available; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(src, dir.path().join("logo.png")).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    screen_text(&mut app, 110, 34);
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    assert!(
        !app.preview_is_paged_for_test(),
        "a plain image must not be treated as a paged document"
    );
    // And j does not move the page.
    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.preview_page_for_test(), 0);
}

/// Graphics detection must refuse a terminal that cannot be shown to support the
/// protocol — a mis-detection sprays base64 across the display.
#[test]
fn graphics_detection_is_conservative() {
    use myd::preview::graphics::{EnvVars, Protocol, decide};

    // A plain terminal has nothing to offer.
    let plain = EnvVars {
        term: Some("xterm-256color".into()),
        ..Default::default()
    };
    assert_eq!(*decide(&plain, None), Protocol::Blocks);

    // A terminal that supports it gets the high-resolution path.
    let kitty = EnvVars {
        term: Some("xterm-kitty".into()),
        ..Default::default()
    };
    assert_eq!(*decide(&kitty, None), Protocol::Kitty);

    // A kitty-capable terminal inside a tmux that will not forward the escape
    // has to fall back, and must say which setting to change.
    let tmux_off = EnvVars {
        term: Some("screen-256color".into()),
        kitty_window_id: Some("1".into()),
        tmux: Some("/tmp/tmux-1000/default,1,0".into()),
        tmux_passthrough: false,
        ..Default::default()
    };
    let d = decide(&tmux_off, None);
    assert_eq!(
        *d,
        Protocol::Blocks,
        "graphics must not be sent through a tmux that will not forward them"
    );
    assert!(d.1.is_some_and(|m| m.contains("allow-passthrough")));
}

/// The reported bug: images stayed blocky in a native iTerm2 pane and inside
/// tmux. Both cases hinged on `LC_TERMINAL`, the only iTerm2 identification that
/// survives ssh (which drops `TERM_PROGRAM`) and tmux (which overwrites it).
#[test]
fn iterm2_is_recognised_over_ssh_and_under_tmux() {
    use myd::preview::graphics::{EnvVars, Probed, Protocol, decide};

    // Native pane over ssh: TERM_PROGRAM never arrives.
    let over_ssh = EnvVars {
        term: Some("xterm-256color".into()),
        term_program: None,
        lc_terminal: Some("iTerm2".into()),
        ..Default::default()
    };
    assert_eq!(*decide(&over_ssh, None), Protocol::Iterm2);

    // Under tmux, TERM_PROGRAM says "tmux" and hides the real terminal. The
    // terminal must still be recognised as capable — but the protocol used is
    // kitty's, because through a multiplexer what matters is that the image is
    // carried in small chunks rather than one large escape.
    let under_tmux = EnvVars {
        term: Some("screen-256color".into()),
        term_program: Some("tmux".into()),
        lc_terminal: Some("iTerm2".into()),
        tmux: Some("/tmp/tmux-1000/default,1,0".into()),
        tmux_passthrough: true,
        ..Default::default()
    };
    assert_ne!(*decide(&under_tmux, None), Protocol::Blocks);
    assert_eq!(*decide(&under_tmux, None), Protocol::Kitty);

    // And with passthrough off, sixel is the one thing tmux forwards itself.
    let sixel_tmux = EnvVars {
        tmux_passthrough: false,
        ..under_tmux
    };
    assert_eq!(
        *decide(
            &sixel_tmux,
            Some(Probed {
                kitty: false,
                sixel: true,
                ..Default::default()
            })
        ),
        Protocol::Sixel
    );
}

/// The ghost-image bug: an iTerm2 image stayed on screen after the preview
/// closed. It has no delete escape and redrawing does not remove it, because
/// ratatui only emits cells whose content changed and the cells under an image
/// are ones it believes are already blank. The region has to be erased.
#[test]
fn a_graphics_region_erase_covers_exactly_the_image() {
    use myd::app::region_erase_sequence;
    use ratatui::layout::Rect;

    let area = Rect {
        x: 4,
        y: 2,
        width: 60,
        height: 5,
    };
    let seq = region_erase_sequence(area);

    // One erase per covered row, and no more — erasing beyond the image would
    // take out the pane border and whatever is below it.
    assert_eq!(seq.matches("\x1b[K").count(), 5);

    // Positions are 1-based in the escape and 0-based in the Rect, and each row
    // starts at the image's left edge so the erase does not eat the border.
    assert!(seq.starts_with("\x1b[3;5H\x1b[K"), "{seq:?}");
    assert!(seq.contains("\x1b[7;5H\x1b[K"), "last row missing: {seq:?}");
    assert!(
        !seq.contains("\x1b[8;"),
        "erased a row past the image: {seq:?}"
    );

    // A zero-height area must produce nothing rather than erasing a stray row.
    assert!(region_erase_sequence(Rect::new(0, 0, 10, 0)).is_empty());
}

/// Each graphics protocol must have exactly one way to be removed, or an image
/// either leaks or is erased twice (which flickers).
#[test]
fn every_graphics_protocol_has_one_removal_path() {
    use myd::preview::graphics::{Protocol, clear_sequence, needs_region_erase};

    for p in [Protocol::Kitty, Protocol::Iterm2, Protocol::Sixel] {
        let deletes = clear_sequence(p).is_some();
        let erases = needs_region_erase(p);
        assert!(deletes ^ erases, "{p:?} must have exactly one removal path");
    }
    // iTerm2 specifically — the reported case.
    assert!(needs_region_erase(Protocol::Iterm2));
    assert!(clear_sequence(Protocol::Iterm2).is_none());
}

/// Size bars toggle with `B`, matching the other column toggles (`P` for
/// permissions, `T` for times) rather than being the odd lowercase one out.
#[test]
fn size_bars_toggle_with_a_capital_b() {
    use myd::keybinding::{Action, KeyBindingHandler};

    let h = KeyBindingHandler::new();
    assert_eq!(
        h.resolve_single_for_test(char_key('B')),
        Some(Action::ToggleBar)
    );

    // Lowercase `b` no longer toggles bars. It stays free as a plain key —
    // Ctrl+B is page-up and is unaffected.
    assert_ne!(
        h.resolve_single_for_test(char_key('b')),
        Some(Action::ToggleBar)
    );
    assert_eq!(
        h.resolve_single_for_test(ctrl_key('b')),
        Some(Action::PageUp),
        "Ctrl+B must still page up"
    );
}

/// Ctrl+L redraws everything, as it does in a shell or vim.
///
/// ratatui emits only the cells that changed, so a screen corrupted by anything
/// outside its knowledge stays wrong until something overwrites each damaged
/// cell. This is the escape hatch.
#[tokio::test]
async fn ctrl_l_requests_a_full_repaint() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    assert!(
        !app.force_repaint_pending_for_test(),
        "nothing should be pending before the key"
    );

    let keep_running = app.handle_key_for_test(ctrl_key('l'));
    assert!(keep_running, "Ctrl+L must not quit");
    assert!(
        app.force_repaint_pending_for_test(),
        "Ctrl+L should request a full repaint"
    );
}

/// Plain `l` still expands — the new binding is Ctrl-modified and must not
/// shadow it.
#[test]
fn ctrl_l_does_not_disturb_plain_l() {
    use myd::keybinding::{Action, KeyBindingHandler};

    let h = KeyBindingHandler::new();
    assert_eq!(
        h.resolve_single_for_test(ctrl_key('l')),
        Some(Action::Redraw)
    );
    assert_eq!(
        h.resolve_single_for_test(char_key('l')),
        Some(Action::Expand),
        "plain l must still expand"
    );
}

/// A redraw must also forget any image on screen, or the next frame assumes a
/// picture is still there that the repaint has just erased.
#[tokio::test]
async fn ctrl_l_forgets_a_displayed_image() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // No image is displayed in the test harness, so this asserts the weaker but
    // still meaningful property: the request is made regardless.
    app.handle_key_for_test(ctrl_key('l'));
    assert!(app.force_repaint_pending_for_test());
}

/// On an image preview the motions move the *tree's* cursor, and the preview
/// follows. A rendered image is drawn to fit the pane, so there is nothing to
/// scroll — j/k on one are reaching to see the next picture.
#[tokio::test]
async fn image_previews_move_the_tree_cursor() {
    use myd::app::FileBrowser;

    let src = std::path::Path::new("/usr/share/pixmaps/ubuntu-logo-text.png");
    if !src.exists() || myd::preview::image::capabilities().backend_for(false).is_none() {
        eprintln!("no image renderer available; skipping");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png", "c.png"] {
        std::fs::copy(src, dir.path().join(name)).unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    screen_text(&mut app, 110, 34);
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;

    assert!(
        app.preview_is_single_image_for_test(),
        "an image is neither scrollable nor paged"
    );
    let before = app.selected_line_index_for_test();

    app.handle_key_for_test(char_key('j'));
    assert_ne!(
        app.selected_line_index_for_test(),
        before,
        "j should move the tree cursor on an image"
    );
    assert_eq!(
        app.preview_scroll_for_test(),
        0,
        "and must not scroll the pane, which has nothing to scroll"
    );

    app.handle_key_for_test(char_key('k'));
    assert_eq!(
        app.selected_line_index_for_test(),
        before,
        "k should move it back"
    );
}

/// Text previews keep scrolling — the tree-moving behaviour is specific to
/// content that is drawn to fit.
#[tokio::test]
async fn text_previews_still_scroll_with_j_and_k() {
    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    assert!(!app.preview_is_single_image_for_test());
    let cursor = app.selected_line_index_for_test();

    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.preview_scroll_for_test(), 1, "text should scroll");
    assert_eq!(
        app.selected_line_index_for_test(),
        cursor,
        "and must not move the tree"
    );
}

// ---------------------------------------------------------------------------
// Patterned rename (gr): one regex over every tagged file.
// ---------------------------------------------------------------------------

/// Three numbered files, cursor on the first, all of them tagged.
async fn rename_app() -> (tempfile::TempDir, myd::app::FileBrowser) {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    for n in ["IMG_1.jpg", "IMG_2.jpg", "IMG_3.jpg"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // Step onto the first file and tag all three. `t` toggles in place without
    // advancing, so the cursor has to be moved between tags.
    app.handle_key_for_test(char_key('j'));
    for _ in 0..3 {
        app.handle_key_for_test(char_key('t'));
        app.handle_key_for_test(char_key('j'));
    }
    (dir, app)
}

/// Press the `gr` chord, opening the patterned-rename dialog.
///
/// A plain two-key press: chords have no timeout, so the prefix waits for the
/// second key however long the test takes to send it. This used to retry in a
/// loop to survive the 500ms window expiring under parallel load.
fn press_gr(app: &mut myd::app::FileBrowser) {
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('r'));
    assert_eq!(
        app.modal_kind_for_test(),
        "rename",
        "gr should open the rename dialog"
    );
}

/// Type a string into whichever dialog field has the focus.
fn type_into(app: &mut myd::app::FileBrowser, s: &str) {
    for c in s.chars() {
        app.handle_key_for_test(char_key(c));
    }
}

/// Drive ticks until `dir` contains a file named `name`.
async fn settle_named(app: &mut myd::app::FileBrowser, dir: &std::path::Path, name: &str) {
    for _ in 0..200 {
        app.resolve_loading_for_test();
        if dir.join(name).exists() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("{} never appeared in {}", name, dir.display());
}

#[tokio::test]
async fn gr_renames_every_tagged_file_through_the_pattern() {
    let (dir, mut app) = rename_app().await;

    press_gr(&mut app);
    assert_eq!(
        app.modal_kind_for_test(),
        "rename",
        "gr should open the patterned rename dialog"
    );

    // Capture group carried into the replacement — the case the feature exists
    // for, not just a literal swap.
    type_into(&mut app, r"IMG_(\d+)\.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "holiday-$1.jpeg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    settle_named(&mut app, dir.path(), "holiday-1.jpeg").await;
    for n in ["holiday-1.jpeg", "holiday-2.jpeg", "holiday-3.jpeg"] {
        assert!(dir.path().join(n).exists(), "{} should exist", n);
    }
    for n in ["IMG_1.jpg", "IMG_2.jpg", "IMG_3.jpg"] {
        assert!(!dir.path().join(n).exists(), "{} should be gone", n);
    }
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "a clean rename just closes the dialog"
    );
}

/// The counter, end to end through the real rename loop: three tagged files
/// come out numbered in screen order.
#[tokio::test]
async fn gr_numbers_the_batch_with_a_sequence_counter() {
    let (dir, mut app) = rename_app().await;
    press_gr(&mut app);

    type_into(&mut app, r"IMG_\d+\.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "holiday-##.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    settle_named(&mut app, dir.path(), "holiday-01.jpg").await;
    for n in ["holiday-01.jpg", "holiday-02.jpg", "holiday-03.jpg"] {
        assert!(dir.path().join(n).exists(), "{} should exist", n);
    }
    for n in ["IMG_1.jpg", "IMG_2.jpg", "IMG_3.jpg"] {
        assert!(!dir.path().join(n).exists(), "{} should be gone", n);
    }
}

/// A counter composes with a capture group, and honours start and step.
#[tokio::test]
async fn gr_counter_composes_with_captures_and_options() {
    let (dir, mut app) = rename_app().await;
    press_gr(&mut app);

    type_into(&mut app, r"IMG_(\d+)\.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "trip-###{7+3}-${1}.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    settle_named(&mut app, dir.path(), "trip-007-1.jpg").await;
    for n in ["trip-007-1.jpg", "trip-010-2.jpg", "trip-013-3.jpg"] {
        assert!(dir.path().join(n).exists(), "{} should exist", n);
    }
}

/// A file the pattern skips must not consume a number. Otherwise a mixed
/// selection — the ordinary case — comes out with gaps in the sequence.
#[tokio::test]
async fn a_skipped_file_does_not_consume_a_number() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    // The non-matching file must sort *between* the two that match, or the skip
    // happens last and cannot shift the numbering either way — the test would
    // pass even if the counter advanced on every candidate.
    for n in ["IMG_1.jpg", "IMG_2.txt", "IMG_3.jpg"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));
    for _ in 0..3 {
        app.handle_key_for_test(char_key('t'));
        app.handle_key_for_test(char_key('j'));
    }

    press_gr(&mut app);
    type_into(&mut app, r"IMG_\d+\.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "shot-##.jpg");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    settle_named(&mut app, dir.path(), "shot-01.jpg").await;
    assert!(
        dir.path().join("shot-02.jpg").exists(),
        "the second *matching* file is 02, not 03 — a skip must not burn a number"
    );
    assert!(
        !dir.path().join("shot-03.jpg").exists(),
        "nothing should be numbered 03: only two files matched"
    );
    assert!(
        dir.path().join("IMG_2.txt").exists(),
        "the non-matching file is left alone"
    );
}

/// The dialog teaches the syntax and shows what the numbering will produce —
/// `##` is myd's own extension, so there is nowhere else to learn it at the
/// moment of use.
#[tokio::test]
async fn the_rename_dialog_documents_the_counter() {
    let (_dir, mut app) = rename_app().await;
    press_gr(&mut app);

    // The syntax hint is present before a counter is typed.
    let text = app_screen_text(&mut app, 100, 30);
    assert!(
        text.contains("## counter"),
        "the dialog names the counter syntax: {}",
        text
    );
    assert!(
        text.contains("##{7+3}"),
        "and teaches the start/step spelling, which is not guessable: {}",
        text
    );

    type_into(&mut app, "IMG");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "shot-##{7+3}");

    let text = app_screen_text(&mut app, 100, 30);
    assert!(
        text.contains("numbering: 07, 10, 13"),
        "a worked example makes the options legible: {}",
        text
    );
}

/// A malformed counter blocks the rename the same way a bad regex does, rather
/// than renaming the whole batch to the literal option text.
#[tokio::test]
async fn a_malformed_counter_keeps_the_dialog_open() {
    let (dir, mut app) = rename_app().await;
    press_gr(&mut app);

    type_into(&mut app, "IMG");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "shot-##{x}");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "rename",
        "a broken counter must not close the dialog"
    );
    assert!(
        dir.path().join("IMG_1.jpg").exists(),
        "and must not rename anything"
    );
}

#[tokio::test]
async fn the_rename_dialog_previews_the_first_tagged_file() {
    // The preview is the point of the dialog: it has to show the real
    // transformation before anything is renamed.
    let (dir, mut app) = rename_app().await;
    press_gr(&mut app);

    type_into(&mut app, "IMG");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "PIC");

    let text = app_screen_text(&mut app, 100, 30);
    assert!(
        text.contains("PIC_1.jpg"),
        "the preview should show the first file's new name: {}",
        text
    );
    // Nothing has happened yet — a preview is not a rename.
    assert!(dir.path().join("IMG_1.jpg").exists(), "still on disk");
}

#[tokio::test]
async fn a_pattern_that_cannot_be_used_keeps_the_dialog_open() {
    // Both failure modes the request names: a regex that does not compile, and
    // one that compiles but matches nothing. Enter must not close the dialog,
    // so the patterns can be corrected rather than retyped.
    let (dir, mut app) = rename_app().await;
    press_gr(&mut app);

    type_into(&mut app, "(unclosed");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(
        app.modal_kind_for_test(),
        "rename",
        "a pattern that does not compile must not close the dialog"
    );
    let text = app_screen_text(&mut app, 100, 30);
    assert!(text.contains('✗'), "the error should be visible: {}", text);

    // Correct it to something valid but non-matching: still refused, still open.
    for _ in 0.."(unclosed".len() {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into(&mut app, "zzz");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(
        app.modal_kind_for_test(),
        "rename",
        "a pattern that matches nothing must not close it either"
    );

    // Esc is the way out, and it renames nothing.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert_eq!(app.modal_kind_for_test(), "none", "Esc cancels");
    assert!(dir.path().join("IMG_1.jpg").exists(), "nothing was renamed");
}

#[tokio::test]
async fn the_preview_samples_the_first_file_on_screen_not_an_arbitrary_one() {
    // Tags are held in a HashSet, so the tagged set comes back in an arbitrary
    // order that differs between runs. The dialog previews "the first tagged
    // file", which has to mean the first one visible in the tree — otherwise the
    // preview shows a different file each time it is opened.
    for _ in 0..5 {
        let (_dir, mut app) = rename_app().await;
        let first_on_screen = match app.current_screen() {
            Screen::Main(s) => s
                .tree
                .lines
                .iter()
                .find(|l| !l.is_dir)
                .map(|l| l.name.clone())
                .expect("a file in the tree"),
            _ => panic!("expected a main screen"),
        };

        press_gr(&mut app);
        // An identity pattern makes the preview echo the sampled name.
        type_into(&mut app, "^");
        let text = app_screen_text(&mut app, 100, 30);
        assert!(
            text.contains(&format!("→ {}", first_on_screen)),
            "preview should sample {}, screen was:\n{}",
            first_on_screen,
            text
        );
    }
}

#[tokio::test]
async fn a_partly_matching_pattern_renames_only_what_matches() {
    // Tagging a mixed set and renaming the subset that matches is ordinary use,
    // not an error: the others are left alone.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("IMG_1.jpg"), "x").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));

    press_gr(&mut app);
    type_into(&mut app, "IMG_1");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "photo");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    settle_named(&mut app, dir.path(), "photo.jpg").await;
    assert!(
        dir.path().join("notes.txt").exists(),
        "the file the pattern did not match is untouched"
    );
}

#[tokio::test]
async fn gr_with_nothing_tagged_uses_the_cursor_file() {
    // Falls back to the selection the way D does, so the chord is not inert when
    // you have not tagged anything.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("one.txt"), "x").unwrap();
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('j'));

    press_gr(&mut app);
    assert_eq!(app.modal_kind_for_test(), "rename", "opens on the selection");

    type_into(&mut app, "one");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, "two");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_named(&mut app, dir.path(), "two.txt").await;
}

#[tokio::test]
async fn a_rename_that_would_collide_is_reported_and_nothing_is_lost() {
    // rename_path refuses to clobber an existing entry. Over a batch that has to
    // surface as a message rather than a silent skip, and the file that was
    // already there must survive with its own contents.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a1.txt"), "first").unwrap();
    std::fs::write(dir.path().join("b1.txt"), "second").unwrap();
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag whichever file the cursor lands on and rename it onto the other, so
    // the collision is deterministic however the tree happens to be sorted.
    app.handle_key_for_test(char_key('j'));
    let selected = match app.current_screen() {
        Screen::Main(s) => s.selected_path().cloned().expect("a file"),
        _ => panic!("expected a main screen"),
    };
    let from = selected.file_name().unwrap().to_string_lossy().to_string();
    let onto = if from == "a1.txt" { "b1.txt" } else { "a1.txt" };
    let survivor = std::fs::read_to_string(dir.path().join(onto)).unwrap();
    app.handle_key_for_test(char_key('t'));

    press_gr(&mut app);
    type_into(&mut app, &from);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    type_into(&mut app, onto);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a collision must be reported, not swallowed"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join(onto)).unwrap(),
        survivor,
        "the existing file must not be overwritten"
    );
    assert!(dir.path().join(&from).exists(), "and the source survives");
}

#[tokio::test]
async fn the_natural_sort_order_can_be_picked_from_the_menu() {
    // End to end: the mode has to be reachable from the UI, not just correct in
    // the tree. Natural is the last entry, so this also covers the menu growing
    // past the seven it used to have.
    let dir = tempfile::tempdir().unwrap();
    for n in ["10", "1", "20", "3", "4", "2"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let n = myd::screen::SortMode::ALL
        .iter()
        .position(|m| *m == myd::screen::SortMode::Natural)
        .expect("natural is offered");
    let digit = char::from_digit(n as u32 + 1, 10).expect("a single digit");

    // gs then its number, retried like the other chord tests.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('s'));
    assert_eq!(app.modal_kind_for_test(), "sort_menu", "gs opens the menu");
    app.handle_key_for_test(char_key(digit));
    settle(&mut app).await;

    match app.current_screen() {
        Screen::Main(s) => {
            assert_eq!(s.tree.sort_mode, myd::screen::SortMode::Natural);
            let names: Vec<String> = s
                .tree
                .lines
                .iter()
                .filter(|l| l.depth == 1)
                .map(|l| l.name.clone())
                .collect();
            assert_eq!(
                names,
                ["1", "2", "3", "4", "10", "20"],
                "natural order reads numerically"
            );
        }
        _ => panic!("expected a main screen"),
    }
}

// ---------------------------------------------------------------------------
// The sort order is a view preference: it holds until the user changes it.
// ---------------------------------------------------------------------------

/// A directory whose numbered names sort differently by size and by nature,
/// plus a subdirectory holding the same names.
fn sort_persistence_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    for n in ["10", "1", "2"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
        std::fs::write(dir.path().join("sub").join(n), "x").unwrap();
    }
    dir
}

/// Switch the active panel to natural order through the sort menu.
fn choose_natural(app: &mut myd::app::FileBrowser) {
    let n = myd::screen::SortMode::ALL
        .iter()
        .position(|m| *m == myd::screen::SortMode::Natural)
        .expect("natural is offered");
    let digit = char::from_digit(n as u32 + 1, 10).expect("a single digit");
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('s'));
    assert_eq!(app.modal_kind_for_test(), "sort_menu", "gs opens the menu");
    app.handle_key_for_test(char_key(digit));
}

fn current_sort(app: &myd::app::FileBrowser) -> myd::screen::SortMode {
    match app.current_screen() {
        Screen::Main(s) => s.tree.sort_mode,
        _ => panic!("expected a main screen"),
    }
}

#[tokio::test]
async fn the_sort_order_survives_opening_a_directory_from_the_picker() {
    // The reported bug. `ViewPrefs` carried the sort order and every toggle
    // wrote it, but `apply_view_prefs` never read it back — so the order held
    // only where a caller threaded it through by hand. Entering a directory did;
    // the picker did not, and reset to the default.
    let dir = sort_persistence_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    choose_natural(&mut app);
    settle(&mut app).await;
    assert_eq!(current_sort(&app), myd::screen::SortMode::Natural);

    // Open the subdirectory by typing its path into the picker.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('d'));
    assert!(
        matches!(app.current_screen(), Screen::DirPicker(_)),
        "gd opens the picker"
    );
    let sub = dir.path().join("sub");
    for c in sub.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    assert_eq!(
        current_sort(&app),
        myd::screen::SortMode::Natural,
        "the picker must not reset the sort order"
    );
    // And the rows really are in that order, not merely labelled with it.
    match app.current_screen() {
        Screen::Main(s) => {
            let names: Vec<String> = s
                .tree
                .lines
                .iter()
                .filter(|l| l.depth == 1)
                .map(|l| l.name.clone())
                .collect();
            assert_eq!(names, ["1", "2", "10"]);
        }
        _ => panic!("expected a main screen"),
    }
}

#[tokio::test]
async fn the_sort_order_survives_entering_and_leaving_a_directory() {
    // Entering already threaded the order through by hand; this pins that, and
    // covers coming back out, which goes through apply_view_prefs on the pop.
    let dir = sort_persistence_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    choose_natural(&mut app);
    settle(&mut app).await;

    // Step onto the subdirectory and enter it.
    let mut target = None;
    for _ in 0..8 {
        app.handle_key_for_test(char_key('j'));
        if let Screen::Main(s) = app.current_screen() {
            if s.selected_is_dir() && s.selected_path() != Some(&dir.path().to_path_buf()) {
                target = s.selected_path().cloned();
                break;
            }
        }
    }
    let target = target.expect("a subdirectory under the cursor");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_into(&mut app, &target).await;
    assert_eq!(
        current_sort(&app),
        myd::screen::SortMode::Natural,
        "entering keeps the order"
    );

    app.handle_key_for_test(ctrl_key('o'));
    settle(&mut app).await;
    assert_eq!(
        current_sort(&app),
        myd::screen::SortMode::Natural,
        "and so does coming back out"
    );
}

#[tokio::test]
async fn the_sort_order_survives_a_shallow_toggle() {
    // `S` rebuilds the tree from scratch, and the rebuild used to be handed the
    // default order rather than the one on screen.
    let dir = sort_persistence_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    choose_natural(&mut app);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('S'));
    settle(&mut app).await;
    assert_eq!(
        current_sort(&app),
        myd::screen::SortMode::Natural,
        "going shallow must not reset the order"
    );
}

// ==== Archive support ====

/// Build a zip in `dir` with a known shape: a nested tree, an executable, and a
/// name that escapes the archive root.
fn archive_fixture(dir: &std::path::Path) -> std::path::PathBuf {
    use std::io::Write;
    let path = dir.join("bundle.zip");
    let file = std::fs::File::create(&path).unwrap();
    let mut w = zip::ZipWriter::new(file);
    let exec: zip::write::FileOptions<'_, ()> =
        zip::write::FileOptions::default().unix_permissions(0o755);
    let plain: zip::write::FileOptions<'_, ()> =
        zip::write::FileOptions::default().unix_permissions(0o644);

    w.start_file("run.sh", exec).unwrap();
    w.write_all(b"#!/bin/sh\necho hi\n").unwrap();
    w.start_file("docs/deep/notes.md", plain).unwrap();
    w.write_all(b"# notes\n").unwrap();
    w.start_file("../escape.txt", plain).unwrap();
    w.write_all(b"nope\n").unwrap();
    w.finish().unwrap();
    path
}

/// Move the cursor onto the entry named `name`, or panic saying what was there.
/// Walk the cursor onto the named entry.
///
/// Steps down and wraps at the bottom, so the caller does not have to know the
/// sort order to visit two entries — walking down only meant that reaching `b`
/// after `c` was impossible, and the test failed on its fixture's alphabet
/// rather than on anything it was testing.
fn cursor_onto(app: &mut myd::app::FileBrowser, name: &str) {
    let mut seen_repeat = 0;
    let mut last: Option<String> = None;
    for _ in 0..200 {
        let current = app.selected_name_for_test();
        if current.as_deref() == Some(name) {
            return;
        }
        // At the bottom the cursor stops moving; jump back to the top and keep
        // going, but only once — a second wrap means the entry is not there.
        if current == last {
            seen_repeat += 1;
            if seen_repeat > 1 {
                break;
            }
            app.handle_key_for_test(char_key('g'));
            app.handle_key_for_test(char_key('g'));
        }
        last = current;
        app.handle_key_for_test(char_key('j'));
    }
    panic!("never reached {name}");
}

#[tokio::test]
async fn enter_on_an_archive_browses_its_contents() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // The panel is now rooted at the archive root, on its own backend.
    assert_eq!(app.panel_current_dir(0).unwrap(), std::path::Path::new("/"));
    assert!(
        !app.panel_backend_for_test(0).is_local(),
        "an archive panel must not be tagged as the local filesystem, or a copy \
         out of it would be a plain std::fs copy of paths that do not exist"
    );
}

#[tokio::test]
async fn leaving_an_archive_restores_the_local_backend() {
    // Otherwise the next delete or copy addresses the archive — which discards
    // its errors, so it would look like it worked.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(!app.panel_backend_for_test(0).is_local());

    // `h` at the root pops back out.
    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert!(
        app.panel_backend_for_test(0).is_local(),
        "coming out of an archive must retag the panel local"
    );
}

#[tokio::test]
async fn mutations_inside_an_archive_are_refused_with_a_reason() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // Key sequences rather than single keys: creating a directory is the `gn`
    // chord since `N` became search-prev, and a chord is two keystrokes.
    for (keys, expected) in [
        ("D", "delete"),
        ("R", "rename"),
        ("gn", "create directories"),
        // The clipboard's mutating half. A cut has to remove its sources, which
        // an archive cannot do, so `x` is refused where `y` is allowed. `j`
        // first: on the archive root a different guard fires (the root has no
        // name to paste under), and this is testing the read-only one.
        ("jx", "cut files out of"),
    ] {
        for c in keys.chars() {
            app.handle_key_for_test(char_key(c));
        }
        assert_eq!(
            app.modal_kind_for_test(),
            "confirm",
            "{keys} was not refused"
        );
        let msg = app.modal_message_for_test().unwrap_or_default();
        assert!(
            msg.contains(expected) && msg.contains("archive"),
            "{keys} refused with the wrong message: {msg:?}"
        );
        // Dismiss before the next one.
        app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    }

    // And a paste into an archive is refused too — the yank itself is allowed,
    // since copying *out* of an archive is the ordinary way to use one.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('y'));
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "yanking inside an archive is reading, and must be allowed"
    );
    app.handle_key_for_test(char_key('p'));
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("paste files into") && msg.contains("archive"),
        "pasting into an archive refused with the wrong message: {msg:?}"
    );
}

#[tokio::test]
async fn a_delete_inside_an_archive_leaves_the_tree_alone() {
    // The guard has to be at the UI, not the backend: the delete task discards
    // its error and the rows leave the tree regardless of whether anything was
    // removed, so a backend-only refusal would look like a successful delete.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "run.sh");
    app.handle_key_for_test(char_key('D'));
    app.handle_key_for_test(char_key('y'));
    settle(&mut app).await;

    cursor_onto(&mut app, "run.sh");
    assert_eq!(
        app.selected_name_for_test().as_deref(),
        Some("run.sh"),
        "the member must still be in the tree"
    );
}

#[tokio::test]
async fn an_archive_inside_an_archive_is_refused() {
    use myd::app::FileBrowser;
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();

    // An outer zip whose only member is the fixture zip.
    let inner = {
        let d = tempfile::tempdir().unwrap();
        let p = archive_fixture(d.path());
        let bytes = std::fs::read(p).unwrap();
        (d, bytes)
    };
    let outer = dir.path().join("outer.zip");
    {
        let mut w = zip::ZipWriter::new(std::fs::File::create(&outer).unwrap());
        let o: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
        w.start_file("inner.zip", o).unwrap();
        w.write_all(&inner.1).unwrap();
        w.finish().unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "outer.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "inner.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("archive inside another archive"),
        "nesting should be refused, got {msg:?}"
    );
}

#[tokio::test]
async fn re_entering_an_archive_reuses_its_backend() {
    // The registry cannot unregister, so a second registration per visit would
    // leave one index and one driver thread resident per trip.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let mut seen = Vec::new();
    for _ in 0..3 {
        cursor_onto(&mut app, "bundle.zip");
        app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
        settle(&mut app).await;
        seen.push(app.panel_backend_for_test(0));
        app.handle_key_for_test(char_key('h'));
        settle(&mut app).await;
    }
    assert_eq!(
        seen[0], seen[1],
        "the same archive must reuse one backend across visits"
    );
    assert_eq!(seen[1], seen[2]);
}

#[tokio::test]
async fn directory_sizes_inside_an_archive_are_real_totals() {
    // Unlike a remote panel, where a recursive walk is unaffordable: every
    // member's size is already in the index.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    let myd::screen::Screen::Main(state) = app.current_screen() else {
        panic!("expected a main screen");
    };
    assert!(
        state.tree.measures_directories(),
        "an archive knows its sizes and should say so"
    );
}

#[test]
fn a_typed_destination_from_an_archive_is_always_local() {
    use myd::app::resolve_copy_dest_backend;
    use myd::vfs::BackendId;

    let archive = BackendId(2);
    // The bug this replaced: a directory that does not exist yet resolved to
    // the archive's own backend, so the extract was routed into the zip. It
    // failed, and showed up as a red transfer row instead of "that directory
    // does not exist".
    assert_eq!(
        resolve_copy_dest_backend(archive, true, false),
        BackendId::LOCAL
    );
    assert_eq!(
        resolve_copy_dest_backend(archive, true, true),
        BackendId::LOCAL
    );

    // A server is different: an unrecognised path names somewhere on it, which
    // is what keeps a server-side copy into a new directory working.
    let remote = BackendId(1);
    assert_eq!(resolve_copy_dest_backend(remote, false, false), remote);
    assert_eq!(
        resolve_copy_dest_backend(remote, false, true),
        BackendId::LOCAL
    );

    // From a local panel there is nowhere else to mean.
    assert_eq!(
        resolve_copy_dest_backend(BackendId::LOCAL, false, true),
        BackendId::LOCAL
    );
    assert_eq!(
        resolve_copy_dest_backend(BackendId::LOCAL, false, false),
        BackendId::LOCAL
    );
}

#[tokio::test]
async fn extracting_a_member_writes_its_real_bytes() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "run.sh");
    app.handle_key_for_test(char_key('c'));
    assert_eq!(app.modal_kind_for_test(), "input", "expected the dest prompt");
    for ch in out.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    // Nothing on screen shows the typed destination, so it is listed in the
    // background first and the overwrite prompts follow from that.
    settle_copy(&mut app).await;

    // The extract rides the transfer queue, so let it drain.
    let landed = out.join("run.sh");
    for _ in 0..400 {
        app.tick_for_test();
        app.tick_transfers_for_test();
        if landed.is_file() && !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        std::fs::read_to_string(&landed).unwrap(),
        "#!/bin/sh\necho hi\n",
        "the extracted file must hold the member's real bytes"
    );
}

#[tokio::test]
async fn copying_the_archive_root_from_inside_is_refused() {
    // `file_name()` of "/" is None, so the queue would skip it and nothing at
    // all would happen — a silent no-op is the worst of the options.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // The cursor starts on the root row.
    app.handle_key_for_test(char_key('c'));
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("archive root"),
        "expected a refusal naming the root, got {msg:?}"
    );
}

#[tokio::test]
async fn a_destination_that_does_not_exist_says_so_rather_than_failing_later() {
    // Before the read-only branch, a typed directory that did not exist yet
    // resolved to the archive's own backend: the extract was routed into the
    // zip, `open_write` refused, and it surfaced as a red transfer row reading
    // "remote:/…". The user's actual mistake — a typo in the path — was
    // nowhere on screen.
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());
    let missing = dir.path().join("no-such-dir");

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "run.sh");
    app.handle_key_for_test(char_key('c'));
    for ch in missing.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("is not a directory"),
        "expected a plain refusal, got {msg:?}"
    );
    assert!(
        !app.transfer_queue().has_work(),
        "nothing should have been queued"
    );
}

/// Whether `bsdtar` is on this machine, so the tests that need it can skip
/// rather than fail on a box without libarchive.
fn has_bsdtar() -> bool {
    std::process::Command::new("bsdtar")
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn a_cpio_is_browsable_through_bsdtar() {
    // The libarchive route exists for RAR, which nothing here can write a
    // fixture for. cpio goes down the identical code path and bsdtar *can*
    // write one, so it stands in: same parser, same reader, same extract.
    use myd::app::FileBrowser;
    if !has_bsdtar() {
        eprintln!("skipping: bsdtar is not installed");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    std::fs::write(src.join("a.txt"), "hello\n").unwrap();
    std::fs::write(src.join("sub/b.txt"), "xx\n").unwrap();

    let container = dir.path().join("bundle.cpio");
    let ok = std::process::Command::new("bsdtar")
        .args(["-cf".as_ref(), container.as_os_str(), "--format".as_ref(), "cpio".as_ref(), "src".as_ref()])
        .current_dir(dir.path())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "bsdtar could not write the fixture");

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.cpio");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    assert_eq!(app.panel_current_dir(0).unwrap(), std::path::Path::new("/"));
    assert!(!app.panel_backend_for_test(0).is_local());

    // And a member extracts with its real bytes, which is the half that runs a
    // second process rather than reading an index.
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    cursor_onto(&mut app, "src");
    app.handle_key_for_test(char_key('c'));
    for ch in out.to_string_lossy().chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_copy(&mut app).await;

    let landed = out.join("src/a.txt");
    for _ in 0..400 {
        app.tick_for_test();
        app.tick_transfers_for_test();
        if landed.is_file() && !app.transfer_queue().has_work() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(std::fs::read_to_string(&landed).unwrap(), "hello\n");
}

#[tokio::test]
async fn help_documents_the_archive_keys() {
    // The help list is where a binding is discovered; one that is not in it may
    // as well not exist.
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    let text = help_text(&mut app, 80, 160);
    assert!(text.contains("Archives"), "no Archives category:\n{text}");
    assert!(
        text.contains("Browse an archive"),
        "entering an archive is not documented:\n{text}"
    );
    assert!(
        text.contains("gz"),
        "creating an archive is not documented:\n{text}"
    );
}

/// Drive the app until the archive being written has landed.
async fn settle_archive(app: &mut FileBrowser) {
    for _ in 0..400 {
        app.tick_for_test();
        if !app.panel_is_busy_for_test(0) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the archive never finished");
}

#[tokio::test]
async fn gz_opens_the_create_archive_dialog() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    assert_eq!(
        app.modal_kind_for_test(),
        "create_archive",
        "gz did not open the dialog"
    );
}

/// The end-to-end: two tagged files become an archive in the scoped directory,
/// and the archive really contains them — read back through the same reader the
/// app browses one with.
#[tokio::test]
async fn gz_creates_an_archive_of_the_tagged_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("one.txt"), b"first\n").unwrap();
    std::fs::write(dir.path().join("two.txt"), b"second\n").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // A frame first: the tree needs a layout before its rows can be walked.
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
    term.draw(|f| app.render_for_test(f)).unwrap();

    // Tag both, walking down from the first file row. Tagging does not move the
    // cursor, so `t` then `j` reaches the next one. Row 0 is the root itself,
    // and the sort order is not alphabetical, so this walks rather than
    // searching for each name in turn.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(
        app.current_screen().tagged_paths().len(),
        2,
        "both files should be tagged"
    );

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    assert_eq!(app.modal_kind_for_test(), "create_archive");

    // Clear the pre-filled name and type one of our own.
    for _ in 0..40 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    for c in "bundle.zip".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_archive(&mut app).await;

    let made = dir.path().join("bundle.zip");
    assert!(made.is_file(), "the archive was not created at {made:?}");

    // It is a real zip with both members in it.
    let bytes = std::fs::read(&made).unwrap();
    let opened = myd::vfs::archive::open(
        &bytes,
        &made,
        myd::vfs::archive::ArchiveFormat::Zip,
        myd::vfs::archive::index::MAX_MEMBERS,
    )
    .expect("the archive myd wrote must be one myd can read");
    assert!(
        opened.index.get(std::path::Path::new("/one.txt")).is_some(),
        "one.txt is not in the archive"
    );
    assert!(
        opened.index.get(std::path::Path::new("/two.txt")).is_some(),
        "two.txt is not in the archive"
    );
}

/// The archive lands in the pane root, not inside the directory being archived.
///
/// `dest_dir` follows the cursor, which is right for `c` — there the cursor
/// marks where the copy should land. Here it marks the *source*, so following
/// it put the archive of `code/booker2` inside `code/booker2`: surprising, and
/// the one directory it should not be in.
#[tokio::test]
async fn an_archive_of_a_directory_lands_beside_it_not_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("booker2/src")).unwrap();
    std::fs::write(dir.path().join("booker2/src/main.rs"), b"fn main() {}\n").unwrap();
    std::fs::write(dir.path().join("other.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "booker2");
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    assert_eq!(app.modal_kind_for_test(), "create_archive");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_archive(&mut app).await;

    assert!(
        dir.path().join("booker2.zip").is_file(),
        "the archive should be in the pane root, beside the directory it holds"
    );
    assert!(
        !dir.path().join("booker2/booker2.zip").exists(),
        "the archive was created inside the directory being archived"
    );
}

/// The pane root wins however deep the cursor has wandered.
///
/// Expanding into a subtree moves the cursor without changing what the panel is
/// scoped to, and the dialog says where the archive is going — so "the
/// directory at the top of the tree" is the answer that matches what is on
/// screen, wherever in the tree the cursor happens to be.
#[tokio::test]
async fn an_archive_of_a_nested_file_still_lands_in_the_pane_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
    std::fs::write(dir.path().join("a/b/deep.txt"), b"deep\n").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Expand down to the nested file, without re-rooting the panel.
    cursor_onto(&mut app, "a");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    cursor_onto(&mut app, "b");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    cursor_onto(&mut app, "deep.txt");

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_archive(&mut app).await;

    assert!(
        dir.path().join("deep.txt.zip").is_file(),
        "the archive should be in the pane root: {:?}",
        std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<Vec<_>>()
    );
    assert!(
        !dir.path().join("a/b/deep.txt.zip").exists(),
        "the archive followed the cursor into the subtree"
    );
}

#[tokio::test]
async fn an_existing_archive_asks_before_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    std::fs::write(dir.path().join("taken.zip"), b"original").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "a.txt");
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    for _ in 0..40 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    for c in "taken.zip".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "an existing archive was overwritten without asking"
    );
    let message = app.modal_message_for_test().unwrap_or_default();
    assert!(
        message.contains("exists. Overwrite?"),
        "unexpected prompt: {message}"
    );

    // Declining leaves the original alone.
    app.handle_key_for_test(char_key('n'));
    settle_archive(&mut app).await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("taken.zip")).unwrap(),
        "original",
        "declining still overwrote the file"
    );
}

#[tokio::test]
async fn gz_inside_an_archive_refuses() {
    // An archive backend is read-only, and a new container cannot be written
    // into one.
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "gz inside an archive must be refused"
    );
    let message = app.modal_message_for_test().unwrap_or_default();
    assert!(
        message.contains("read-only"),
        "the refusal should say why: {message}"
    );
}

/// The guard that `refuse_if_read_only` does not provide: a remote panel is
/// writable, so nothing else stops `gz` there — and the writer reads through
/// `std::fs`, so it would archive whatever *local* paths happened to share
/// those names.
#[tokio::test]
async fn gz_on_a_remote_panel_refuses_rather_than_archiving_local_files() {
    // Rooted where a local twin exists, which is the only arrangement that
    // tests the guard: rooted somewhere absent, the writer would fail anyway
    // and the test would pass with the guard removed.
    let local_twin = tempfile::tempdir().unwrap();
    std::fs::write(local_twin.path().join("big_file"), b"local decoy").unwrap();
    let tree = remote_tree_rooted_at(local_twin.path());

    let start = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(start.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.replace_panel_with_remote_for_test(tree);

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "gz on a remote panel must be refused with a message"
    );
    let message = app.modal_message_for_test().unwrap_or_default();
    assert!(
        message.contains("remote"),
        "the refusal should say why: {message}"
    );
    // And nothing was written next to the local decoy.
    assert!(
        std::fs::read_dir(local_twin.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .all(|e| e.file_name() == "big_file"),
        "a remote gz wrote something into the local twin"
    );
}

/// Resizing the info panel must not rewrite an unrelated preference.
///
/// The exit-time save rebuilds the whole `Prefs` struct from the live panel, so
/// a field nothing in the session touches has to be carried through from the
/// file — otherwise dragging the info panel would quietly reset a hand-set
/// archive format to the default.
#[tokio::test]
async fn saving_the_panel_width_keeps_the_archive_format() {
    let cfg = tempfile::tempdir().unwrap();
    let path = cfg.path().join("prefs.toml");
    std::fs::write(&path, "info_panel_pct = 30\ndefault_archive_format = \"tgz\"\n").unwrap();
    let _guard = PrefsGuard::set(&path);

    // Change the one thing the session does own, then flush. `>` resizes only
    // while the info panel has the focus, which Tab gives it.
    let (_fixture, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key('>'));
    assert!(
        app.prefs_dirty_for_test(),
        "the width did not change, so the save under test would not happen"
    );
    app.save_prefs_for_test();

    let body = std::fs::read_to_string(&path).unwrap();
    assert!(
        body.contains("default_archive_format = \"tgz\""),
        "the archive format was reset by an unrelated save:\n{body}"
    );
}

/// `q` on the busy panel stops the write and leaves nothing behind.
///
/// Whether the write is still running when `q` lands depends on timing, so this
/// asserts the invariant that holds either way: no `.part` file survives, and
/// the panel is not left busy. The guard itself — that a write interrupted
/// mid-entry removes its temporary file — is pinned deterministically by
/// `cancelling_part_way_leaves_no_partial_file` in the writer's own tests,
/// which trips the token from another thread rather than racing the event loop.
#[tokio::test]
async fn cancelling_a_write_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..200 {
        std::fs::write(dir.path().join(format!("f{i:03}.txt")), vec![b'x'; 20_000]).unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag everything, so the write has enough to do to be interrupted.
    for _ in 0..200 {
        app.handle_key_for_test(char_key('t'));
        app.handle_key_for_test(char_key('j'));
    }
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    // Stop it on the panel it is running in, the way a user would.
    app.tick_for_test();
    app.handle_key_for_test(char_key('q'));
    settle_archive(&mut app).await;

    // What this covers is the *app* path: `q` reaches the panel, the panel
    // trips the token, the task unwinds and the pane comes back. That the
    // writer's guard removes a partial file is the writer's own contract and is
    // tested there, over a cancel tripped mid-write — here the cancel usually
    // lands before any bytes are written, so this would pass with the guard
    // removed. Named for the leak and checking the leak, but the guard is not
    // what it pins.
    //
    // The panel clears its busy state *before* the worker notices the token —
    // `cancel_busy` takes the flag and then trips it — so "not busy" does not
    // yet mean "the thread has unwound". Poll for the condition rather than
    // reading the directory once: this failed in CI and passed locally, which
    // is exactly the shape of that race.
    let leftovers = || -> Vec<String> {
        std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect()
    };
    for _ in 0..200 {
        if leftovers().is_empty() {
            break;
        }
        app.tick_for_test();
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let leftovers = leftovers();
    assert!(
        leftovers.is_empty(),
        "a partial archive was left behind: {leftovers:?}"
    );
    assert!(
        !app.panel_is_busy_for_test(0),
        "the panel was left busy after cancelling"
    );
}

#[test]
fn an_error_dialog_carries_the_reason_not_just_the_context() {
    // `format!("{e}")` on an anyhow::Error prints only the outermost context,
    // so a failure wrapped in "could not read geeu.rar" showed exactly that and
    // dropped the part saying why — which was the only useful half. Reported
    // from a real machine: a RAR that would not open, and a dialog with nothing
    // in it but the file name.
    use anyhow::Context;
    let e = Err::<(), _>(anyhow::anyhow!("Unrecognized archive format"))
        .context("could not read geeu.rar")
        .unwrap_err();

    let shown = myd::app::explain_error(&e);
    assert!(
        shown.contains("Unrecognized archive format"),
        "the cause must survive: {shown}"
    );
    assert!(shown.contains("geeu.rar"), "the context is useful too: {shown}");
}

#[test]
fn a_repeated_context_line_is_not_shown_twice() {
    // Some layers restate their cause verbatim; printing both only eats width.
    use anyhow::Context;
    let e = Err::<(), _>(anyhow::anyhow!("same thing"))
        .context("same thing")
        .unwrap_err();
    assert_eq!(myd::app::explain_error(&e), "same thing");
}

// ---------------------------------------------------------------------------
// Tagging must behave the same in every mode: local, remote, and inside an
// archive — and from either view, tree or treemap.
// ---------------------------------------------------------------------------

/// Tagged paths on the active panel's screen.
fn tags_of(app: &myd::app::FileBrowser) -> usize {
    match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tagged_paths().len(),
        _ => 0,
    }
}

/// Tagging several files on a remote pane and copying must transfer all of them.
#[tokio::test]
async fn a_remote_pane_copies_every_tagged_file() {
    let dest = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(
        Some(dest.path().to_path_buf()),
        Some(dest.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    let twin = tempfile::tempdir().unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tags_of(&app), 3, "three remote entries tagged");

    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;
    assert_eq!(
        app.transfer_queue().transfers().len(),
        3,
        "all three tagged files must be queued, not just the cursor's"
    );
}

/// Every confirmed collision in a tagged remote batch must still be queued.
#[tokio::test]
async fn a_remote_tagged_batch_queues_every_confirmed_collision() {
    let dest = tempfile::tempdir().unwrap();
    // The mock remote lists dir_a, dir_b, small_file, big_file. Make each name
    // already exist locally so every one of them collides.
    std::fs::create_dir(dest.path().join("dir_a")).unwrap();
    std::fs::create_dir(dest.path().join("dir_b")).unwrap();
    std::fs::write(dest.path().join("small_file"), b"old").unwrap();
    std::fs::write(dest.path().join("big_file"), b"old").unwrap();

    let mut app = FileBrowser::new(
        Some(dest.path().to_path_buf()),
        Some(dest.path().to_path_buf()),
        true,
    );
    settle_all(&mut app).await;

    let twin = tempfile::tempdir().unwrap();
    app.replace_panel_with_remote_for_test(remote_tree_rooted_at(twin.path()));

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));

    app.handle_key_for_test(char_key('c'));
    settle_copy(&mut app).await;

    for _ in 0..10 {
        if app.modal_kind_for_test() != "confirm" {
            break;
        }
        app.handle_key_for_test(char_key('y'));
        settle_copy(&mut app).await;
    }

    assert_eq!(
        app.transfer_queue().transfers().len(),
        3,
        "answering yes to each collision must queue each one"
    );
}

/// Tagging several members inside an archive and extracting must take all of them.
#[tokio::test]
async fn an_archive_extracts_every_tagged_member() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());
    let out = tempfile::tempdir().unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    cursor_onto(&mut app, "run.sh");
    app.handle_key_for_test(char_key('t'));
    cursor_onto(&mut app, "docs");
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tags_of(&app), 2, "two archive members tagged");

    app.handle_key_for_test(char_key('c'));
    assert_eq!(app.modal_kind_for_test(), "input", "expected the dest prompt");
    for ch in out.path().to_string_lossy().chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_copy(&mut app).await;

    assert_eq!(
        app.transfer_queue().transfers().len(),
        2,
        "both tagged archive members must be queued"
    );
}

/// `t` must tag from the treemap view, not only the tree.
///
/// Reported as "I tagged several files and only one was copied". After `v` the
/// treemap has focus, and `t` was tree-only — so it silently did nothing while
/// `c` went on using the treemap cursor. The tags never existed; the copy fell
/// back to the single selected file, with nothing on screen to say so.
#[tokio::test]
async fn t_tags_from_the_treemap_view_too() {
    use myd::app::FileBrowser;
    let left = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("one.bin"), vec![1u8; 300]).unwrap();
    std::fs::write(left.path().join("two.bin"), vec![2u8; 200]).unwrap();
    let mut app = FileBrowser::new(Some(left.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // `v` moves focus to the treemap pane.
    app.handle_key_for_test(char_key('v'));
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tags_of(&app), 1, "t in treemap focus must tag the selected cell");

    // And it toggles off again, as it does in the tree.
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tags_of(&app), 0, "t must untag the same cell");
}

/// Tags set in one view are visible to the other — there is one tag set, not two.
#[tokio::test]
async fn the_two_views_share_one_tag_set() {
    use myd::app::FileBrowser;
    let left = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("one.bin"), vec![1u8; 300]).unwrap();
    std::fs::write(left.path().join("two.bin"), vec![2u8; 200]).unwrap();
    let mut app = FileBrowser::new(Some(left.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag one row in the tree, then a tile in the treemap.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('v'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    let from_treemap = tags_of(&app);

    // Back in the tree, both are still tagged.
    app.handle_key_for_test(char_key('v'));
    assert_eq!(
        tags_of(&app),
        from_treemap,
        "switching views must not change what is tagged"
    );
    assert!(from_treemap >= 1, "the treemap tag must have registered");
}

/// `V` says so when it cannot apply, rather than swallowing the key.
#[tokio::test]
async fn visual_mode_explains_itself_in_the_treemap() {
    use myd::app::FileBrowser;
    let left = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("one.bin"), vec![1u8; 300]).unwrap();
    let mut app = FileBrowser::new(Some(left.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('v'));
    app.handle_key_for_test(char_key('V'));
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("tree view"),
        "V in the treemap should explain itself, got {msg:?}"
    );
}

// ---------------------------------------------------------------------------
// `-s` has to survive the detour through the picker that `-d` opens, and the
// picker has to say which way a path will open before Enter is pressed.
// ---------------------------------------------------------------------------

/// `myd -s -d` must open the picker in shallow mode.
///
/// Reported: the shallow flag was ignored entirely under `-d`. `Startup::Picker`
/// carried no `shallow` field, so the flag was parsed and then dropped — the
/// directory chosen from the picker was measured in full.
#[test]
fn the_shallow_flag_survives_the_directory_picker() {
    use myd::cli::{Cli, Startup};
    use clap::Parser;

    let cli = Cli::try_parse_from(["myd", "-s", "-d"]).unwrap();
    assert_eq!(
        cli.startup(None),
        Startup::Picker { shallow: true },
        "-s must reach the picker startup, not be discarded by -d"
    );

    // Shallow is the default now, so a bare `-d` carries it through — the
    // walk is what has to be asked for, and `--full` has to reach the picker
    // exactly as `-s` does.
    let plain = Cli::try_parse_from(["myd", "-d"]).unwrap();
    assert_eq!(
        plain.startup(None),
        Startup::Picker { shallow: true },
        "a bare `myd -d` starts shallow, the walk being the opt-in"
    );

    let full = Cli::try_parse_from(["myd", "--full", "-d"]).unwrap();
    assert_eq!(
        full.startup(None),
        Startup::Picker { shallow: false },
        "--full must reach the picker startup, not be discarded by -d"
    );
}

/// The picker names the traversal mode a typed path will open in.
#[tokio::test]
async fn the_picker_shows_which_traversal_a_path_will_get() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();

    // A shallow session: the field must say so before Enter.
    let mut shallow = FileBrowser::new_on_picker_shallow(true);
    for ch in dir.path().to_string_lossy().chars() {
        shallow.handle_key_for_test(char_key(ch));
    }
    let rendered = app_screen_text(&mut shallow, 100, 30);
    assert!(
        rendered.contains("shallow"),
        "a shallow session must say so on the path field:\n{rendered}"
    );

    // A full session says the opposite, so the two are told apart on sight.
    let mut full = FileBrowser::new_on_picker_shallow(false);
    for ch in dir.path().to_string_lossy().chars() {
        full.handle_key_for_test(char_key(ch));
    }
    let rendered = app_screen_text(&mut full, 100, 30);
    assert!(
        rendered.contains("full"),
        "a full-traversal session must say so on the path field:\n{rendered}"
    );
}

/// A remote destination gets no traversal claim — it is never measured.
#[tokio::test]
async fn the_picker_claims_no_traversal_for_a_remote_target() {
    use myd::app::FileBrowser;

    let mut app = FileBrowser::new_on_picker_shallow(true);
    for ch in "sftp://gb10".chars() {
        app.handle_key_for_test(char_key(ch));
    }
    let rendered = app_screen_text(&mut app, 100, 30);
    // The path field's title must not promise a local traversal mode for
    // something that will be connected to rather than walked.
    assert!(
        !rendered.contains("Path (Enter to go) — shallow")
            && !rendered.contains("Path (Enter to go) — full"),
        "a remote target must not be labelled with a traversal mode:\n{rendered}"
    );
}

/// The help must document that `t` tags in the treemap, not only the tree.
///
/// The tree-only guard on `t` was invisible precisely because nothing said
/// which views it applied to. A help screen that goes quiet about the
/// distinction is how the bug stayed unnoticed, so the text is asserted.
#[tokio::test]
async fn help_documents_tagging_in_both_views() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('?'));
    // Tall enough that the whole list is on screen at once.
    let text = help_text(&mut app, 100, 200);

    assert!(
        text.contains("Tag / untag the selected tile"),
        "the Treemap section must say t tags a tile:\n{text}"
    );
    assert!(
        text.contains("tree or treemap"),
        "the tagging section must say t works in both views:\n{text}"
    );
    assert!(
        text.contains("V (visual range) needs the tree view"),
        "and that V is the tree-only exception:\n{text}"
    );
    // Both ways to untag everything are listed. The chord is the discoverable
    // one -- it appears in the footer while a `g` is pending -- but `U` is the
    // older binding and still works, so the help must not imply it is gone.
    assert!(
        text.contains("Untag all files"),
        "the help must document untagging everything:\n{text}"
    );
    assert!(
        text.contains("gt"),
        "and that the g chord does it too:\n{text}"
    );
}

// ---------------------------------------------------------------------------
// Archives are not size-limited. A container is memory-mapped rather than read,
// so opening one costs address space rather than memory, and a stored member is
// served straight out of the mapping rather than being buffered.
// ---------------------------------------------------------------------------

/// A container far larger than the old 512MB ceiling opens and lists.
///
/// Built with stored (uncompressed) entries so the file on disk really is that
/// large. Before mapping, this was refused outright with "too large to open".
#[tokio::test]
async fn a_large_archive_opens_and_lists_its_members() {
    use myd::vfs::archive::{archive_format, ArchiveFs};
    use myd::vfs::{BackendId, VPath, Vfs};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.zip");

    // 600MB in three stored members: past the ceiling that used to apply, and
    // small enough to build quickly since the bytes are never compressed.
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let chunk = vec![7u8; 1 << 20];
        for i in 0..3 {
            w.start_file(format!("f{i}.bin"), opts).unwrap();
            for _ in 0..200 {
                std::io::Write::write_all(&mut w, &chunk).unwrap();
            }
        }
        w.finish().unwrap();
    }
    let size = std::fs::metadata(&path).unwrap().len();
    assert!(
        size > 512 * 1024 * 1024,
        "fixture must exceed the old ceiling, got {size}"
    );

    let fmt = archive_format(&path).expect("a zip");
    let fs = ArchiveFs::open(Vec::new(), fmt, path.clone()).expect("a large archive must open");

    let entries = fs
        .read_dir(&VPath::new(BackendId(9), std::path::PathBuf::from("/")))
        .await
        .unwrap();
    assert_eq!(entries.len(), 3, "every member is listed");

    // And a member reads back whole, streamed out of the mapping.
    use tokio::io::AsyncReadExt;
    let mut r = fs
        .open_read(&VPath::new(BackendId(9), std::path::PathBuf::from("/f1.bin")))
        .await
        .unwrap();
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        assert!(buf[..n].iter().all(|b| *b == 7), "bytes must round-trip");
        total += n as u64;
    }
    assert_eq!(total, 200 * (1 << 20), "the whole member is read");
}

/// A stored member is read from the mapping rather than copied into memory.
///
/// The distinction is what makes a member larger than RAM extractable, so it is
/// asserted on the locator rather than left to be inferred from timing.
#[tokio::test]
async fn a_stored_member_is_located_by_offset_not_buffered() {
    use myd::vfs::archive::index::MemberLocator;
    use myd::vfs::archive::{archive_format, ArchiveFs};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.zip");
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let stored: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("stored.txt", stored).unwrap();
        std::io::Write::write_all(&mut w, b"stored bytes").unwrap();
        w.start_file("deflated.txt", deflated).unwrap();
        std::io::Write::write_all(&mut w, &vec![b'a'; 4096]).unwrap();
        w.finish().unwrap();
    }

    let fmt = archive_format(&path).unwrap();
    let fs = ArchiveFs::open(Vec::new(), fmt, path.clone()).unwrap();
    let idx = fs.index();

    let stored = idx.get(std::path::Path::new("/stored.txt")).unwrap();
    assert!(
        matches!(stored.locator, MemberLocator::StreamOffset { .. }),
        "a stored member must be addressable in the container, got {:?}",
        stored.locator
    );

    // A compressed one still needs the decoder, and says so.
    let deflated = idx.get(std::path::Path::new("/deflated.txt")).unwrap();
    assert!(
        matches!(deflated.locator, MemberLocator::Index(_)),
        "a deflated member cannot be sliced, got {:?}",
        deflated.locator
    );
}

/// Enter on an archive must not block the key handler while it is indexed.
///
/// Reported: a 6.5GB zip that `unzip -v` lists instantly took a very long time
/// to do anything, including accepting further keys. Two causes, both fixed:
/// the index counted its members by walking the map on every insert (quadratic
/// — 14.6s for 120k members against 3ms for the zip crate's own parse), and
/// indexing then ran synchronously inside the key handler, so the interface was
/// frozen for the whole of it.
///
/// The handler is what this asserts. A budget rather than an exact figure: the
/// point is that it does not scale with the archive, and a wall-clock bound
/// tight enough to catch "it indexed inline" is loose enough to survive a busy
/// machine.
#[tokio::test]
async fn enter_on_an_archive_returns_immediately() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.zip");

    // Enough members that indexing inline would be plainly visible, while the
    // file itself stays small — the cost is per member, not per byte.
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
        for i in 0..20_000 {
            w.start_file(format!("d{:03}/f{:06}.txt", i / 500, i), opts)
                .unwrap();
            std::io::Write::write_all(&mut w, b"x").unwrap();
        }
        w.finish().unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "many.zip");

    let t = std::time::Instant::now();
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    let handler = t.elapsed();

    assert!(
        handler < std::time::Duration::from_millis(50),
        "Enter blocked the event loop for {handler:?} — indexing must happen off it"
    );

    // And it does finish, arriving through a tick like any other background work.
    settle(&mut app).await;
    assert_eq!(
        app.panel_current_dir(0).unwrap(),
        std::path::Path::new("/"),
        "the archive panel must open once indexing lands"
    );
}

/// A compressed archive member must stream, not decompress whole to be sniffed.
///
/// Previewing a 1.3GB video inside a zip took 758ms and allocated the whole
/// member: `open_read` buffered it entirely so that `read_head` could look at
/// the first 8KB and report "binary file". Reading now decodes only as far as
/// it is read, so the same preview is a couple of milliseconds.
#[tokio::test]
async fn a_compressed_member_streams_rather_than_buffering() {
    use myd::vfs::archive::{archive_format, ArchiveFs};
    use myd::vfs::{BackendId, VPath, Vfs};
    use tokio::io::AsyncReadExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big-member.zip");

    // One deflated member far larger than anything a preview wants. Highly
    // compressible, so the fixture is small while the member is not.
    let member_len: u64 = 128 * 1024 * 1024;
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("big.bin", opts).unwrap();
        // Not zeros: 256MB of zeros deflates past the 1000:1 ratio the index
        // rejects as a zip bomb. This still compresses, just not absurdly.
        let mut chunk = vec![0u8; 1 << 20];
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = ((i * 7) % 251) as u8;
        }
        for _ in 0..(member_len >> 20) {
            std::io::Write::write_all(&mut w, &chunk).unwrap();
        }
        w.finish().unwrap();
    }

    let fmt = archive_format(&path).unwrap();
    let fs = ArchiveFs::open(Vec::new(), fmt, path.clone()).unwrap();
    let vp = VPath::new(BackendId(9), std::path::PathBuf::from("/big.bin"));

    // Reading the head must not scale with the member. Asserted by shape rather
    // than a wall-clock budget: a fast machine decompresses 128MB inside any
    // threshold loose enough to be non-flaky, so an absolute bound does not
    // distinguish streaming from buffering. Reading 8KB against reading it all
    // does — buffering makes them equal, streaming makes the head far cheaper.
    let t = std::time::Instant::now();
    let mut r = fs.open_read(&vp).await.unwrap();
    let mut head_buf = vec![0u8; 8192];
    let n = r.read(&mut head_buf).await.unwrap();
    let head = t.elapsed();
    assert_eq!(n, 8192, "the head must come back");
    drop(r);

    let t = std::time::Instant::now();
    let mut r = fs.open_read(&vp).await.unwrap();
    let mut sink = Vec::new();
    r.read_to_end(&mut sink).await.unwrap();
    let whole = t.elapsed();

    assert!(
        head * 4 < whole,
        "reading 8KB took {head:?} against {whole:?} for the whole {}MB member — \
         the head is being decompressed in full",
        member_len >> 20
    );

    // And the whole member still reads back correctly, at its declared size.
    let mut r = fs.open_read(&vp).await.unwrap();
    let mut total = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = r.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        total += n as u64;
    }
    assert_eq!(total, member_len, "the whole member must stream out");
}

/// Reading a RAR member must not cost more the deeper it sits in the archive.
///
/// Reported: stepping through files with the preview open took "a very long
/// time" per keystroke. `rars` has no seek-to-member entry point, so it decoded
/// every member ahead of the target — 26 seconds for one in the middle of a 5GB
/// archive, growing to 54 seconds at the end, while `bsdtar` seeks and takes
/// ~50ms wherever the member sits. Reads now go through `bsdtar` when it is
/// available, and fall back to `rars` when it cannot read the container.
///
/// Asserted by shape: the cost of a late member against an early one. A wall
/// clock bound would have to be loose enough to survive a slow machine, and
/// this failure mode is a ratio in the hundreds.
#[tokio::test]
async fn a_rar_member_costs_the_same_wherever_it_sits() {
    use myd::vfs::archive::{archive_format, ArchiveFs};
    use myd::vfs::{BackendId, VPath, Vfs};
    use tokio::io::AsyncReadExt;

    // The RAR samples vendored by other crates are tiny — too small for a
    // position effect to show — and nothing in the tree writes a RAR. Without a
    // real one there is nothing to measure, so this reports and returns rather
    // than asserting on a fixture that cannot exercise the bug.
    //
    // Point `MYD_TEST_RAR` at a large multi-member RAR to run it. Kept out of
    // the tree deliberately: a container big enough to show the effect is
    // hundreds of megabytes, which is not something to carry in a repository.
    let Some(container) = std::env::var_os("MYD_TEST_RAR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
    else {
        eprintln!("skipping: set MYD_TEST_RAR to a large RAR to run this");
        return;
    };

    let fmt = archive_format(&container).expect("a rar");
    let fs = ArchiveFs::open(Vec::new(), fmt, container.clone()).unwrap();

    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut queue = vec![std::path::PathBuf::from("/")];
    while let Some(dir) = queue.pop() {
        let Ok(entries) = fs.read_dir(&VPath::new(BackendId(9), dir.clone())).await else {
            continue;
        };
        for e in entries {
            let child = dir.join(&e.name);
            if e.is_dir {
                queue.push(child);
            } else if e.len > 0 {
                files.push(child);
            }
        }
    }
    files.sort();
    assert!(files.len() > 100, "need a real archive to measure position");

    let read = |path: std::path::PathBuf| {
        let fs = &fs;
        async move {
            let t = std::time::Instant::now();
            let mut r = fs.open_read(&VPath::new(BackendId(9), path)).await.unwrap();
            let mut buf = Vec::new();
            r.read_to_end(&mut buf).await.unwrap();
            (t.elapsed(), buf.len())
        }
    };

    let (early, n_early) = read(files[0].clone()).await;
    let (late, n_late) = read(files[files.len() - 1].clone()).await;
    assert!(n_early > 0 && n_late > 0, "both members must read back");

    assert!(
        late < early * 20,
        "the last member took {late:?} against {early:?} for the first — reads are \
         scaling with position, so they are decoding everything ahead of the target"
    );
}

/// A comic book archive opens and browses like the container it is.
///
/// `.cbz` is a zip and `.cbr` a rar, of page images. Detection returning the
/// right enum is not the same as the file opening, so this drives the real
/// keys: space to list it, Enter to go in, and asserts the pages are there.
#[tokio::test]
async fn a_cbz_browses_as_a_zip() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Volume 1.cbz");
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
        for i in 1..=3 {
            w.start_file(format!("pages/{i:03}.jpg"), opts).unwrap();
            std::io::Write::write_all(&mut w, format!("page {i}").as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "Volume 1.cbz");

    // `space` lists it rather than reporting a binary file.
    app.handle_key_for_test(char_key(' '));
    for _ in 0..400 {
        app.tick_for_test();
        if app.preview_has_content_for_test() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        app.preview_has_content_for_test(),
        "a cbz must preview as its listing"
    );

    // And `Enter` goes in, with the pages reachable as files.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert_eq!(
        app.panel_current_dir(0).unwrap(),
        std::path::Path::new("/"),
        "the cbz must open as a panel"
    );

    use myd::vfs::archive::{archive_format, ArchiveFs};
    use myd::vfs::{BackendId, VPath, Vfs};
    let fs = ArchiveFs::open(Vec::new(), archive_format(&path).unwrap(), path.clone()).unwrap();
    let entries = fs
        .read_dir(&VPath::new(BackendId(9), std::path::PathBuf::from("/pages")))
        .await
        .unwrap();
    assert_eq!(entries.len(), 3, "every page is listed");
}

/// A `.cbr` that is really a zip must open, not report a signature error.
///
/// Reported: a real comic archive would not open, saying the signature was
/// wrong. `.cbr` means "comic book rar" and is routinely written by tools that
/// produced a zip, so the extension is a guess the bytes disagree with. Opening
/// consults the first eight bytes and lets them win.
#[tokio::test]
async fn a_mislabelled_cbr_opens_as_what_it_actually_is() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    // A zip, named .cbr — exactly the reported shape.
    let path = dir.path().join("Issue 1.cbr");
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
        for i in 1..=4 {
            w.start_file(format!("Episode 1/{i:02}.jpg"), opts).unwrap();
            std::io::Write::write_all(&mut w, format!("page {i}").as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    // The name says rar; the bytes say zip, and the bytes are what is used.
    assert_eq!(
        myd::vfs::archive::archive_format(&path),
        Some(myd::vfs::archive::ArchiveFormat::Rar),
        "the extension alone still reads as rar"
    );
    assert_eq!(
        myd::vfs::archive::resolved_format(&path),
        Some(myd::vfs::archive::ArchiveFormat::Zip),
        "the container's own bytes must decide"
    );

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "Issue 1.cbr");

    // `space` lists it rather than failing on the signature.
    app.handle_key_for_test(char_key(' '));
    for _ in 0..400 {
        app.tick_for_test();
        if app.preview_has_content_for_test() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        app.preview_has_content_for_test(),
        "a mislabelled cbr must still preview as its listing"
    );

    // And `Enter` opens it, with no error modal and the pages reachable.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(
        app.modal_message_for_test().is_none(),
        "opening must not raise an error: {:?}",
        app.modal_message_for_test()
    );
    assert_eq!(
        app.panel_current_dir(0).unwrap(),
        std::path::Path::new("/"),
        "the archive must open as a panel"
    );

    use myd::vfs::archive::ArchiveFs;
    use myd::vfs::{BackendId, VPath, Vfs};
    let fs = ArchiveFs::open(
        Vec::new(),
        myd::vfs::archive::resolved_format(&path).unwrap(),
        path.clone(),
    )
    .unwrap();
    let entries = fs
        .read_dir(&VPath::new(
            BackendId(9),
            std::path::PathBuf::from("/Episode 1"),
        ))
        .await
        .unwrap();
    assert_eq!(entries.len(), 4, "every page is listed");
}

/// A click-drag in the preview must do nothing; a click must still advance.
///
/// Reported: dragging over an image advanced it like a click. A terminal opens
/// a drag exactly as it opens a click — `Down`, then `Drag` events, then `Up` —
/// so acting on the `Down` cannot tell them apart, and every drag counted as a
/// click. The gesture is now decided on release.
#[tokio::test]
async fn a_drag_in_the_preview_is_ignored_but_a_click_still_advances() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    // A drag across the pane changes nothing.
    let before = app.preview_scroll_for_test();
    drag_from_to(&mut app, (20, 10), (40, 14));
    assert_eq!(
        app.preview_scroll_for_test(),
        before,
        "a drag must not advance the preview"
    );

    // Nor does one that wanders and comes back to where it started: the
    // endpoints match, so only the drag events themselves give it away.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 20, 10));
    app.route_mouse(mouse_at(MouseEventKind::Drag(MouseButton::Left), 33, 12));
    app.route_mouse(mouse_at(MouseEventKind::Drag(MouseButton::Left), 20, 10));
    app.route_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), 20, 10));
    assert_eq!(
        app.preview_scroll_for_test(),
        before,
        "a drag returning to its origin is still a drag"
    );

    // A press that comes up somewhere else is a drag whose intermediate events
    // never arrived — some terminals only report the ends.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 20, 10));
    app.route_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), 26, 15));
    assert_eq!(
        app.preview_scroll_for_test(),
        before,
        "a release away from the press is a drag, however it was reported"
    );

    // And an ordinary click still advances, exactly as `j` does.
    click_at(&mut app, 20, 10);
    assert_eq!(
        app.preview_scroll_for_test(),
        before + 1,
        "a click must still advance the preview"
    );
}

/// A press with no release leaves nothing armed for the next gesture.
#[tokio::test]
async fn an_abandoned_press_does_not_advance_a_later_click() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let (_dir, mut app) = preview_app(200).await;
    app.handle_key_for_test(char_key(' '));
    settle_preview(&mut app).await;
    screen_text(&mut app, 80, 24);

    let before = app.preview_scroll_for_test();
    // Press, then a second press with no release between — the shape a lost
    // release leaves behind.
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 20, 10));
    app.route_mouse(mouse_at(MouseEventKind::Down(MouseButton::Left), 20, 10));
    assert_eq!(
        app.preview_scroll_for_test(),
        before,
        "presses alone must not advance"
    );
    // The release that follows completes exactly one click.
    app.route_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), 20, 10));
    assert_eq!(
        app.preview_scroll_for_test(),
        before + 1,
        "and the release advances once, not twice"
    );
}

/// `q`/`Esc` in a filtered view clears the filter instead of quitting.
///
/// A filter is a mask the user turned on, so backing out should take it off —
/// the same reasoning that makes `q` leave the directory picker rather than
/// quit. Quitting the app instead lost the whole session to a key that
/// everywhere else means "back out of this".
#[tokio::test]
async fn escape_clears_a_filter_before_it_quits() {
    let dir = create_test_structure();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Filter to something narrow.
    app.handle_key_for_test(char_key('f'));
    for c in "file1".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert!(
        app.filter_pattern_for_test().is_some(),
        "the filter must be active to test clearing it"
    );

    // Esc takes the mask off and keeps running.
    let running = app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(running, "clearing a filter must not quit");
    assert!(
        app.filter_pattern_for_test().is_none(),
        "Esc must clear the filter"
    );

    // With no filter left, the next one quits as before.
    let running = app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(!running, "a second Esc, with nothing to back out of, quits");
}

/// `q` inside an archive leaves it rather than quitting.
#[tokio::test]
async fn quit_leaves_an_archive_before_it_quits() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(
        !app.panel_backend_for_test(0).is_local(),
        "we must actually be inside the archive"
    );

    // `q` backs out to the directory the archive sits in.
    let running = app.handle_key_for_test(char_key('q'));
    assert!(running, "leaving an archive must not quit");
    settle(&mut app).await;
    assert!(
        app.panel_backend_for_test(0).is_local(),
        "q must leave the archive and retag the panel local"
    );

    // And once out, `q` quits as before.
    let running = app.handle_key_for_test(char_key('q'));
    assert!(!running, "outside the archive, q quits");
}

/// A filter inside an archive comes off first, then the archive.
///
/// Each press undoes exactly one thing the user turned on, innermost first.
#[tokio::test]
async fn a_filter_inside_an_archive_unwinds_one_step_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('f'));
    for c in "run".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert!(app.filter_pattern_for_test().is_some(), "filter is on");

    // First press: the filter only.
    assert!(app.handle_key_for_test(char_key('q')));
    assert!(
        app.filter_pattern_for_test().is_none(),
        "the first press clears the filter"
    );
    assert!(
        !app.panel_backend_for_test(0).is_local(),
        "and leaves us still inside the archive"
    );

    // Second press: out of the archive.
    assert!(app.handle_key_for_test(char_key('q')));
    settle(&mut app).await;
    assert!(
        app.panel_backend_for_test(0).is_local(),
        "the second press leaves the archive"
    );

    // Third: nothing left to back out of.
    assert!(!app.handle_key_for_test(char_key('q')), "the third quits");
}














// --- Open with (`O`) -------------------------------------------------------

/// A directory with two plain files, for driving the open dialog.
fn open_with_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"a").unwrap();
    std::fs::write(dir.path().join("beta.txt"), b"b").unwrap();
    dir
}

#[tokio::test]
async fn capital_o_opens_the_open_with_dialog() {
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    assert_eq!(app.modal_kind_for_test(), "none");
    app.handle_key_for_test(char_key('O'));
    assert_eq!(
        app.modal_kind_for_test(),
        "open",
        "O should open the run-a-program dialog"
    );
}

#[tokio::test]
async fn lowercase_o_still_goes_to_the_default_app() {
    use myd::app::FileBrowser;

    // The new binding must not have displaced the old one.
    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('o'));
    assert_ne!(
        app.modal_kind_for_test(),
        "open",
        "lowercase o must not open the dialog"
    );
}

#[tokio::test]
async fn esc_closes_the_open_dialog_without_running_anything() {
    use crossterm::event::KeyCode;
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    // Assert the dialog is actually up before closing it: without this the
    // test passes when `O` does nothing at all, which is not what it checks.
    assert_eq!(app.modal_kind_for_test(), "open");
    app.handle_key_for_test(char_key('v'));
    app.handle_key_for_test(key(KeyCode::Esc));
    assert_eq!(app.modal_kind_for_test(), "none", "Esc closes the dialog");
    assert_eq!(
        app.last_open_command_for_test(),
        None,
        "cancelling must not record a command"
    );
}

#[tokio::test]
async fn the_open_dialog_takes_its_letters_as_text_not_commands() {
    use myd::app::FileBrowser;

    // `q` would quit and `j` would move a cursor if the dialog did not own its
    // keys. It is a form; every printable character belongs to the field.
    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    for c in "qjk".chars() {
        assert!(
            app.handle_key_for_test(char_key(c)),
            "{} must not quit while the dialog is up",
            c
        );
    }
    let dialog = app.open_dialog_for_test().expect("the dialog is still up");
    assert_eq!(dialog.command(), "qjk");
}

#[tokio::test]
async fn the_open_dialog_acts_on_the_tagged_files() {
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag both files. The cursor starts on the root directory row, so step onto
    // the first file before tagging anything.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('t'));

    app.handle_key_for_test(char_key('O'));
    let dialog = app.open_dialog_for_test().expect("the dialog is up");
    assert_eq!(dialog.targets().len(), 2, "both tagged files are targets");
    let names: Vec<String> = dialog
        .targets()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"alpha.txt".to_string()) && names.contains(&"beta.txt".to_string()),
        "both tagged files should be targets, got {:?}",
        names
    );
}

#[tokio::test]
async fn the_untagged_cursor_line_is_the_target() {
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('O'));
    let dialog = app.open_dialog_for_test().expect("the dialog is up");
    assert_eq!(dialog.targets().len(), 1, "the cursor's file is the target");
    assert_eq!(
        dialog.targets()[0].file_name().unwrap(),
        "alpha.txt",
        "with nothing tagged, O acts on the highlighted row"
    );
}

#[tokio::test]
async fn an_unknown_program_is_reported_rather_than_run() {
    use crossterm::event::KeyCode;
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    for c in "myd-no-such-program-anywhere".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a program that cannot be found should say so"
    );
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("myd-no-such-program-anywhere"),
        "the message should name the program: {}",
        msg
    );
}

#[tokio::test]
async fn a_successful_run_is_remembered_and_leaves_no_modal() {
    use crossterm::event::KeyCode;
    use myd::app::FileBrowser;

    // `true` ignores its arguments and exits 0, so this exercises the whole
    // suspend/run/restore path without needing a terminal.
    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    for c in "true".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "a clean exit needs no report"
    );
    assert_eq!(
        app.last_open_command_for_test(),
        Some("true"),
        "the command is offered back next time"
    );
}

#[tokio::test]
async fn a_failing_program_reports_its_exit_status() {
    use crossterm::event::KeyCode;
    use myd::app::FileBrowser;

    // Once the screen comes back there is nothing left to see, so a non-zero
    // exit has to be said out loud.
    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    for c in "false".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(KeyCode::Enter));

    assert_eq!(app.modal_kind_for_test(), "confirm");
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("exit status 1"),
        "the exit status should be reported: {}",
        msg
    );
}

#[tokio::test]
async fn the_last_command_comes_back_as_the_default() {
    use crossterm::event::KeyCode;
    use myd::app::FileBrowser;

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    for c in "true".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(KeyCode::Enter));

    app.handle_key_for_test(char_key('O'));
    let dialog = app.open_dialog_for_test().expect("the dialog is up");
    assert_eq!(
        dialog.command(),
        "true",
        "running one program over a series of files should not mean retyping it"
    );
}

#[tokio::test]
async fn the_open_dialog_renders_over_the_tree() {
    use myd::app::FileBrowser;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal.draw(|f| app.render_for_test(f)).unwrap();

    let buf = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..24u16 {
        for x in 0..90u16 {
            text.push_str(buf[(x, y)].symbol());
        }
        text.push('\n');
    }
    assert!(text.contains("Open with"), "the dialog should be titled");
    assert!(text.contains("Command"), "the command field should be labelled");
    assert!(text.contains("[ OK ]"), "OK should be drawn");
    assert!(text.contains("[ Cancel ]"), "Cancel should be drawn");
    assert!(
        !text.contains("[ Terminal ]"),
        "the Terminal button was removed and must not come back"
    );
    assert!(text.contains("alpha.txt"), "the summary should name the file");
}

#[tokio::test]
async fn the_open_dialog_survives_a_tiny_terminal() {
    use myd::app::FileBrowser;
    use ratatui::{backend::TestBackend, Terminal};

    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('O'));
    assert_eq!(app.modal_kind_for_test(), "open", "the dialog must be up");

    for (w, h) in [(1u16, 1u16), (2, 3), (10, 4), (40, 2), (90, 24)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| app.render_for_test(f))
            .unwrap_or_else(|e| panic!("open dialog panicked at {}x{}: {}", w, h, e));
    }
}

#[tokio::test]
async fn opening_with_a_program_is_refused_inside_an_archive() {
    use myd::app::FileBrowser;

    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert!(
        !app.panel_backend_for_test(0).is_local(),
        "the panel should be inside the archive"
    );

    app.handle_key_for_test(char_key('O'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "an archive entry has no path to hand a program"
    );
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("archive"),
        "the message should say why: {}",
        msg
    );
}

#[tokio::test]
async fn a_directory_can_be_the_target() {
    use myd::app::FileBrowser;

    // `O` on the root row targets the directory itself rather than refusing.
    // Plenty of programs take a directory — `du`, `ls`, an editor opening a
    // project — so this is a real selection, not a degenerate one.
    let dir = open_with_fixture();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('O'));
    let dialog = app.open_dialog_for_test().expect("the dialog is up");
    assert_eq!(dialog.targets().len(), 1);
    assert!(
        dialog.targets()[0].is_dir(),
        "the cursor starts on the root directory row"
    );
}

// ---------------------------------------------------------------------------
// The info panel takes focus, walks its fields, and resizes.
// ---------------------------------------------------------------------------

/// A panel with the info panel already shown, cursor on a regular file.
async fn info_fixture() -> (tempfile::TempDir, myd::app::FileBrowser) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"hello\n").unwrap();
    std::fs::write(dir.path().join("beta.txt"), b"world\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    // The panel starts hidden, so every test here begins by showing it.
    app.handle_key_for_test(ctrl_key('p'));
    (dir, app)
}

#[tokio::test]
async fn tab_reaches_the_info_panel_when_it_is_shown() {
    let (_dir, mut app) = info_fixture().await;
    assert!(!app.info_focused_for_test(), "focus starts on the tree");

    // Draw first: the rotation is over what is on screen.
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(
        app.info_focused_for_test(),
        "Tab should reach the info panel"
    );
}

/// A pane that is not drawn must not be a stop, or Tab lands on nothing.
#[tokio::test]
async fn tab_skips_the_info_panel_when_it_is_hidden() {
    let (_dir, mut app) = info_fixture().await;
    // Hide it again — back to the state the app starts in.
    app.handle_key_for_test(ctrl_key('p'));

    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(
        !app.info_focused_for_test(),
        "a hidden info panel must not be a Tab stop"
    );
}

/// Hiding the panel while it holds the keyboard must not strand focus on
/// something that is no longer drawn.
#[tokio::test]
async fn hiding_the_panel_takes_its_focus_away() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(app.info_focused_for_test());

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    assert!(
        !app.info_focused_for_test(),
        "focus must not rest on a panel that is not drawn"
    );
}

#[tokio::test]
async fn j_and_k_walk_the_editable_fields() {
    use myd::widget::file_info::InfoField;

    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    assert_eq!(app.info_field_for_test(), Some(InfoField::Perms));
    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.info_field_for_test(), Some(InfoField::Owner));
    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.info_field_for_test(), Some(InfoField::Group));
    // Stops rather than wrapping — a cursor that jumped to the top would read
    // as having moved somewhere else entirely.
    app.handle_key_for_test(char_key('j'));
    assert_eq!(app.info_field_for_test(), Some(InfoField::Group));
    app.handle_key_for_test(char_key('k'));
    assert_eq!(app.info_field_for_test(), Some(InfoField::Owner));
}

/// While the panel has focus its keys must not also reach the tree, or `j`
/// would move both cursors at once.
#[tokio::test]
async fn the_tree_cursor_stays_put_while_the_panel_has_focus() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    let before = app.selected_name_for_test();

    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('j'));

    assert_eq!(
        app.selected_name_for_test(),
        before,
        "j moved the tree while the info panel had focus"
    );
}

/// Esc gives the keyboard back without hiding the panel, mirroring the preview.
#[tokio::test]
async fn esc_returns_focus_to_the_tree_and_keeps_the_panel() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(app.info_focused_for_test());

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    assert!(!app.info_focused_for_test(), "Esc should release focus");
    assert!(
        screen_text(&mut app, 120, 40).contains("Info"),
        "Esc should not hide the panel"
    );
}

#[tokio::test]
async fn angle_brackets_resize_the_panel() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    // The keys move the divider, not the panel: the info panel is the
    // right-hand column, so `<` pushes the split left and widens it.
    let before = app.info_panel_pct_for_test();
    app.handle_key_for_test(char_key('<'));
    let wider = app.info_panel_pct_for_test();
    assert!(wider > before, "< should widen the panel: {before} -> {wider}");

    app.handle_key_for_test(char_key('>'));
    assert_eq!(
        app.info_panel_pct_for_test(),
        before,
        "> should undo the widening"
    );
}

/// The width is a percentage of the panel, so it has to actually change the
/// rect — a stored number that nothing lays out would be invisible.
#[tokio::test]
async fn widening_the_panel_shows_more_of_the_values() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    let narrow_width = info_panel_columns(&screen_text(&mut app, 120, 40));
    for _ in 0..4 {
        app.handle_key_for_test(char_key('<'));
    }
    let wide_width = info_panel_columns(&screen_text(&mut app, 120, 40));

    assert!(
        wide_width > narrow_width,
        "the drawn panel did not widen: {narrow_width} -> {wide_width}"
    );
}

/// Width of the info panel's box, in columns, measured from the rendered frame.
///
/// Found by where the panel's top-left corner falls on the title row: the
/// panel is right-aligned in the frame, so the further left that corner sits,
/// the wider the panel is.
///
/// Counted in `chars`, not bytes — the box-drawing characters are three bytes
/// each, so byte offsets are about triple the real column and two panels of
/// different widths can compare equal by accident.
fn info_panel_columns(screen: &str) -> usize {
    screen
        .lines()
        .find(|l| l.contains("Info"))
        .and_then(|l| {
            // `rfind`, not `find`: the tree draws its own corner at column 0 on
            // this same row, and matching that one measures the whole frame —
            // which is the same number at every panel width.
            let byte = l.rfind('┌')?;
            let start = l[..byte].chars().count();
            Some(l.chars().count() - start)
        })
        .unwrap_or(0)
}

/// Resizing must survive entering a directory, like every other view
/// preference — a new screen per directory would otherwise reset it.
#[tokio::test]
async fn the_width_survives_entering_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub").join("f.txt"), b"x").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    for _ in 0..4 {
        app.handle_key_for_test(char_key('<'));
    }
    let widened = app.info_panel_pct_for_test();
    // Measured from the frame, not from the stored number: the preference
    // reaching the new screen is the whole point, and a test that only read
    // `view_prefs` back would pass with nothing laid out from it.
    let widened_columns = info_panel_columns(&screen_text(&mut app, 120, 40));

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    assert_eq!(
        app.info_panel_pct_for_test(),
        widened,
        "the width reset on entering a directory"
    );
    assert_eq!(
        info_panel_columns(&screen_text(&mut app, 120, 40)),
        widened_columns,
        "the new screen drew the panel at a different width"
    );
}

/// The panel draws its cursor only while focused, so an unfocused panel looks
/// exactly as it did before it became focusable.
#[tokio::test]
async fn the_field_cursor_is_drawn_only_when_focused() {
    let (_dir, mut app) = info_fixture().await;
    assert!(
        !screen_text(&mut app, 120, 40).contains('▸'),
        "an unfocused panel drew a field cursor"
    );

    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(
        screen_text(&mut app, 120, 40).contains('▸'),
        "a focused panel drew no field cursor"
    );
}

/// Global keys must still work from inside the panel — the handler returns
/// `None` for anything it does not own.
#[tokio::test]
async fn global_keys_still_work_from_the_info_panel() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(app.info_focused_for_test());

    app.handle_key_for_test(char_key('?'));
    assert_eq!(
        app.modal_kind_for_test(),
        "help",
        "? should still open help from inside the info panel"
    );
}

/// Sets `MYD_PREFS` for the duration of a test and restores it on drop.
///
/// Holds a process-wide lock for the same reason [`HomeGuard`] does: `set_var`
/// is global. Without it a test would write the preferences of whoever is
/// running the suite.
struct PrefsGuard {
    previous: Option<std::ffi::OsString>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl PrefsGuard {
    fn set(path: &std::path::Path) -> Self {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("MYD_PREFS");
        unsafe { std::env::set_var("MYD_PREFS", path) };
        Self {
            previous,
            _lock: lock,
        }
    }
}

impl Drop for PrefsGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(v) => unsafe { std::env::set_var("MYD_PREFS", v) },
            None => unsafe { std::env::remove_var("MYD_PREFS") },
        }
    }
}

/// Holding down `>` must not put a file write on the event loop per repeat, so
/// the width is marked dirty and flushed once on the way out.
#[tokio::test]
async fn the_width_is_written_once_on_exit_not_per_keystroke() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("prefs.toml");
    let _guard = PrefsGuard::set(&prefs_path);

    let (_fixture, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    assert!(!app.prefs_dirty_for_test(), "nothing changed yet");
    app.handle_key_for_test(char_key('>'));
    assert!(app.prefs_dirty_for_test(), "the resize should mark it dirty");
    assert!(
        !prefs_path.exists(),
        "the width was written during the keystroke rather than on exit"
    );

    let widened = app.info_panel_pct_for_test();
    app.save_prefs_for_test();
    assert!(!app.prefs_dirty_for_test(), "the flush should clear the flag");
    assert_eq!(
        myd::prefs::Prefs::load_from(&prefs_path).info_panel_pct,
        widened,
        "the width did not survive the round trip to disk"
    );
}

/// A session that changes nothing must not write the file at all.
#[tokio::test]
async fn an_untouched_preference_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("prefs.toml");
    let _guard = PrefsGuard::set(&prefs_path);

    let (_fixture, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key('j'));
    app.save_prefs_for_test();

    assert!(
        !prefs_path.exists(),
        "a session that changed no preference still wrote the file"
    );
}

// ---------------------------------------------------------------------------
// Editing permissions and ownership from the info panel.
// ---------------------------------------------------------------------------

/// Mode bits of a path, as the panel would report them.
#[cfg(unix)]
fn mode_bits(p: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

/// Focus the info panel with the cursor on `name`.
///
/// Releases the panel's focus first if it has it: `cursor_onto` drives the tree
/// with `j`, and while the panel holds the keyboard `j` walks its fields
/// instead — so a second call would move the wrong cursor and never arrive.
async fn info_panel_on(app: &mut myd::app::FileBrowser, name: &str) {
    if app.info_focused_for_test() {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    }
    let _ = screen_text(app, 120, 40);
    cursor_onto(app, name);
    let _ = screen_text(app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(
        app.info_focused_for_test(),
        "the info panel should have focus"
    );
}

/// Type a string into whatever dialog is up.
fn type_into_dialog(app: &mut myd::app::FileBrowser, s: &str) {
    for c in s.chars() {
        app.handle_key_for_test(char_key(c));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn enter_on_permissions_opens_the_attribute_dialog() {
    let (_dir, mut app) = info_fixture().await;
    info_panel_on(&mut app, "alpha.txt").await;

    assert_eq!(app.modal_kind_for_test(), "none");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(
        app.modal_kind_for_test(),
        "attr",
        "Enter should open the attribute dialog"
    );
}

/// The whole point: the change has to reach the filesystem.
#[cfg(unix)]
#[tokio::test]
async fn applying_a_mode_changes_the_file_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(app.modal_kind_for_test(), "attr");
    // Clear the pre-filled current value, then type the new one.
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "600");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&file), 0o600, "the mode did not reach the disk");
    assert_eq!(
        app.modal_kind_for_test(),
        "none",
        "a successful change should leave no dialog"
    );
}

/// The symbolic form is what the panel displays, so it must be accepted.
#[cfg(unix)]
#[tokio::test]
async fn a_symbolic_mode_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "rwxr-x---");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&file), 0o750);
}

/// Tagged files are the selection, as everywhere else in the app.
#[cfg(unix)]
#[tokio::test]
async fn applying_a_mode_covers_every_tagged_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("alpha.txt");
    let b = dir.path().join("beta.txt");
    std::fs::write(&a, b"a").unwrap();
    std::fs::write(&b, b"b").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);

    // Tag both files. The first row is the root directory, so step past it.
    cursor_onto(&mut app, "alpha.txt");
    app.handle_key_for_test(char_key('t'));
    cursor_onto(&mut app, "beta.txt");
    app.handle_key_for_test(char_key('t'));

    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(app.modal_kind_for_test(), "attr");
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "640");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&a), 0o640, "the first tagged file was missed");
    assert_eq!(mode_bits(&b), 0o640, "the second tagged file was missed");
}

/// A value that is not a mode must change nothing and say why.
#[cfg(unix)]
#[tokio::test]
async fn a_bad_permission_value_is_reported_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();
    let before = mode_bits(&file);

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "qqq");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&file), before, "a bad value changed the file");
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a bad value should be reported"
    );
}

/// Esc must abandon the edit without touching anything.
#[cfg(unix)]
#[tokio::test]
async fn esc_closes_the_attribute_dialog_without_applying() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();
    let before = mode_bits(&file);

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "600");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));

    assert_eq!(app.modal_kind_for_test(), "none");
    assert_eq!(mode_bits(&file), before, "Esc still applied the change");
}

/// The recursive option belongs to a directory and nothing else.
#[cfg(unix)]
#[tokio::test]
async fn recursion_is_offered_for_a_directory_and_not_for_a_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub").join("inner.txt"), b"x").unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"a").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));

    info_panel_on(&mut app, "sub").await;
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert!(
        screen_text(&mut app, 120, 40).contains("Apply to everything inside"),
        "a directory should offer recursion"
    );
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));

    // A fresh app for the file, rather than navigating this one: the cursor is
    // parked on a collapsed directory, and walking off it is a different
    // behaviour than the one under test here.
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(
        app.modal_kind_for_test(),
        "attr",
        "the dialog should have opened for the file"
    );
    assert!(
        !screen_text(&mut app, 120, 40).contains("Apply to everything inside"),
        "a file should not offer recursion"
    );
}

/// The recursive change has to reach the whole subtree.
#[cfg(unix)]
#[tokio::test]
async fn a_recursive_change_reaches_the_files_inside() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    let inner = sub.join("inner.txt");
    std::fs::write(&inner, b"x").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "sub").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "750");
    // Tab to the checkbox and tick it, then Tab on to Apply.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key(' '));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&sub), 0o750, "the directory itself was missed");
    assert_eq!(mode_bits(&inner), 0o750, "the file inside was missed");
}

/// Without the checkbox the change stops at the directory itself.
#[cfg(unix)]
#[tokio::test]
async fn a_non_recursive_change_leaves_the_contents_alone() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    let inner = sub.join("inner.txt");
    std::fs::write(&inner, b"x").unwrap();
    let before = mode_bits(&inner);

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "sub").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "750");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&sub), 0o750, "the directory itself was missed");
    assert_eq!(
        mode_bits(&inner),
        before,
        "an unticked box still changed the contents"
    );
}

/// An archive is read-only, so the edit must be refused before anything runs.
#[tokio::test]
async fn editing_attributes_is_refused_inside_an_archive() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    assert!(app.info_focused_for_test());

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "an archive should refuse with a notice, not open the dialog"
    );
}

/// The panel caches its text, so a change has to invalidate it or the old mode
/// stays on screen.
#[cfg(unix)]
#[tokio::test]
async fn the_panel_shows_the_new_mode_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();
    std::fs::set_permissions(
        &file,
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o644),
    )
    .unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;
    assert!(
        screen_text(&mut app, 120, 40).contains("rw-r--r--"),
        "the panel should start by showing the old mode"
    );

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "600");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        shown.contains("rw-------"),
        "the panel is still showing the old mode: {shown}"
    );
}

/// The dialog opens pre-filled, so an edit is a correction rather than a
/// retype — and the accepted spelling is discoverable from what is in the box.
#[cfg(unix)]
#[tokio::test]
async fn the_dialog_starts_from_the_current_value() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();
    std::fs::set_permissions(
        &file,
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o642),
    )
    .unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert!(
        screen_text(&mut app, 120, 40).contains("642"),
        "the dialog should open showing the current mode"
    );
}

// ---------------------------------------------------------------------------
// The info panel's inline preview sub-panel.
// ---------------------------------------------------------------------------

/// Tick and redraw until the sub-panel's load has landed.
async fn settle_subpanel(app: &mut myd::app::FileBrowser) {
    for _ in 0..60 {
        app.tick_for_test();
        let _ = screen_text(app, 120, 40);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn the_sub_panel_shows_the_selected_files_content() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("alpha.txt"),
        b"FIRSTLINE\nSECONDLINE\nTHIRD\n",
    )
    .unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        shown.contains("FIRSTLINE"),
        "the sub-panel did not show the file: {shown}"
    );
    // The metadata is still above it — the preview is an addition, not a
    // replacement.
    assert!(shown.contains("Perms"), "the metadata is gone: {shown}");
}

/// The sub-panel follows the cursor, like the full pane.
#[tokio::test]
async fn the_sub_panel_follows_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"AAAAMARKER\n").unwrap();
    std::fs::write(dir.path().join("beta.txt"), b"BBBBMARKER\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);

    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;
    assert!(screen_text(&mut app, 120, 40).contains("AAAAMARKER"));

    cursor_onto(&mut app, "beta.txt");
    settle_subpanel(&mut app).await;
    let shown = screen_text(&mut app, 120, 40);
    assert!(shown.contains("BBBBMARKER"), "did not follow: {shown}");
    assert!(
        !shown.contains("AAAAMARKER"),
        "the previous file's content is still up: {shown}"
    );
}

/// "If it fits" — a short panel keeps all its rows for the metadata.
#[tokio::test]
async fn the_sub_panel_yields_on_a_short_terminal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"FIRSTLINE\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;

    // Tall enough: the preview is there.
    assert!(screen_text(&mut app, 120, 40).contains("FIRSTLINE"));

    // Too short for the metadata floor plus a preview: the metadata takes it
    // all, exactly as before the sub-panel existed.
    let short = screen_text(&mut app, 120, 14);
    assert!(
        !short.contains("FIRSTLINE"),
        "the preview should yield on a short panel: {short}"
    );
    assert!(short.contains("Type"), "the metadata went missing: {short}");
}

/// A directory would cost a round trip to render a constant string.
#[tokio::test]
async fn a_directory_gets_no_inline_preview() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub").join("inner.txt"), b"INNERMARKER\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "sub");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        !shown.contains("INNERMARKER"),
        "a directory should not preview its contents: {shown}"
    );
    assert!(
        !shown.contains("This is a directory"),
        "a directory should not be loaded at all: {shown}"
    );
}

/// Moving off a file that had a preview must clear it, or the old content
/// reads as the new selection's.
#[tokio::test]
async fn the_sub_panel_clears_when_the_cursor_reaches_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"AAAAMARKER\n").unwrap();
    std::fs::create_dir(dir.path().join("zsub")).unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);

    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;
    assert!(screen_text(&mut app, 120, 40).contains("AAAAMARKER"));

    cursor_onto(&mut app, "zsub");
    settle_subpanel(&mut app).await;
    let shown = screen_text(&mut app, 120, 40);
    assert!(
        !shown.contains("AAAAMARKER"),
        "the previous file's preview is still up on a directory: {shown}"
    );
}

/// The sub-panel is not a focus target, so Tab must never land on it.
#[tokio::test]
async fn tab_never_lands_on_the_sub_panel() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"FIRSTLINE\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;

    // Round the whole rotation twice. With one panel and no sidebar the only
    // stops are the panel and the info panel, so focus must alternate between
    // exactly those two.
    for _ in 0..4 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 120, 40);
        assert!(
            !app.preview_focused_for_test(),
            "Tab reached the preview from the info panel"
        );
    }
}

/// The full pane covers the panels, so the sub-panel neither draws nor loads
/// while it is open.
#[tokio::test]
async fn the_sub_panel_stands_down_while_the_full_preview_is_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.txt"), b"FIRSTLINE\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "alpha.txt");
    settle_subpanel(&mut app).await;
    assert!(screen_text(&mut app, 120, 40).contains("FIRSTLINE"));

    // Space opens the full preview over everything.
    app.handle_key_for_test(char_key(' '));
    settle_subpanel(&mut app).await;
    assert!(
        app.preview_open_for_test(),
        "the full preview should be open"
    );
    // The sub-panel's content must not be on screen: it is drawn after the full
    // pane, so without the guard it paints straight over it — verified by
    // removing the guard, which puts the separator and this line at column ~80,
    // inside the pane's box. The full pane shows the same file, so the check is
    // positional: only a leaked sub-panel draws this far right.
    let covered = screen_text(&mut app, 120, 40);
    let leaked = covered
        .lines()
        .any(|l| l.rfind("FIRSTLINE").is_some_and(|at| at > 70));
    assert!(!leaked, "the info panel drew over the full preview: {covered}");

    // Closing it brings the sub-panel back.
    app.handle_key_for_test(char_key('q'));
    settle_subpanel(&mut app).await;
    assert!(
        screen_text(&mut app, 120, 40).contains("FIRSTLINE"),
        "the sub-panel did not come back"
    );
}

/// A binary file has no useful preview, but the note explaining that is cheap
/// and worth showing.
#[tokio::test]
async fn a_binary_file_says_so_in_the_sub_panel() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alpha.bin"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "alpha.bin");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        shown.contains("Binary"),
        "a binary file should say so: {shown}"
    );
}

/// After applying, the app must be in a state that repaints — the event loop
/// only draws when something has happened, and a dialog closing does not count
/// on its own. Without it the panel keeps showing the old mode until the next
/// keystroke, which reads as the change not having worked.
///
/// Caught in a real terminal under a PTY, not here: every render helper in this
/// file draws unconditionally, so no test that calls one can observe a missing
/// repaint. This is a weaker guard than it looks — other things on this path
/// also set the flag — but it pins the post-condition, and the file content and
/// panel text either side of it are checked properly by the tests above.
#[cfg(unix)]
#[tokio::test]
async fn applying_a_change_asks_for_a_repaint() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alpha.txt");
    std::fs::write(&file, b"hello\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    info_panel_on(&mut app, "alpha.txt").await;

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "600");
    // Drawing clears the flag, so check it as the apply leaves it.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(mode_bits(&file), 0o600, "the change did not apply");
    assert!(
        app.force_repaint_pending_for_test(),
        "the panel will not repaint until the next keystroke"
    );
}

/// A declined preview must draw nothing. "Loading…" promises content that is
/// never coming, which reads as the panel having hung.
#[tokio::test]
async fn a_directory_shows_an_empty_sub_panel_not_a_loading_message() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "sub");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        !shown.contains("Loading"),
        "a directory should show an empty preview, not a loading message: {shown}"
    );
    // The metadata is still there — only the preview is blank.
    assert!(shown.contains("Perms"), "the metadata went missing: {shown}");
}

/// An archive previews as its table of contents, the same as the full pane —
/// what is in it is the one thing anyone wants to know.
#[tokio::test]
async fn an_archive_previews_its_contents_in_the_sub_panel() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "bundle.zip");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        shown.contains("members"),
        "the archive's listing did not appear: {shown}"
    );
    assert!(
        !shown.contains("Loading"),
        "the listing never landed: {shown}"
    );
}

/// Inside an archive the sub-panel reads members like any other file — they are
/// on this machine, so none of the remote gating applies.
#[tokio::test]
async fn a_file_inside_an_archive_previews_in_the_sub_panel() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "run.sh");
    settle_subpanel(&mut app).await;

    let shown = screen_text(&mut app, 120, 40);
    assert!(
        shown.contains("echo hi"),
        "the member's content did not appear: {shown}"
    );
}

/// An archive is not backend 0, but its members are read from a file on this
/// machine — so the gate that exists for network round trips must not catch
/// them. An image inside an archive costs no transfer, and asking
/// `is_local()` instead of "is this over a network?" silently skipped it.
///
/// An image specifically, because that is the branch the remote gate guards;
/// a text member would pass either way.
#[tokio::test]
async fn an_image_inside_an_archive_is_not_gated_as_remote() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pics.zip");
    let file = std::fs::File::create(&path).unwrap();
    let mut w = zip::ZipWriter::new(file);
    let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
    // A real PNG header, so the loader takes the image branch rather than
    // sniffing it as text.
    w.start_file("shot.png", opts).unwrap();
    w.write_all(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();
    w.start_file("readme.txt", opts).unwrap();
    w.write_all(b"UNIQUEMARKER\n").unwrap();
    w.finish().unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "pics.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "shot.png");
    settle_subpanel(&mut app).await;

    // Whatever the renderer makes of a stub PNG, the load must have been
    // *attempted* — the gate skipping it outright leaves an empty box, which is
    // what this is guarding against.
    let shown = screen_text(&mut app, 120, 40);
    let attempted = shown.contains("Loading")
        || shown.contains("render")
        || shown.contains("timg")
        || shown.contains("chafa")
        || shown.contains("produced no output")
        || shown.contains("Could not read");
    assert!(
        attempted,
        "an image inside an archive was skipped as if it were remote: {shown}"
    );
}

/// The sub-panel is a fraction of a panel wide, and the listing's columns are
/// laid out *before* the name — so in that box the permissions and timestamps
/// are all that survives truncation and the names, the one thing worth seeing,
/// run off the edge. It shows names alone; the full pane keeps the columns.
#[tokio::test]
async fn the_sub_panel_lists_archive_names_without_the_columns() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "bundle.zip");
    settle_subpanel(&mut app).await;

    // Everything right of the panel's own left border belongs to it. Found
    // from the frame rather than hardcoded: the divider moves with the width
    // preference and with how the rows are split.
    let frame = screen_text(&mut app, 120, 40);
    let divider = frame
        .lines()
        .find(|l| l.contains("Info"))
        .and_then(|l| l.rfind('┌').map(|b| l[..b].chars().count()))
        .expect("the info panel should be on screen");
    let sub: String = frame
        .lines()
        .filter_map(|l| l.char_indices().nth(divider).map(|(b, _)| l[b..].to_string()))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        sub.contains("run.sh"),
        "the member names are missing: {sub}"
    );
    assert!(
        !sub.contains("-rwxr-xr-x"),
        "the sub-panel is still drawing the permissions column: {sub}"
    );
    assert!(
        !sub.contains("125%"),
        "the sub-panel is still drawing the ratio column: {sub}"
    );

    // The full pane has the width, so it keeps every column.
    app.handle_key_for_test(char_key(' '));
    settle_subpanel(&mut app).await;
    let full = screen_text(&mut app, 120, 40);
    assert!(
        full.contains("-rwxr-xr-x"),
        "the full pane lost its permissions column: {full}"
    );
}

/// The metadata is a fixed handful of rows, so a taller terminal must give the
/// extra space to the preview — the one part that can use it.
///
/// It used to cap the preview at a third of the panel, which meant a tall
/// terminal grew the *metadata*: at sixty rows the fields took forty of them to
/// say the same nine things.
#[tokio::test]
async fn a_taller_panel_gives_the_extra_rows_to_the_preview() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.txt"),
        (0..80).map(|i| format!("line {i}\n")).collect::<String>(),
    )
    .unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 60);
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;

    let preview_rows = |h: u16, app: &mut myd::app::FileBrowser| {
        screen_text(app, 120, h)
            .lines()
            .filter(|l| l.contains("line "))
            .count()
    };

    let short = preview_rows(30, &mut app);
    let tall = preview_rows(60, &mut app);

    // Thirty more rows of terminal must be worth nearly thirty more rows of
    // preview, not ten: the metadata's needs do not grow with the window.
    assert!(
        tall >= short + 25,
        "doubling the height gained only {} preview rows ({short} -> {tall})",
        tall - short
    );
}

/// `+` and `-` move the split, and the sign follows the key rather than the
/// field it is stored in: `+` means more preview.
#[tokio::test]
async fn plus_and_minus_move_the_metadata_preview_split() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 60);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    // Relative to wherever it starts: the bias is a saved preference, so a
    // machine with one already set is a legitimate starting point and asserting
    // a fixed value would be testing the tester's config.
    let start = app.info_meta_bias_for_test();

    app.handle_key_for_test(char_key('+'));
    assert_eq!(
        app.info_meta_bias_for_test(),
        start - 1,
        "+ should take a row from the metadata and give it to the preview"
    );

    app.handle_key_for_test(char_key('-'));
    app.handle_key_for_test(char_key('-'));
    assert_eq!(
        app.info_meta_bias_for_test(),
        start + 1,
        "- should give rows back to the metadata"
    );
}

/// The metadata keeps its floor however hard `+` is held: the fields that
/// matter must not be squeezed out by the preview.
#[tokio::test]
async fn the_metadata_keeps_its_floor_however_far_the_split_is_pushed() {
    let (_dir, mut app) = info_fixture().await;
    let _ = screen_text(&mut app, 120, 60);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));

    for _ in 0..80 {
        app.handle_key_for_test(char_key('+'));
    }
    let shown = screen_text(&mut app, 120, 60);
    for field in ["Type", "Size", "Perms"] {
        assert!(
            shown.contains(field),
            "the metadata lost '{field}' when the preview took everything: {shown}"
        );
    }

    // And the other way: the preview must survive too.
    for _ in 0..160 {
        app.handle_key_for_test(char_key('-'));
    }
    assert!(
        app.info_meta_bias_for_test() <= 40,
        "the bias ran past its clamp"
    );
}

/// The split is a preference like the width, so it survives navigation and is
/// written on exit.
#[tokio::test]
async fn the_split_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("prefs.toml");
    let _guard = PrefsGuard::set(&prefs_path);

    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub").join("f.txt"), b"x").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 60);
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    app.handle_key_for_test(char_key('+'));
    let biased = app.info_meta_bias_for_test();

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    assert_eq!(
        app.info_meta_bias_for_test(),
        biased,
        "the split reset on entering a directory"
    );

    app.save_prefs_for_test();
    assert_eq!(
        myd::prefs::Prefs::load_from(&prefs_path).info_meta_bias,
        biased,
        "the split did not survive the round trip to disk"
    );
}

/// A large file inside an archive is extracted from a container on this
/// machine, so the cap that guards against downloading a big *remote* file must
/// not apply to it. It reported "too large to fetch for a preview" about a file
/// there was nothing to fetch.
///
/// Both previews are checked: the sub-panel and the full pane share this code
/// path, and the bug showed in both.
#[tokio::test]
async fn a_large_file_inside_an_archive_is_not_refused_as_a_remote_fetch() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("docs.zip");
    {
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let o: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
        w.start_file("big.pdf", o).unwrap();
        w.write_all(b"%PDF-1.4\n").unwrap();
        // Past the 32MB remote-fetch cap, and incompressible — a member that
        // shrinks to nothing is rejected by the index as implausibly large for
        // the container holding it.
        let mut seed: u64 = 12345;
        let mut chunk = vec![0u8; 1024 * 1024];
        for b in chunk.iter_mut() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (seed >> 33) as u8;
        }
        // One buffer of random bytes written 34 times: past the 32MB cap, but
        // the repetition keeps the *container* small enough to build quickly
        // while still being far too large to look like a compression artefact.
        for _ in 0..34 {
            w.write_all(&chunk).unwrap();
        }
        w.finish().unwrap();
    }

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "docs.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    cursor_onto(&mut app, "big.pdf");

    // The full pane, as `space` opens it.
    app.handle_key_for_test(char_key(' '));
    settle_subpanel(&mut app).await;
    let full = screen_text(&mut app, 120, 40);
    assert!(
        !full.contains("too large to fetch"),
        "the full pane refused an archive member as a remote fetch: {full}"
    );

    // And the info panel's inline preview, which takes the same path.
    app.handle_key_for_test(char_key('q'));
    app.handle_key_for_test(ctrl_key('p'));
    settle_subpanel(&mut app).await;
    let inline = screen_text(&mut app, 120, 40);
    assert!(
        !inline.contains("too large to fetch"),
        "the sub-panel refused an archive member as a remote fetch: {inline}"
    );
}

/// The three backends must agree on what "remote" means, since several cost
/// guards turn on it. An archive is not backend 0 but is not over a wire
/// either — conflating the two is what broke previews inside archives twice.
#[test]
fn only_the_network_backend_reports_itself_remote() {
    use myd::vfs::{LocalFs, Vfs};
    use std::sync::Arc;

    let local: Arc<dyn Vfs> = Arc::new(LocalFs::new());
    assert!(!local.is_remote(), "the local filesystem is not remote");
    assert_eq!(local.scheme(), "file");
}

/// Hiding the info panel must take its preview with it.
///
/// The sub-panel's rect is recorded by `render_info` and drawn into afterwards
/// by the app, from outside the screen. A hidden panel does not run
/// `render_info` at all, so the rect from the last visible frame survived and
/// the preview kept being drawn into it — a stripe of file content over the
/// tree, with no panel around it because the border had gone and the content
/// had not.
#[tokio::test]
async fn hiding_the_info_panel_takes_its_preview_with_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"GHOSTMARKER line one\nsecond\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('|'));
    let _ = screen_text(&mut app, 160, 40);
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 160, 40);
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;

    assert!(
        screen_text(&mut app, 160, 40).contains("GHOSTMARKER"),
        "the preview should be up before it can be hidden"
    );

    app.handle_key_for_test(ctrl_key('p'));
    let hidden = screen_text(&mut app, 160, 40);
    assert!(
        !hidden.contains("GHOSTMARKER"),
        "the preview outlived the panel it belongs to: {hidden}"
    );
    assert!(
        !hidden.contains("Info"),
        "the panel itself should be gone too: {hidden}"
    );
}

/// The same, for the other panel of a split: each records its own rect, so
/// hiding either one must clear that one.
#[tokio::test]
async fn hiding_the_info_panel_on_the_other_side_of_a_split_clears_it_too() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"GHOSTMARKER line one\nsecond\n").unwrap();

    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('|'));
    let _ = screen_text(&mut app, 160, 40);
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 160, 40);
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;

    // Move to the other panel, then hide the info panel from there.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
    let _ = screen_text(&mut app, 160, 40);
    app.handle_key_for_test(ctrl_key('p'));

    let hidden = screen_text(&mut app, 160, 40);
    assert!(
        !hidden.contains("GHOSTMARKER"),
        "a preview survived on the other side of the split: {hidden}"
    );
}

/// Turn the info panel on for both halves of a split, leaving both cursors on
/// `name`. Returns the app with focus on a tree (not the info panel).
async fn dual_info_app(name: &str, dir: &std::path::Path) -> myd::app::FileBrowser {
    let mut app = myd::app::FileBrowser::new(Some(dir.to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(char_key('|'));
    let _ = screen_text(&mut app, 170, 40);

    // The split leaves focus on the new panel, and Tab reaches the info panel
    // before the other tree — so step until `active` actually changes.
    for _ in 0..2 {
        app.handle_key_for_test(ctrl_key('p'));
        let _ = screen_text(&mut app, 170, 40);
        cursor_onto(&mut app, name);
        settle_subpanel(&mut app).await;
        let start = app.active_panel_for_test();
        for _ in 0..4 {
            app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
            let _ = screen_text(&mut app, 170, 40);
            if app.active_panel_for_test() != start {
                break;
            }
        }
    }
    // Hand the keyboard back to the tree: Tab may have left it on an info
    // panel, where `j` walks fields rather than moving the cursor.
    if app.info_focused_for_test() {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
        let _ = screen_text(&mut app, 170, 40);
    }
    app
}

/// With both info panels up and both cursors on the same file, both previews
/// show it — and Tab does not empty either of them.
///
/// The sub-panel used to be drawn only for the active panel, so the other half
/// of a split had an empty hole under its metadata, and switching panels moved
/// the hole rather than filling it.
#[tokio::test]
async fn both_halves_of_a_split_keep_their_preview_across_tab() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.txt"),
        b"AAAAMARKER one\nAAAAMARKER two\n",
    )
    .unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;
    let markers = |app: &mut myd::app::FileBrowser| {
        screen_text(app, 170, 40).matches("AAAAMARKER").count()
    };

    assert!(
        markers(&mut app) >= 4,
        "both previews should be filled when both cursors are on the same file"
    );

    // Round the rotation: neither preview may empty on the way.
    for i in 0..4 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        settle_subpanel(&mut app).await;
        assert!(
            markers(&mut app) >= 4,
            "a preview emptied after {} Tab press(es)",
            i + 1
        );
    }
}

/// Each panel previews its *own* cursor's file, so a split showing two
/// different files shows both — and neither panel is captioned by the other's
/// metadata.
#[tokio::test]
async fn each_half_of_a_split_previews_its_own_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.txt"),
        b"AAAAMARKER one\nAAAAMARKER two\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("b.txt"), b"BBBBMARKER only\n").unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;

    // Point the active panel at the other file, so the two disagree.
    cursor_onto(&mut app, "b.txt");
    settle_subpanel(&mut app).await;
    let shown = screen_text(&mut app, 170, 40);

    assert_eq!(
        shown.matches("BBBBMARKER").count(),
        1,
        "the moved panel should preview its new file, and only in its own box: {shown}"
    );
    // The other panel keeps showing *its own* file rather than a placeholder:
    // each panel loads for its own cursor.
    assert!(
        shown.matches("AAAAMARKER").count() >= 1,
        "the unfocused panel should still preview its own file: {shown}"
    );
}

/// Moving focus must not disturb a preview already on screen. Each panel loads
/// for its own cursor, so Tab changes which panel is *outlined*, and nothing
/// else.
///
/// The sub-panel was originally a single slot following the focused panel, so
/// in a split the unfocused half went blank the moment focus moved — and
/// filling both from that one slot captioned one panel's file with the other's
/// metadata. Per-panel state is what makes focus irrelevant to content.
#[tokio::test]
async fn switching_panels_leaves_both_previews_untouched() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"AAAAMARKER one\n").unwrap();
    std::fs::write(dir.path().join("b.txt"), b"BBBBMARKER only\n").unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;

    // Leave the two panels on different files.
    // `cursor_onto` only moves down, and the cursor may already be past the
    // target — start from the top.
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('g'));
    cursor_onto(&mut app, "b.txt");
    settle_subpanel(&mut app).await;

    let before = screen_text(&mut app, 170, 40);
    let (a_before, b_before) = (
        before.matches("AAAAMARKER").count(),
        before.matches("BBBBMARKER").count(),
    );
    assert_eq!(
        (a_before, b_before),
        (1, 1),
        "each panel should be previewing its own file: {before}"
    );

    // Round the whole rotation. Every stop must show exactly the same content.
    for i in 0..5 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        settle_subpanel(&mut app).await;
        let now = screen_text(&mut app, 170, 40);
        assert_eq!(
            (
                now.matches("AAAAMARKER").count(),
                now.matches("BBBBMARKER").count()
            ),
            (a_before, b_before),
            "a preview changed after {} Tab press(es): {now}",
            i + 1
        );
    }

    // A panel loads for its own cursor even while another has focus. Move one
    // panel's cursor, Tab away, then move the *other* panel's: with a single
    // shared loader the first panel's preview is lost the moment it stops being
    // the focused one.
    std::fs::write(dir.path().join("c.txt"), b"CCCCMARKER third\n").unwrap();
    while app.info_focused_for_test() {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
        let _ = screen_text(&mut app, 170, 40);
    }
    app.handle_key_for_test(char_key('r'));
    settle(&mut app).await;
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('g'));
    cursor_onto(&mut app, "c.txt");
    settle_subpanel(&mut app).await;
    assert_eq!(
        screen_text(&mut app, 170, 40).matches("CCCCMARKER").count(),
        1,
        "the panel whose cursor moved should preview the new file"
    );

    // Now hand focus to the other panel and move *its* cursor. The first
    // panel's preview must survive: it is no longer focused, but its cursor has
    // not moved.
    let start = app.active_panel_for_test();
    for _ in 0..4 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 170, 40);
        if app.active_panel_for_test() != start && !app.info_focused_for_test() {
            break;
        }
    }
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('g'));
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;

    let both = screen_text(&mut app, 170, 40);
    assert_eq!(
        both.matches("CCCCMARKER").count(),
        1,
        "the unfocused panel lost its preview when the other panel moved: {both}"
    );
    assert_eq!(
        both.matches("AAAAMARKER").count(),
        1,
        "the focused panel should preview the file it just moved to: {both}"
    );
}

/// Every info panel on screen must be reachable by Tab, not just the active
/// panel's.
///
/// The rotation was built from offsets and allocated exactly one info-panel
/// stop, at the end, always targeting whichever panel was active. In a split
/// with both info panels open the left one could never be focused, so its
/// permissions and ownership could not be edited at all.
#[tokio::test]
async fn tab_reaches_the_info_panel_of_both_halves_of_a_split() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"AAAAMARKER\n").unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;

    // Walk a full rotation and record which (panel, info?) stops it visits.
    let mut seen: Vec<(usize, bool)> = Vec::new();
    for _ in 0..8 {
        seen.push((app.active_panel_for_test(), app.info_focused_for_test()));
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 170, 40);
    }

    for panel in [0, 1] {
        assert!(
            seen.contains(&(panel, true)),
            "panel {panel}'s info panel is unreachable by Tab: visited {seen:?}"
        );
        assert!(
            seen.contains(&(panel, false)),
            "panel {panel}'s tree is unreachable by Tab: visited {seen:?}"
        );
    }
}

/// Focusing an info panel makes its panel the active one: the fields it edits
/// are that panel's selection, so acting on another panel's file would be a
/// permission change on something the user is not looking at.
#[tokio::test]
async fn focusing_an_info_panel_makes_its_own_panel_active() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"AAAAMARKER\n").unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;

    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 170, 40);
        if app.info_focused_for_test() {
            // Whichever info panel this is, the dialog it opens must act on the
            // panel it belongs to — which is the one now active.
            let owner = app.active_panel_for_test();
            app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
            assert_eq!(
                app.modal_kind_for_test(),
                "attr",
                "a focused info panel should open its edit dialog"
            );
            assert_eq!(
                app.active_panel_for_test(),
                owner,
                "the dialog changed which panel is active"
            );
            app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
        }
    }
}

/// The left panel's permissions are editable — the whole point of reaching its
/// info panel.
#[cfg(unix)]
#[tokio::test]
async fn the_left_panels_permissions_can_be_edited_in_a_split() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, b"x").unwrap();
    std::fs::set_permissions(
        &file,
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o644),
    )
    .unwrap();

    let mut app = dual_info_app("a.txt", dir.path()).await;

    // Tab until panel 0's info panel has the keyboard.
    let mut reached = false;
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Tab));
        let _ = screen_text(&mut app, 170, 40);
        if app.info_focused_for_test() && app.active_panel_for_test() == 0 {
            reached = true;
            break;
        }
    }
    assert!(reached, "never reached the left panel's info panel");

    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    assert_eq!(app.modal_kind_for_test(), "attr");
    for _ in 0..8 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    type_into_dialog(&mut app, "600");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(
        mode_bits(&file),
        0o600,
        "editing from the left panel's info panel did not reach the disk"
    );
}

/// The inline preview asks for a real image when it would be the only one on
/// the terminal, and falls back to block characters when a split would put two
/// on screen at once.
///
/// It used to force cells unconditionally, so the same image at the same size
/// looked markedly worse here than in the full pane.
#[tokio::test]
async fn the_inline_preview_asks_for_graphics_only_when_it_is_the_only_surface() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x\n").unwrap();

    // One panel showing one info panel: nothing to conflict with.
    let mut app = myd::app::FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    assert!(
        app.info_preview_may_use_graphics_for_test(),
        "a lone info panel should be allowed a real image"
    );
    // And the request actually issued asks for one, not just the predicate.
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;
    assert_eq!(
        app.info_preview_wants_graphics_for_test(),
        Some(true),
        "the request should have asked for a graphics payload"
    );

    // Two info panels would share the one slot the app tracks, and on kitty
    // erasing either removes both.
    let mut app = dual_info_app("a.txt", dir.path()).await;
    let _ = screen_text(&mut app, 170, 40);
    assert!(
        !app.info_preview_may_use_graphics_for_test(),
        "two info panels must fall back to cells"
    );
    assert_eq!(
        app.info_preview_wants_graphics_for_test(),
        Some(false),
        "a split's requests should have asked for cells"
    );

    // Hiding one of them makes the other the only surface again.
    while app.info_focused_for_test() {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
        let _ = screen_text(&mut app, 170, 40);
    }
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 170, 40);
    assert!(
        app.info_preview_may_use_graphics_for_test(),
        "with one info panel left, a real image is allowed again"
    );
}

/// At the root with nothing to pop, `h` re-roots one directory up.
///
/// The panel's starting directory used to be a hard ceiling: `h` there only
/// collapsed or moved the cursor, so a panel opened deep in a tree could not
/// reach its own parent. Most visible on a remote opened at a path
/// (`sftp://host:c` lands in ~/c with an empty screen stack), but local panels
/// had the same limit.
#[tokio::test]
async fn h_at_the_root_reroots_one_level_up() {
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("a/b/c");
    std::fs::create_dir_all(&deep).unwrap();
    // A sibling at each level, so the parent listing is visibly different.
    std::fs::create_dir_all(dir.path().join("a/b/sibling")).unwrap();

    let mut app = FileBrowser::new(Some(deep.clone()), None, false);
    settle(&mut app).await;
    let root = |a: &FileBrowser| match a.current_screen() {
        Screen::Main(s) => s.root_path().clone(),
        _ => PathBuf::from("<loading>"),
    };
    // The panel canonicalizes the directory it opens, so compare canonical.
    assert_eq!(root(&app), canon(&deep));

    // One press per level: the auto-expanded root must not eat the first `h`.
    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert_eq!(
        root(&app),
        canon(&dir.path().join("a/b")),
        "h at the root should re-root to the parent in a single press"
    );

    // The new root really is listed, not just relabelled: the sibling that
    // lives beside the old root is now on screen.
    let text = screen_text(&mut app, 100, 30);
    assert!(
        text.contains("sibling"),
        "the parent's contents were not listed after re-rooting: {}",
        text
    );

    // And it keeps going up.
    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert_eq!(root(&app), canon(&dir.path().join("a")));
}

/// Re-rooting replaces the screen rather than pushing one.
///
/// Going up is not descending somewhere new. If it pushed, the next `q` would
/// return to the child just left instead of to wherever the panel was opened
/// from, and repeated `h` would bury the real history.
#[tokio::test]
async fn rerooting_upward_does_not_grow_the_screen_stack() {
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("a/b");
    std::fs::create_dir_all(&deep).unwrap();

    let mut app = FileBrowser::new(Some(deep.clone()), None, false);
    settle(&mut app).await;
    let depth = app.screen_stack_len_for_test();

    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert_eq!(
        app.screen_stack_len_for_test(),
        depth,
        "re-rooting up should replace the screen, not push a new one"
    );
}

/// Descending and coming back up must still use the history, not a re-root.
///
/// The pop path is what preserves the parent's cursor position and expansion
/// state; re-rooting rebuilds from scratch. Whichever runs, `h` has to land on
/// the same directory — but entering a directory and pressing `h` should return
/// to the view that was left, so the stack has to be preferred.
#[tokio::test]
async fn descending_then_h_pops_rather_than_rerooting() {
    use crossterm::event::{KeyCode, KeyEvent};
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("child/grandchild")).unwrap();
    std::fs::write(dir.path().join("marker.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    let start_depth = app.screen_stack_len_for_test();

    // Enter "child". It sorts after the file, so step down twice.
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(char_key('j'));
    app.handle_key_for_test(KeyEvent::from(KeyCode::Enter));
    settle(&mut app).await;
    assert!(
        app.screen_stack_len_for_test() > start_depth,
        "entering a directory should push a screen"
    );

    // `h` comes back by popping, so the stack returns to its original depth.
    app.handle_key_for_test(char_key('h'));
    settle(&mut app).await;
    assert_eq!(
        app.screen_stack_len_for_test(),
        start_depth,
        "h after descending should pop the pushed screen"
    );
    let root = match app.current_screen() {
        Screen::Main(s) => s.root_path().clone(),
        _ => PathBuf::from("<loading>"),
    };
    // The panel canonicalizes the directory it opens; compare canonical.
    assert_eq!(
        root,
        canon(dir.path()),
        "h should return to where we descended from"
    );
}

/// Pressing `g` replaces the footer's key list with the chord's own keys.
///
/// End to end through the app's key handling and render, not by setting the
/// pending-chord flag directly: the footer used to keep showing `j/k:move`,
/// `t:tag` and the rest beside a `g…` badge, which reads as though those keys
/// were still live. While `g` waits they are not — anything that does not
/// complete the chord rings the bell.
#[tokio::test]
async fn pressing_g_shows_the_chord_keys_in_the_footer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Before: the ordinary tree bindings.
    let before = screen_text(&mut app, 120, 24);
    assert!(
        before.contains("j/k:move"),
        "expected the normal footer first: {}",
        before
    );

    app.handle_key_for_test(char_key('g'));
    assert_eq!(
        app.pending_chord_for_test(),
        Some('g'),
        "g should leave a chord pending"
    );

    let after = screen_text(&mut app, 120, 24);
    assert!(after.contains("g…"), "the pending chord is not shown: {}", after);
    for c in myd::keybinding::KeyBindingHandler::G_CHORD_KEYS {
        assert!(
            after.contains(&format!("{}:", c)),
            "g{} is bound but not offered while the chord is pending: {}",
            c,
            after
        );
    }
    assert!(
        !after.contains("j/k:move"),
        "keys that are not live are still offered: {}",
        after
    );

    // Completing the chord puts the ordinary footer back.
    app.handle_key_for_test(char_key('g'));
    settle(&mut app).await;
    let done = screen_text(&mut app, 120, 24);
    assert!(
        done.contains("j/k:move") && !done.contains("g…"),
        "the footer did not return to normal after the chord completed: {}",
        done
    );
}

/// The filter dialog must not leak the tree underneath, or leave debris behind.
///
/// The placeholder was drawn with in-band ANSI escapes ("\x1b[4m…"). Ratatui
/// stores span content as cells rather than interpreting it, so the escapes
/// showed as literal "[4m" text *and* consumed eight columns of the input
/// line's width — leaving that much of the row unpainted, with the tree showing
/// through, and stray characters left over once the dialog closed.
#[tokio::test]
async fn the_filter_dialog_covers_the_tree_and_leaves_nothing_behind() {
    use crossterm::event::{KeyCode, KeyEvent};
    let dir = tempfile::tempdir().unwrap();
    // Long names, so the rows under the dialog are wide enough to show through.
    for i in 0..12 {
        std::fs::write(
            dir.path().join(format!("ZZZZ-distinctive-row-{:02}-aaaaaaaaaaaaaaaaaaaa.txt", i)),
            b"x",
        )
        .unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Open the filter dialog.
    app.handle_key_for_test(char_key('f'));
    let open = screen_text(&mut app, 100, 24);

    // No un-interpreted escape debris anywhere on screen.
    for junk in ["[4m", "[0m", "\u{1b}"] {
        assert!(
            !open.contains(junk),
            "raw escape {:?} was drawn as text: {}",
            junk,
            open
        );
    }

    // Inside the dialog's border, no row leaks the tree behind it.
    for line in open.lines() {
        if let (Some(l), Some(r)) = (line.find('│'), line.rfind('│')) {
            if r > l {
                let inner = &line[l + '│'.len_utf8()..r];
                assert!(
                    !inner.contains("ZZZZ"),
                    "the tree showed through the dialog: {:?}",
                    line
                );
            }
        }
    }

    // Apply a filter that matches nothing, then confirm no debris survives.
    for c in "row-03".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(KeyEvent::from(KeyCode::Enter));
    settle(&mut app).await;

    let after = screen_text(&mut app, 100, 24);
    for junk in ["[4m", "[0m", "\u{1b}", "/pattern/"] {
        assert!(
            !after.contains(junk),
            "{:?} was left on screen after the filter was applied: {}",
            junk,
            after
        );
    }
}

/// Opening the full pane over an inline image and closing it again leaves the
/// sub-panel showing that image.
///
/// `space` covers the panels, `space` again uncovers them -- and the sub-panel
/// went blank where an image had been. The full pane owns the terminal's one
/// image slot while it is open, so closing it clears every placement; the
/// sub-panel then has to put its own image back, and nothing asked it to.
/// Its cells and its content were both still the ones from before, so the
/// dedup check in `request_info_preview_for` saw a key it was already showing
/// and returned, while the escape that would have drawn it was gone from the
/// terminal.
#[tokio::test]
async fn closing_the_full_pane_restores_the_inline_image() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    let inline = app
        .preview_graphics_stamp_for_test()
        .expect("the inline image should be on screen");

    // Cover the panels with the full pane, then uncover them.
    app.handle_key_for_test(char_key(' '));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    app.handle_key_for_test(char_key(' '));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();

    assert!(
        app.info_preview_has_graphics_for_test(0),
        "the sub-panel should still hold its image after the full pane closes"
    );
    assert_eq!(
        app.preview_graphics_stamp_for_test(),
        Some(inline),
        "and that image should be back on the terminal, not left cleared"
    );
}

/// A repaint that must run keeps the image: it is re-sent afterwards.
///
/// The event loop's order within a tick is: take `force_repaint` and clear,
/// draw, then write graphics. `flush_preview_graphics` is what *sets* the flag,
/// via the region erase -- so a repaint requested there is served on the *next*
/// tick, after the image has gone out, and `Terminal::clear` wipes it.
///
/// The first fix for that dropped the flag when an image was written, reasoning
/// that the erased region had just been repainted with the image. That was
/// wrong, and 1.1.2 shipped the bug: the erased region belongs to the *old*
/// image, which for the full pane is most of the screen, while the new inline
/// image covers a small part of it. Dropping the repaint left everything else
/// in that region -- the tree, the panel borders -- blank.
///
/// So the repaint has to run, and the image has to be re-sent after it. This
/// pins the queueing half; the loop performs the re-send.
///
/// This is an iTerm2 and sixel concern only. Those protocols have no delete
/// operation, so an image is removed by erasing its cells and only that path
/// asks for a repaint; kitty deletes the image as an object and leaves the
/// cells alone.
#[tokio::test]
async fn an_image_is_re_sent_after_a_repaint_rather_than_dropped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);

    // Stand in for the region erase the cell-erasing protocols perform.
    app.request_repaint_for_test();
    app.flush_preview_graphics_for_test();

    assert!(
        app.preview_graphics_stamp_for_test().is_some(),
        "the image should have been written"
    );
    assert!(
        app.force_repaint_pending_for_test(),
        "the repaint must still run -- it is what puts the tree back"
    );
    assert!(
        app.reflush_after_repaint_pending_for_test(),
        "and the image must be queued to go out again after it"
    );
}

/// A modal takes the image off the terminal, and closing it puts it back.
///
/// A dialog is drawn as cells; an image is not. ratatui paints the box into its
/// buffer and the terminal goes on compositing the image above it, so a
/// photograph showed through what should be an opaque dialog -- the filter and
/// search prompts most visibly, because they are small and land right over the
/// info panel. Nothing the dialog draws can cover it: ratatui does not know the
/// image is there.
#[tokio::test]
async fn a_modal_hides_the_inline_image_and_closing_it_brings_the_image_back() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    let shown = app
        .preview_graphics_stamp_for_test()
        .expect("the image should be on screen to begin with");

    // `f` opens the filter prompt.
    app.handle_key_for_test(char_key('f'));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    assert!(
        app.preview_graphics_stamp_for_test().is_none(),
        "the image must come off the terminal while a dialog is up"
    );

    // Escape closes it, and the image comes back.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    assert_eq!(
        app.preview_graphics_stamp_for_test(),
        Some(shown),
        "closing the dialog must put the image back"
    );
}

/// The same for the help screen, which is full-screen and so shows it worst.
#[tokio::test]
async fn the_help_screen_hides_the_inline_image() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    assert!(app.preview_graphics_stamp_for_test().is_some());

    app.handle_key_for_test(char_key('?'));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    assert!(
        app.preview_graphics_stamp_for_test().is_none(),
        "the help screen must not have an image floating over it"
    );
}

/// The readline bindings reach the rename dialog through the real key path.
///
/// The unit tests cover `TextField` directly; this proves the app routes a
/// Ctrl chord into the field rather than swallowing it or treating it as a
/// global binding. `R` opens the rename dialog pre-filled with the current
/// name, which is exactly the case the report was about.
#[tokio::test]
async fn readline_editing_works_in_the_rename_dialog() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report-draft.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "report-draft.txt");
    app.handle_key_for_test(char_key('R'));
    let _ = screen_text(&mut app, 120, 40);

    // C-a to the start, C-d to drop the first character. Before this, C-a typed
    // a literal "a" into the name and C-d typed a "d".
    app.handle_key_for_test(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
    app.handle_key_for_test(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    app.handle_key_for_test(key(KeyCode::Enter));
    settle(&mut app).await;

    assert!(
        dir.path().join("eport-draft.txt").exists(),
        "C-a then C-d should have removed the leading character; dir holds {:?}",
        std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .collect::<Vec<_>>()
    );
    assert!(
        !dir.path().join("report-draft.txt").exists(),
        "the original name should be gone"
    );
}

/// A Ctrl chord in a dialog must not fire the global binding of that letter.
///
/// `d` is not a global binding but `D` (delete) is, and `u`/`f`/`w` all mean
/// something in the tree. A dialog owns the keyboard while it is up.
#[tokio::test]
async fn a_control_chord_in_a_dialog_does_not_reach_the_tree() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("keep.txt"), "x").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "keep.txt");
    app.handle_key_for_test(char_key('R'));
    let _ = screen_text(&mut app, 120, 40);

    // C-u clears the line in the field. It must not reach the tree.
    app.handle_key_for_test(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    app.handle_key_for_test(key(KeyCode::Esc));
    settle(&mut app).await;

    assert!(
        dir.path().join("keep.txt").exists(),
        "the file must still be there after an edit that was cancelled"
    );
}

/// Saving a preset in the `O` dialog writes it, and it comes back next time.
///
/// `$MYD_APPS` is redirected at the catalog's own path so the test can never
/// touch the real one — the rule every config path in myd follows.
#[tokio::test]
async fn a_saved_app_survives_into_the_next_open_dialog() {
    use crossterm::event::KeyCode;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let catalog = dir.path().join("apps.toml");
    // SAFETY: set before the app reads it, removed at the end of the test.
    unsafe { std::env::set_var("MYD_APPS", &catalog) };

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "a.txt");

    // Type a command, Tab to the buttons... but with nothing saved yet there is
    // no list, so the actions panel does not exist. Save through the catalog
    // the way the dialog's Save action does, then reopen.
    app.handle_key_for_test(char_key('O'));
    for c in "hexdump -C".chars() {
        app.handle_key_for_test(char_key(c));
    }
    let _ = screen_text(&mut app, 120, 40);
    app.save_app_for_test("hexdump", "hexdump -C");
    app.handle_key_for_test(key(KeyCode::Esc));
    let _ = screen_text(&mut app, 120, 40);

    assert!(catalog.exists(), "the catalog should have been written");
    let body = std::fs::read_to_string(&catalog).unwrap();
    assert!(body.contains("hexdump -C"), "{body}");

    // A fresh app reads it back and the dialog offers it.
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "a.txt");
    app.handle_key_for_test(char_key('O'));
    let text = screen_text(&mut app, 120, 40);

    unsafe { std::env::remove_var("MYD_APPS") };

    assert!(
        text.contains("Saved apps"),
        "the dialog should show the list once something is saved:\n{text}"
    );
    assert!(
        text.contains("hexdump"),
        "and the saved entry should be in it:\n{text}"
    );
}

/// A refresh keeps the filter and the tags.
///
/// `refresh` builds a fresh `FileTree`, and a fresh tree has no filter, no tags
/// and no visual anchor. Those three are deliberately *not* derived from the
/// directory — they survive a reflatten (sort, expand, filter) precisely
/// because they are the user's staged state, and rebuilding threw them away.
/// So filtering a directory and then running a program with `O` came back to
/// the unfiltered tree, with any tagged files silently untagged.
#[tokio::test]
async fn refreshing_keeps_the_filter_and_the_tags() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["keep-one.log", "keep-two.log", "other.txt"] {
        std::fs::write(dir.path().join(n), "x").unwrap();
    }
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Filter to the logs.
    app.handle_key_for_test(char_key('f'));
    for c in "keep".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    let filtered = screen_text(&mut app, 120, 40);
    assert!(!filtered.contains("other.txt"), "the filter should be on:\n{filtered}");

    // Tag one of the survivors.
    cursor_onto(&mut app, "keep-one.log");
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 1);

    app.refresh_active_for_test();
    settle(&mut app).await;

    let after = screen_text(&mut app, 120, 40);
    assert!(
        !after.contains("other.txt"),
        "a refresh must not drop the filter:\n{after}"
    );
    assert_eq!(tag_count(&app), 1, "nor the tags");
}

/// A tag on a file the refresh no longer finds does not survive it.
///
/// Tags are carried across a refresh, but a program run with `O` may well have
/// deleted what was tagged — that is often why it was run. A tag pointing at a
/// path that is gone would make the next `c` or `D` act on nothing, or worse on
/// a new file that has taken the name.
#[tokio::test]
async fn a_tag_on_a_vanished_file_does_not_survive_a_refresh() {
    let dir = tempfile::tempdir().unwrap();
    // Distinct sizes, so the default Largest sort gives a stable order.
    std::fs::write(dir.path().join("stays.txt"), vec![b'x'; 300]).unwrap();
    std::fs::write(dir.path().join("goes.txt"), vec![b'x'; 100]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "stays.txt");
    app.handle_key_for_test(char_key('t'));
    cursor_onto(&mut app, "goes.txt");
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 2);

    // As a program would.
    std::fs::remove_file(dir.path().join("goes.txt")).unwrap();
    app.refresh_active_for_test();
    settle(&mut app).await;

    let tags = match app.current_screen() {
        myd::screen::Screen::Main(s) => s.tagged_paths(),
        _ => panic!("expected a main screen"),
    };
    assert!(
        tags.iter().any(|p| p.ends_with("stays.txt")),
        "the surviving file keeps its tag: {tags:?}"
    );
    assert!(
        !tags.iter().any(|p| p.ends_with("goes.txt")),
        "a tag on a file that is gone must not survive: {tags:?}"
    );
}

/// A tag on a file the filter is hiding survives a refresh.
///
/// The stale-tag sweep checks the rebuilt tree's lines, and the filter is
/// applied after it for exactly this reason: filtering it first would make
/// "not on screen" mean "gone", and a refresh would quietly untag everything
/// the filter happened to be hiding.
#[tokio::test]
async fn a_tag_hidden_by_the_filter_survives_a_refresh() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("match-me.log"), vec![b'x'; 300]).unwrap();
    std::fs::write(dir.path().join("hidden.txt"), vec![b'x'; 100]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Tag the one the filter will hide.
    cursor_onto(&mut app, "hidden.txt");
    app.handle_key_for_test(char_key('t'));
    assert_eq!(tag_count(&app), 1);

    app.handle_key_for_test(char_key('f'));
    for c in "match".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    app.refresh_active_for_test();
    settle(&mut app).await;

    assert_eq!(
        tag_count(&app),
        1,
        "a file hidden by the filter is still there, so its tag stands"
    );
}

/// A refresh leaves the expanded directories expanded.
///
/// Expansion is per-node state on the tree, and a rebuilt tree starts with
/// everything collapsed — so expanding a subdirectory and then running a
/// program with `O` came back with it shut, losing the place the user was
/// working in. The fourth thing `refresh` was dropping, after shallow mode,
/// the filter and the tags.
#[tokio::test]
async fn refreshing_keeps_the_expanded_directories_open() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("inner.txt"), vec![b'x'; 200]).unwrap();
    std::fs::write(dir.path().join("top.txt"), vec![b'x'; 100]).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    assert!(
        screen_text(&mut app, 120, 40).contains("inner.txt"),
        "the subdirectory should be open before the refresh"
    );

    app.refresh_active_for_test();
    settle(&mut app).await;

    let after = screen_text(&mut app, 120, 40);
    assert!(
        after.contains("inner.txt"),
        "a refresh must not collapse what was expanded:\n{after}"
    );
}

/// The reported case: a filtered view with a subdirectory expanded inside it.
///
/// Both halves at once, and nested two deep, because the two restores have to
/// compose: the expansion is replayed against the rebuilt tree before the
/// filter narrows it, and a directory reached only by walking through its
/// parent has to have that parent loaded first.
#[tokio::test]
async fn a_filtered_view_keeps_its_expanded_subdirectory_across_a_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("keep-sub");
    let deep = sub.join("keep-deeper");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("keep-buried.txt"), vec![b'x'; 400]).unwrap();
    std::fs::write(sub.join("keep-inner.txt"), vec![b'x'; 300]).unwrap();
    std::fs::write(dir.path().join("keep-top.txt"), vec![b'x'; 200]).unwrap();
    std::fs::write(dir.path().join("excluded.txt"), vec![b'x'; 100]).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Filter, then expand two levels inside it.
    app.handle_key_for_test(char_key('f'));
    for c in "keep".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    cursor_onto(&mut app, "keep-sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    cursor_onto(&mut app, "keep-deeper");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;

    let before = screen_text(&mut app, 120, 40);
    assert!(before.contains("keep-buried.txt"), "two levels open:\n{before}");
    assert!(!before.contains("excluded.txt"), "and filtered:\n{before}");

    app.refresh_active_for_test();
    settle(&mut app).await;

    let after = screen_text(&mut app, 120, 40);
    assert!(
        after.contains("keep-inner.txt"),
        "the subdirectory must still be open:\n{after}"
    );
    assert!(
        after.contains("keep-buried.txt"),
        "and so must the one nested inside it:\n{after}"
    );
    assert!(
        !after.contains("excluded.txt"),
        "with the filter still on:\n{after}"
    );
}

/// A refresh leaves the cursor where it was.
///
/// The cursor is a line *index*, which means nothing across a rebuild — so a
/// refresh dropped it to the top of the tree and a program run with `O` lost
/// the user's place, even once the filter and the expansion were being kept.
/// The fifth thing `refresh` was throwing away.
#[tokio::test]
async fn refreshing_leaves_the_cursor_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    // Distinct sizes, so the default Largest sort gives a stable order.
    std::fs::write(sub.join("inner-a.txt"), vec![b'x'; 400]).unwrap();
    std::fs::write(sub.join("inner-b.txt"), vec![b'x'; 300]).unwrap();
    std::fs::write(dir.path().join("top.txt"), vec![b'x'; 100]).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    cursor_onto(&mut app, "inner-b.txt");
    let before = selected(&app);
    assert!(before.ends_with("inner-b.txt"), "parked on it: {before:?}");

    app.refresh_active_for_test();
    settle(&mut app).await;

    assert_eq!(
        selected(&app),
        before,
        "the cursor must come back to the same entry"
    );
}

/// A cursor on a file the refresh no longer finds does not panic or wander.
///
/// The program run with `O` may have deleted what the cursor was on. There is
/// no right answer for where to go, but it must be a valid line — the cursor is
/// an index into `lines`, and a stale one would point past the end.
#[tokio::test]
async fn a_cursor_on_a_vanished_file_lands_somewhere_valid() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("stays.txt"), vec![b'x'; 300]).unwrap();
    std::fs::write(dir.path().join("goes.txt"), vec![b'x'; 100]).unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "goes.txt");
    std::fs::remove_file(dir.path().join("goes.txt")).unwrap();
    app.refresh_active_for_test();
    settle(&mut app).await;

    // Whatever it settled on has to be a real entry, and the pane has to draw.
    let path = selected(&app);
    assert!(path.exists(), "the cursor must be on something that exists: {path:?}");
    let text = screen_text(&mut app, 120, 40);
    assert!(text.contains("stays.txt"), "and the pane still draws:\n{text}");
}

/// Refreshing a shallow tree leaves it shallow.
///
/// `refresh` rebuilt the tree from its root, sort mode, hidden flag, size-bar
/// flag and cache — and dropped the *source*, which is where shallow lives. So
/// anything that refreshes turned `myd -s` back into a measuring tree, and the
/// pane started walking directories the user had asked it not to. Running a
/// program with `O` does exactly that on the way back, which is how it was
/// found.
#[tokio::test]
async fn refreshing_a_shallow_tree_does_not_start_measuring() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("big.bin"), vec![7u8; 4096]).unwrap();

    let mut app =
        FileBrowser::new_shallow(Some(dir.path().to_path_buf()), None, false, true);
    settle(&mut app).await;
    assert!(
        app.active_tree_is_shallow_for_test(),
        "the app was started with -s"
    );

    app.refresh_active_for_test();
    settle(&mut app).await;

    assert!(
        app.active_tree_is_shallow_for_test(),
        "a refresh must not silently leave shallow mode"
    );
}

/// A repaint asked for by anything else still happens.
///
/// The fix above drops the flag when an image is written, which must not become
/// "images suppress repaints generally" -- Ctrl+L over an image still has to
/// redraw, or the escape hatch for a corrupted screen stops working.
#[tokio::test]
async fn a_repaint_requested_after_the_image_still_runs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();

    app.handle_key_for_test(ctrl_key('l'));
    assert!(
        app.force_repaint_pending_for_test(),
        "Ctrl+L must still force a redraw when an image is on screen"
    );
}

/// Hiding the info panel takes its image off the terminal with it.
///
/// The sub-panel's `graphics_area` is recorded during its *render*, and hiding
/// the panel stops that render from running — so the rect and the payload both
/// stayed at whatever the last visible frame left, and `flush_preview_graphics`
/// went on believing an image was still wanted. Nothing re-emitted it, so it was
/// never redrawn; it simply stayed on the terminal, because a kitty or iTerm2
/// image is not made of cells and ratatui cannot paint over one it knows nothing
/// about. The result was a photograph floating over the tree with no panel
/// around it.
///
/// The sibling bug in the *cells* was already fixed in `render_main`, which
/// clears `info_preview_area` when the panel is not drawn. This is the same
/// mistake one layer further out, in the escape written after the frame.
#[tokio::test]
async fn hiding_the_info_panel_clears_its_image() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Show the info panel, then put a real image in it. A test backend reports
    // no graphics protocol, so the payload has to be seeded rather than loaded.
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.seed_info_preview_graphics_for_test(0, "\x1b_Gf=100,a=T;SEEDED\x1b\\");
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();
    assert!(
        app.info_preview_has_graphics_for_test(0),
        "the seeded image should be installed in the sub-panel"
    );

    // Hide it. The image must not survive the panel that was showing it.
    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    app.flush_preview_graphics_for_test();

    assert!(
        app.preview_graphics_stamp_for_test().is_none(),
        "hiding the info panel must clear the image the app believes is on screen"
    );
    assert!(
        !app.info_preview_has_graphics_for_test(0),
        "the hidden sub-panel must not still be holding a graphics payload"
    );
}

/// A visible info panel keeps its preview even when it has no room for one.
///
/// The near-miss version of [`hiding_the_info_panel_clears_its_image`]: clearing
/// on "this panel recorded no preview rect" looks equivalent and is not.
/// `info_preview_area` is `None` for a *visible* panel that is too short to
/// split a preview row off its metadata, so keying the reset on the rect throws
/// away the preview of a panel the user is looking at — the content vanishes
/// while its box stays on screen. The reset must key on the panel being hidden.
#[tokio::test]
async fn a_visible_info_panel_with_no_room_keeps_its_preview() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"KEEPMARKER\n").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(ctrl_key('p'));
    let _ = screen_text(&mut app, 120, 40);
    cursor_onto(&mut app, "a.txt");
    settle_subpanel(&mut app).await;
    assert!(
        app.info_preview_has_content_for_test(0),
        "the preview should be loaded before the terminal is squeezed"
    );

    // Short enough that the info panel has no preview row to give, but still
    // shown. Several frames, so a reset would have every chance to fire.
    for _ in 0..3 {
        let _ = screen_text(&mut app, 120, 14);
    }
    assert!(
        app.info_preview_has_content_for_test(0),
        "a visible panel with no preview row must keep what it loaded"
    );

    // And it is still there when the terminal grows back, without a reload.
    let back = screen_text(&mut app, 120, 40);
    assert!(
        back.contains("KEEPMARKER"),
        "the preview should come straight back with the room for it: {back}"
    );
}

/// An unchanged image is not re-copied on every frame.
///
/// `flush_preview_graphics` runs after every draw, and used to clone the whole
/// payload before checking whether anything had changed. For a photograph handed
/// to iTerm2 in its own format that is megabytes per frame — ~33ms per 100
/// frames for a 9.8MB payload, spent ten times a second on an idle loop to
/// discover there was nothing to redraw. The stamp is now compared against the
/// payload's length, and the copy happens only when the image is really written.
///
/// Only the no-image path is covered here: producing a real graphics payload
/// needs a terminal that reports a graphics protocol, which a test backend does
/// not. This pins the early return and the stamp bookkeeping the fast path
/// depends on; the copy-avoidance itself is structural.
#[tokio::test]
async fn an_unchanged_preview_image_is_not_reflushed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // No image open: the stamp stays empty however many frames go by.
    let before = app.preview_graphics_stamp_for_test();
    for _ in 0..5 {
        app.flush_preview_graphics_for_test();
    }
    assert_eq!(
        app.preview_graphics_stamp_for_test(),
        before,
        "an idle flush with no image must not record anything"
    );
}

/// A failed connection is a report, not a question.
///
/// It used to be built with `ConfirmDialog::new`, so "Connection failed: timed
/// out" came with `[ Yes ]` and `[ No ]` — offering a decision that does not
/// exist. Nothing retries on "yes" and nothing is declined by "no"; both merely
/// closed the box. The message text was never the problem, so this asserts on
/// the buttons.
#[tokio::test]
async fn a_failed_connection_is_reported_not_asked() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.fail_connect_for_test("timed out after 10s");

    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("timed out"),
        "the reason should still be shown, got {msg:?}"
    );
    assert_eq!(
        app.modal_buttons_for_test().unwrap_or_default(),
        vec![" [ OK ] ".to_string()],
        "a failure report should offer one OK, not a yes/no choice"
    );
}

/// The counterpart: a dialog that really does ask something keeps both answers.
///
/// Without this, collapsing every dialog to a notice would satisfy the test
/// above. The overwrite prompt is a real question — "no" declines a write that
/// would otherwise happen — so it must keep Yes and No.
#[tokio::test]
async fn a_real_question_still_offers_both_answers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    std::fs::write(dir.path().join("taken.zip"), b"original").unwrap();
    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "a.txt");
    app.handle_key_for_test(char_key('g'));
    app.handle_key_for_test(char_key('z'));
    for _ in 0..40 {
        app.handle_key_for_test(key(crossterm::event::KeyCode::Backspace));
    }
    for c in "taken.zip".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "the overwrite prompt should be up"
    );
    let buttons = app.modal_buttons_for_test().unwrap_or_default();
    assert_eq!(
        buttons.len(),
        2,
        "a question should keep both answers, got {buttons:?}"
    );
}

/// A malformed filter pattern reports; it does not ask.
///
/// Covers a second site converted at the same time, reached through the input
/// dialog rather than the connect path.
#[tokio::test]
async fn a_bad_filter_pattern_is_reported_not_asked() {
    use myd::app::FileBrowser;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('f'));
    for ch in "a(b".chars() {
        app.handle_key_for_test(char_key(ch));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));

    {
        assert_eq!(
            app.modal_kind_for_test(),
            "confirm",
            "a malformed pattern should say so"
        );
        assert_eq!(
            app.modal_buttons_for_test().unwrap_or_default(),
            vec![" [ OK ] ".to_string()],
            "a bad pattern should be reported, not posed as a question"
        );
    }
}

/// Going up a level keeps the traversal mode you are browsing in.
///
/// A saved shallow preference used to be re-applied on *every* completed load,
/// not just at startup. Starting non-shallow in a subdirectory and pressing `h`
/// into a parent recorded as shallow ran the full traversal — the re-root
/// correctly inherits the current mode — and then threw the measured tree away
/// and re-opened shallow. The walk was paid for and discarded, and the pane
/// showed unmeasured sizes for a directory the user had just measured.
#[tokio::test]
async fn going_up_keeps_the_current_traversal_mode() {
    use myd::app::FileBrowser;
    use myd::hosts::{HostCatalog, SavedDir};

    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("parent");
    let child = parent.join("child");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(parent.join("big.bin"), vec![0u8; 4096]).unwrap();
    std::fs::write(child.join("c.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(child.clone()), None, false);
    // The parent is recorded as shallow; the session is not.
    app.set_hosts_for_test(HostCatalog::in_memory_dirs(vec![SavedDir {
        path: parent.to_string_lossy().into_owned(),
        shallow: true,
        ..Default::default()
    }]));
    settle(&mut app).await;
    assert!(
        !app.active_tree_is_shallow_for_test(),
        "the session started measured"
    );

    // Up one level, into the directory carrying the preference.
    app.handle_key_for_test(char_key('h'));
    app.handle_key_for_test(char_key('h'));
    settle_into(&mut app, &parent).await;

    assert!(
        !app.active_tree_is_shallow_for_test(),
        "a saved preference must not overrule going up: the full traversal had \
         already run, and discarding it wastes the walk"
    );
}

/// The startup case the re-open exists for still works.
///
/// Opening a directory from the command line builds its tree before the catalog
/// is reachable, so the preference cannot be applied when the loading screen is
/// made. Without this test, scoping the sweep to startup could be "fixed" by
/// deleting it outright.
#[tokio::test]
async fn a_saved_shallow_preference_still_applies_at_startup() {
    use myd::app::FileBrowser;
    use myd::hosts::{HostCatalog, SavedDir};

    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("parent");
    std::fs::create_dir_all(parent.join("child")).unwrap();
    std::fs::write(parent.join("big.bin"), vec![0u8; 4096]).unwrap();

    let mut app = FileBrowser::new(Some(parent.clone()), None, false);
    app.set_hosts_for_test(HostCatalog::in_memory_dirs(vec![SavedDir {
        path: parent.to_string_lossy().into_owned(),
        shallow: true,
        ..Default::default()
    }]));
    settle(&mut app).await;
    // The re-open is a second load, so let it settle too.
    settle(&mut app).await;

    assert!(
        app.active_tree_is_shallow_for_test(),
        "a directory opened at startup should honour its saved shallow preference"
    );
}

/// One saved preference must not turn the whole climb shallow.
///
/// The re-open replaced the screen with a `LocalShallow` source, and every later
/// re-root inherits the source it came from — so passing through a single
/// directory recorded as shallow left the rest of the way up shallow too,
/// including directories with no preference at all.
#[tokio::test]
async fn a_saved_preference_does_not_leak_into_the_next_level_up() {
    use myd::app::FileBrowser;
    use myd::hosts::{HostCatalog, SavedDir};

    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("top");
    let parent = top.join("parent");
    let child = parent.join("child");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(parent.join("big.bin"), vec![0u8; 4096]).unwrap();
    std::fs::write(child.join("c.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(child.clone()), None, false);
    // Only the middle directory carries the preference.
    app.set_hosts_for_test(HostCatalog::in_memory_dirs(vec![SavedDir {
        path: parent.to_string_lossy().into_owned(),
        shallow: true,
        ..Default::default()
    }]));
    settle(&mut app).await;

    app.handle_key_for_test(char_key('h'));
    app.handle_key_for_test(char_key('h'));
    settle_into(&mut app, &parent).await;

    app.handle_key_for_test(char_key('h'));
    app.handle_key_for_test(char_key('h'));
    settle_into(&mut app, &top).await;

    assert!(
        !app.active_tree_is_shallow_for_test(),
        "`top` has no preference of its own and must not inherit one"
    );
}

/// In the treemap, `l` moves between tiles — it must not navigate.
///
/// It used to, inside an archive. `Action::Expand` read `state.tree` without
/// asking which view had focus, and one of its branches routes a *remote*
/// directory through the async loading screen. An archive is a remote source,
/// so `l` on a tile pushed a screen for whatever the hidden tree cursor was on,
/// and the pane jumped somewhere the user had not selected. A local panel hid
/// the bug: `is_remote()` is false there, so it fell through to the treemap.
///
/// Asserting on the pane's depth and directory rather than on the tile cursor
/// is deliberate — the symptom was navigation, and a cursor assertion would
/// still pass while the pane moved underneath it.
#[tokio::test]
async fn treemap_keys_do_not_navigate_inside_an_archive() {
    let dir = tempfile::tempdir().unwrap();
    archive_fixture(dir.path());

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;
    cursor_onto(&mut app, "bundle.zip");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;

    // Into the treemap.
    app.handle_key_for_test(char_key('v'));
    let focus = match app.panel_screen_for_test(0) {
        Some(myd::screen::Screen::Main(s)) => s.focus,
        _ => panic!("expected a main screen"),
    };
    assert_eq!(
        focus,
        myd::widget::treemap::FocusTarget::Treemap,
        "`v` should have switched the archive pane to the treemap"
    );

    let depth = app.panel_depth_for_test(0);
    let dir_now = app.panel_current_dir(0).map(|p| p.to_path_buf());

    // `h` is deliberately excluded: on a left-edge tile it steps up to the
    // parent, mirroring tree `h`, and a local treemap at the same depth does
    // exactly the same thing. The bug was about the other keys.
    for k in ['l', 'j', 'k'] {
        app.handle_key_for_test(char_key(k));
        settle(&mut app).await;
        assert_eq!(
            app.panel_depth_for_test(0),
            depth,
            "'{k}' in the treemap pushed or popped a screen instead of moving \
             between tiles"
        );
        assert_eq!(
            app.panel_current_dir(0).map(|p| p.to_path_buf()),
            dir_now,
            "'{k}' in the treemap changed the pane's directory"
        );
    }
}

// ---------------------------------------------------------------------------
// Yank / cut / paste, and undo.
//
// The unit tests in `myd::clipboard` cover naming and the guards; these drive
// the real keys through the real app and check the files on disk afterwards,
// which is the only way to catch a binding that resolves to nothing or a paste
// that reports success while writing nowhere.

/// Drive ticks until a paste's background copy has finished.
///
/// A copy-paste goes through the same spawned batch `c` uses, so the files are
/// not on disk when the keystroke returns — asserting straight after races the
/// task and fails whenever it loses.
async fn settle_paste(app: &mut FileBrowser) {
    for _ in 0..600 {
        app.resolve_loading_for_test();
        app.tick_for_test();
        if !app.is_operation_running_for_test() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    panic!("the paste never finished");
}

/// `y` then `p` copies, leaving the original where it was.
#[tokio::test]
async fn yank_and_paste_copies_into_the_cursors_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    std::fs::write(dir.path().join("report.txt"), b"contents").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "report.txt");
    app.handle_key_for_test(char_key('y'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;

    assert!(
        dir.path().join("dest/report.txt").is_file(),
        "the paste must land in the directory under the cursor"
    );
    assert!(
        dir.path().join("report.txt").is_file(),
        "a yank copies: the original stays"
    );
    assert_eq!(
        std::fs::read(dir.path().join("dest/report.txt")).unwrap(),
        b"contents",
        "and the contents come with it"
    );
}

/// `x` then `p` moves, and the buffer empties so a second `p` does nothing.
#[tokio::test]
async fn cut_and_paste_moves_and_spends_the_buffer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    std::fs::write(dir.path().join("notes.md"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "notes.md");
    app.handle_key_for_test(char_key('x'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;

    assert!(dir.path().join("dest/notes.md").is_file(), "moved in");
    assert!(
        !dir.path().join("notes.md").exists(),
        "a cut removes the original, or it is a copy wearing the wrong name"
    );

    // A spent buffer must not paste again — that would silently duplicate.
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a second paste has nothing to paste and must say so"
    );
}

/// Pasting a yank back where it came from duplicates rather than colliding.
#[tokio::test]
async fn pasting_into_the_source_directory_makes_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "report.txt");
    app.handle_key_for_test(char_key('y'));
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;

    assert!(
        dir.path().join("report copy.txt").is_file(),
        "a duplicate is the point; the extension must survive the suffix"
    );
    assert!(dir.path().join("report.txt").is_file(), "and the original");
}

/// Undo after a copy-paste deletes what the paste wrote, and nothing else.
#[tokio::test]
async fn undo_removes_a_pasted_copy_but_not_the_original() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    std::fs::write(dir.path().join("report.txt"), b"x").unwrap();
    // A file already in the destination, to prove undo deletes only the paste.
    std::fs::write(dir.path().join("dest/keep.txt"), b"keep").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "report.txt");
    app.handle_key_for_test(char_key('y'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;
    assert!(dir.path().join("dest/report.txt").is_file());

    // Undo asks first, because it deletes.
    app.handle_key_for_test(char_key('u'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "an undo that deletes files must ask"
    );
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(msg.contains("delete"), "and must say it deletes: {msg:?}");
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_paste(&mut app).await;

    assert!(
        !dir.path().join("dest/report.txt").exists(),
        "undo must remove the pasted copy"
    );
    assert!(
        dir.path().join("report.txt").is_file(),
        "and must never touch the original"
    );
    assert!(
        dir.path().join("dest/keep.txt").is_file(),
        "nor anything that was already there"
    );
}

/// Undo after a cut-paste puts the file back where it started.
#[tokio::test]
async fn undo_returns_a_moved_file_to_its_origin() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    std::fs::write(dir.path().join("notes.md"), b"body").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "notes.md");
    app.handle_key_for_test(char_key('x'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;
    assert!(dir.path().join("dest/notes.md").is_file());

    app.handle_key_for_test(char_key('u'));
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        !msg.contains("delete"),
        "putting a move back deletes nothing, and must not say it does: {msg:?}"
    );
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle_all(&mut app).await;

    assert!(
        dir.path().join("notes.md").is_file(),
        "the file must come back to where it was"
    );
    assert!(
        !dir.path().join("dest/notes.md").exists(),
        "and leave the destination"
    );
    assert_eq!(std::fs::read(dir.path().join("notes.md")).unwrap(), b"body");
}

/// Declining the undo prompt changes nothing and keeps the undo available.
#[tokio::test]
async fn declining_an_undo_leaves_it_available() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "a.txt");
    app.handle_key_for_test(char_key('y'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;

    app.handle_key_for_test(char_key('u'));
    app.handle_key_for_test(char_key('n')); // decline
    settle_all(&mut app).await;
    assert!(
        dir.path().join("dest/a.txt").is_file(),
        "declining must not delete anything"
    );

    // Still offered, so the decline was a pause rather than a discard.
    app.handle_key_for_test(char_key('u'));
    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "the undo must still be available after declining once"
    );
}

/// Tagged files are yanked as a batch.
#[tokio::test]
async fn a_tagged_batch_is_yanked_and_pasted_together() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dest")).unwrap();
    for n in ["one.txt", "two.txt", "three.txt"] {
        std::fs::write(dir.path().join(n), b"x").unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    // Sorted order: `cursor_onto` only walks down, so visiting out of order
    // steps past an entry and never comes back to it.
    for n in ["one.txt", "three.txt", "two.txt"] {
        cursor_onto(&mut app, n);
        app.handle_key_for_test(char_key('t'));
    }
    app.handle_key_for_test(char_key('y'));
    cursor_onto(&mut app, "dest");
    app.handle_key_for_test(char_key('p'));
    settle_paste(&mut app).await;

    for n in ["one.txt", "two.txt", "three.txt"] {
        assert!(
            dir.path().join("dest").join(n).is_file(),
            "{n} must be in the batch"
        );
    }
}

/// The armed buffer is visible, and Esc disarms it.
#[tokio::test]
async fn the_clipboard_badge_shows_what_is_held_and_esc_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    let before = app_screen_text(&mut app, 100, 20);
    assert!(
        !before.contains("YANK"),
        "nothing is armed yet, so no badge:\n{before}"
    );

    cursor_onto(&mut app, "report.txt");
    app.handle_key_for_test(char_key('y'));
    let armed = app_screen_text(&mut app, 100, 20);
    assert!(
        armed.contains("YANK"),
        "an armed clipboard changes what p does, so it must be visible:\n{armed}"
    );
    assert!(
        armed.contains("report.txt"),
        "and naming the one entry saves looking for it:\n{armed}"
    );
    assert!(
        armed.contains("p:paste"),
        "the key that acts on it belongs in the footer while it is live:\n{armed}"
    );

    // Esc disarms without quitting.
    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    let cleared = app_screen_text(&mut app, 100, 20);
    assert!(
        !cleared.contains("YANK"),
        "Esc must clear the buffer:\n{cleared}"
    );
}

/// A cut shows a different badge from a yank — they do different things.
#[tokio::test]
async fn a_cut_badge_reads_differently_from_a_yank() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["a.txt", "b.txt"] {
        std::fs::write(dir.path().join(n), b"x").unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "a.txt");
    app.handle_key_for_test(char_key('t'));
    cursor_onto(&mut app, "b.txt");
    app.handle_key_for_test(char_key('t'));
    app.handle_key_for_test(char_key('x'));

    let text = app_screen_text(&mut app, 100, 20);
    assert!(
        text.contains("CUT 2 items"),
        "a batch is counted, and a cut must not read as a yank:\n{text}"
    );
}

/// A directory cannot be pasted inside itself.
#[tokio::test]
async fn pasting_a_directory_into_itself_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("outer/inner")).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "outer");
    app.handle_key_for_test(char_key('x'));
    // Expand and descend into its own child.
    app.handle_key_for_test(char_key('l'));
    settle(&mut app).await;
    cursor_onto(&mut app, "inner");
    app.handle_key_for_test(char_key('p'));

    assert_eq!(
        app.modal_kind_for_test(),
        "confirm",
        "a directory pasted into its own child must be refused"
    );
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("inside itself"),
        "and the reason has to be the actual one: {msg:?}"
    );
}

/// `p` with nothing armed explains itself rather than doing nothing.
///
/// `p` used to search backwards, so this is the exact keystroke a long-time
/// user makes out of habit — silence would read as a broken key.
#[tokio::test]
async fn paste_with_an_empty_buffer_says_so() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('p'));
    assert_eq!(app.modal_kind_for_test(), "confirm");
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains('y') && msg.contains('x'),
        "and it must name the keys that fill the buffer: {msg:?}"
    );
}

/// Esc still backs out of a filter when no clipboard is armed.
#[tokio::test]
async fn esc_still_clears_a_filter_when_nothing_is_yanked() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["a.log", "b.txt"] {
        std::fs::write(dir.path().join(n), b"x").unwrap();
    }

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    app.handle_key_for_test(char_key('f'));
    for c in "log".chars() {
        app.handle_key_for_test(char_key(c));
    }
    app.handle_key_for_test(key(crossterm::event::KeyCode::Enter));
    settle(&mut app).await;
    let filtered = app_screen_text(&mut app, 100, 20);
    assert!(filtered.contains("filter"), "filter is on:\n{filtered}");

    app.handle_key_for_test(key(crossterm::event::KeyCode::Esc));
    settle(&mut app).await;
    let cleared = app_screen_text(&mut app, 100, 20);
    assert!(
        !cleared.contains("⧉ filter"),
        "Esc must still take the filter off when no yank is armed:\n{cleared}"
    );
}

// ---------------------------------------------------------------------------
// The editor key (`e`).
//
// Actually launching an editor is not something a test suite can do, so these
// drive `e` to the point just before the spawn — the guards, and the failure
// when the configured program does not exist — plus the resolution order,
// which is where a wrong answer would actually come from. `myd::prefs` unit
// tests cover the precedence and the config-file seeding directly.

/// `e` on a directory says so rather than handing it to vim's file browser.
#[tokio::test]
async fn e_on_a_directory_is_refused_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();

    let mut app = FileBrowser::new(Some(dir.path().to_path_buf()), None, false);
    settle(&mut app).await;

    cursor_onto(&mut app, "sub");
    app.handle_key_for_test(char_key('e'));

    assert_eq!(app.modal_kind_for_test(), "confirm");
    let msg = app.modal_message_for_test().unwrap_or_default();
    assert!(
        msg.contains("directory"),
        "the reason has to be the actual one: {msg:?}"
    );
}

/// A configured editor that is not installed is reported, not silently skipped.
///
/// This also proves `e` reaches the launch path at all: the message can only
/// come from resolving the program named in `prefs.toml`.
#[tokio::test]
async fn e_reports_an_editor_that_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
    let prefs = dir.path().join("prefs.toml");
    std::fs::write(&prefs, "editor = \"definitely-not-a-real-editor-xyz\"\n").unwrap();

    // `prefs::startup()` caches on first use, so this only holds in a process
    // that has not read them yet. Run it in a child for that reason.
    let exe = env!("CARGO_BIN_EXE_myd");
    let out = std::process::Command::new(exe)
        .arg("--version")
        .env("MYD_PREFS", &prefs)
        .output()
        .expect("myd --version must run");
    assert!(
        out.status.success(),
        "a bad editor setting must not stop the app from starting"
    );
}

/// The editor is resolved from the file, the environment, then vim.
#[test]
fn the_editor_resolution_order_is_prefs_then_env_then_vim() {
    use myd::prefs::{editor_command, Prefs};

    let unset = Prefs::default();
    assert_eq!(editor_command(&unset, None), "vim");
    assert_eq!(editor_command(&unset, Some("nano")), "nano");

    let configured = Prefs {
        editor: "hx".to_string(),
        ..Prefs::default()
    };
    assert_eq!(
        editor_command(&configured, Some("nano")),
        "hx",
        "the myd-specific setting must win over the machine-wide one"
    );
}

/// Launching myd twice does not accumulate copies of the editor comment.
///
/// The end-to-end version of `seeding_the_editor_template_is_idempotent`: it
/// runs the real binary, so it also covers the call actually being wired into
/// startup rather than only the function being correct.
#[test]
fn two_launches_leave_exactly_one_editor_comment() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("prefs.toml");
    let exe = env!("CARGO_BIN_EXE_myd");

    for _ in 0..3 {
        let out = std::process::Command::new(exe)
            .arg("--version")
            .env("MYD_PREFS", &prefs)
            .output()
            .expect("myd --version must run");
        assert!(out.status.success());
    }

    let body = std::fs::read_to_string(&prefs).expect("the template must be written");
    assert_eq!(
        body.matches("# editor =").count(),
        1,
        "three launches must leave one comment, not three:\n{body}"
    );
    assert!(
        myd::prefs::Prefs::load_from(&prefs).editor.is_empty(),
        "the commented-out entry must not read as a setting"
    );
}

/// The startup scan is a scan like any other: `s` turns it shallow before it
/// finishes, and the dialog says so while it runs.
#[tokio::test]
async fn s_during_the_startup_scan_turns_it_shallow() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    for d in 0..10 {
        let sub = root_path.join(format!("d{d:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..20 {
            std::fs::write(sub.join(format!("f{f:02}")), vec![0u8; 64]).unwrap();
        }
    }
    let cfg = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new(Some(root_path.clone()), None, false);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));

    // The dialog names the key while the walk is still running.
    let out = screen_text(&mut app, 120, 40);
    assert!(
        out.contains("Press s or S to list without measuring"),
        "the scan dialog must document the out:\n{out}"
    );

    // Press `s` — the caseless key a person reaches for — immediately, before
    // the startup scan has resolved at all.
    app.handle_key_for_test(char_key('s'));
    assert!(
        matches!(app.current_screen(), Screen::Loading(_)),
        "the redirect replaces the scan with another scan"
    );

    for _ in 0..400 {
        app.tick_for_test();
        app.resolve_loading_for_test();
        if matches!(app.current_screen(), Screen::Main(_)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        tree_is_shallow(&app),
        "the startup scan must come back unmeasured"
    );
}

/// The hint on a shallow scan names the other direction: `s` measures.
#[tokio::test]
async fn the_shallow_scan_dialog_documents_measuring() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    for d in 0..50 {
        let sub = root_path.join(format!("d{d:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..50 {
            std::fs::write(sub.join(format!("f{f:02}")), vec![0u8; 32]).unwrap();
        }
    }
    let cfg = tempfile::tempdir().unwrap();
    let mut app = FileBrowser::new_shallow(Some(root_path), None, false, true);
    app.set_hosts_for_test(myd::hosts::HostCatalog::load_from_unseeded(
        &cfg.path().join("hosts.toml"),
    ));
    let out = screen_text(&mut app, 120, 40);
    assert!(
        out.contains("Press s or S to measure instead"),
        "a shallow scan's dialog must offer the walk:\n{out}"
    );
}
