//! Every script and page-level style the kits add is declared on the registry, so a
//! page rendered with `Engine::assets` links it rather than carrying it.

use irender_html::{AssetContent, Registry};
use std::{collections::BTreeSet, fs};

fn registry() -> Registry {
    let mut r = Registry::with_builtins();
    irender_ui_kit::register(&mut r);
    irender_chart_kit::register(&mut r);
    irender_flow_kit::register(&mut r);
    irender_markdown_kit::register(&mut r);
    irender_map_kit::register(&mut r);
    irender_twin_kit::register(&mut r);
    irender_icon_kit::register(&mut r);
    r
}

/// The names the kits' sources pass to `global_js("…"` and `global_css("…"`.
fn added(call: &str) -> BTreeSet<String> {
    let crates = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let mut names = BTreeSet::new();
    for dir in fs::read_dir(crates).unwrap() {
        let dir = dir.unwrap().path();
        let kit = dir.file_name().unwrap().to_string_lossy().into_owned();
        if !kit.ends_with("-kit") {
            continue;
        }
        for file in fs::read_dir(dir.join("src")).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "rs") {
                let src = fs::read_to_string(&file).unwrap();
                for (i, _) in src.match_indices(&format!("{call}(\"")) {
                    let rest = &src[i + call.len() + 2..];
                    names.insert(rest[..rest.find('"').unwrap()].to_string());
                }
            }
        }
    }
    names
}

#[test]
fn every_kit_script_and_style_is_declared() {
    let r = registry();
    let declared = |script: bool| -> BTreeSet<String> {
        r.assets().filter(|a| matches!(a.content, AssetContent::Script(_)) == script).map(|a| a.name.to_string()).collect()
    };
    let (scripts, styles) = (declared(true), declared(false));
    let missing: Vec<_> = added(".global_js").into_iter().chain(added(".early_js")).filter(|n| !scripts.contains(n)).collect();
    assert!(missing.is_empty(), "scripts not declared with `Registry::script`: {missing:?}");
    let missing: Vec<_> = added(".global_css").into_iter().filter(|n| !styles.contains(n)).collect();
    assert!(missing.is_empty(), "styles not declared with `Registry::style`: {missing:?}");
    assert!(scripts.len() > 90, "{}", scripts.len());
}

#[test]
fn asset_files_have_one_name_each() {
    let mut files = BTreeSet::new();
    for a in registry().assets() {
        assert!(files.insert(a.file.clone()), "{} twice", a.file);
    }
}
