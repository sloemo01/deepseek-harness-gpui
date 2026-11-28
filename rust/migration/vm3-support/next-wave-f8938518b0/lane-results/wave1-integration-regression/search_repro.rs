#[path = "/Users/devin/dsh-main-f893/rust/crates/client/ui-core/src/workspace/text_search.rs"]
mod text_search;
use text_search::{strip, SearchKeys, TextSearchIndex};

fn index<'a>(items: Vec<&'a str>) -> TextSearchIndex<&'a str> {
    TextSearchIndex::new(items, |s: &&str| SearchKeys { fuzzy: vec![(*s).into()], substring: vec![] })
}

#[test]
fn oracle_regressions_in_f893_baseline() {
    let camel = index(vec!["FooBar", "foo build"]);
    assert_eq!(camel.search("br"), vec!["FooBar"]);
    assert_eq!(strip("Café"), "Cafe");
    let ranked = index(vec!["filter", "f-t-r-x"]);
    assert_eq!(ranked.search("ftr"), vec!["f-t-r-x", "filter"]);
    let cpt = index(vec!["compact", "Refactor build", "Copy transcript"]);
    assert_eq!(cpt.search("cpt"), vec!["Copy transcript", "compact"]);
}

fn main() {}
