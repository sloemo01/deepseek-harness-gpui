#[cfg(target_os = "macos")]
fn main() {
    use dsh_client_plugin_tree::{Kind, Runtime};
    use std::{fmt::Write, process::Command, time::Instant};

    const PLUGINS: usize = 40;
    const HELPERS: usize = 60;
    const ROWS: usize = 50;
    let mut source = String::from("const slots = [];");
    for plugin in 0..PLUGINS {
        source.push_str("(() => {");
        for helper in 0..HELPERS {
            write!(
                source,
                "function row{helper}() {{return {{key:'row-{helper}',kind:'text',text:'Plugin {plugin} item {helper}'}};}}\n"
            ).unwrap();
        }
        write!(
            source,
            "slots.push({{key:'{plugin}-sidebar',kind:'stack',children:["
        )
        .unwrap();
        for row in 0..ROWS {
            write!(source, "row{row}(),").unwrap();
        }
        write!(
            source,
            "]}},{{key:'{plugin}-composer',kind:'button',label:'Submit',action:'submit'}},\
             {{key:'{plugin}-overlay',kind:'text',text:'Overlay'}});}})();"
        )
        .unwrap();
    }
    source.push_str("slots;");

    let start = Instant::now();
    let mut runtime = Runtime::new().unwrap();
    let context = start.elapsed();
    let evaluation = runtime.evaluate(&source).unwrap();
    let evaluated_at = start.elapsed();
    let trees = evaluation.extract().unwrap();
    let total = start.elapsed();
    assert_eq!(trees.len(), PLUGINS * 3);
    for slots in trees.chunks_exact(3) {
        assert!(matches!(&slots[0].kind, Kind::Stack(rows) if rows.len() == ROWS));
        assert!(matches!(&slots[1].kind, Kind::Button { .. }));
        assert!(matches!(&slots[2].kind, Kind::Text(_)));
    }

    let ps = Command::new("/bin/ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    assert!(ps.status.success());
    let rss: u64 = String::from_utf8(ps.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    std::hint::black_box((&runtime, &trees));
    println!(
        "plugins={PLUGINS} slots={} src_bytes={} context_ms={:.3} eval_ms={:.3} extract_ms={:.3} total_ms={:.3} rss_kib={rss}",
        trees.len(),
        source.len(),
        context.as_secs_f64() * 1000.0,
        (evaluated_at - context).as_secs_f64() * 1000.0,
        (total - evaluated_at).as_secs_f64() * 1000.0,
        total.as_secs_f64() * 1000.0,
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The JavaScriptCore replacement spike requires macOS.");
    std::process::exit(1);
}
