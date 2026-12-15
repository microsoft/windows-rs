//! Repeatable `windows-metadata` benchmarks.
//!
//! Run with `cargo run -p tool-bench --release -- [mode] [reps]`, where `mode` is one of `all`
//! (default), `read`, `walk`, `merge`, or `index`. Each line reports the best of `reps` runs.
//! The trailing values are checksums that should not change unless behavior changes.

use std::time::Instant;
use windows_metadata::reader::*;
use windows_metadata::*;

const WIN32: &str = "crates/tools/package/compat/Windows.Win32.winmd";
const WDK: &str = "crates/tools/package/compat/Windows.Wdk.winmd";
const WINRT: &str = "crates/libs/default/Windows.winmd";

fn path(relative: &str) -> String {
    format!("{}/../../../{relative}", env!("CARGO_MANIFEST_DIR"))
}

fn time<T>(label: &str, reps: usize, mut f: impl FnMut() -> T) -> T {
    let mut best = f64::MAX;
    let mut out = None;

    for _ in 0..reps.max(1) {
        let start = Instant::now();
        let result = std::hint::black_box(f());
        best = best.min(start.elapsed().as_secs_f64());
        out = Some(result);
    }

    print!("{label:<40} {:>9.2} ms", best * 1000.0);
    out.unwrap()
}

fn files(paths: &[&str]) -> Vec<File> {
    paths.iter().map(|p| File::read(path(p)).unwrap()).collect()
}

fn walk(index: &Index) -> usize {
    let mut n = 0;

    for ty in index.types() {
        n += ty.name().len() + ty.namespace().len();
        let _ = ty.category();

        let generics: Vec<_> = ty
            .generic_params()
            .map(|p| Type::Generic(p.name().to_string(), p.sequence()))
            .collect();

        for a in ty.attributes() {
            n += a.value().len();
        }

        for f in ty.fields() {
            let _ = f.ty();

            if let Some(c) = f.constant() {
                let _ = c.value();
            }

            for a in f.attributes() {
                n += a.value().len();
            }
        }

        for m in ty.methods() {
            n += m.signature(&generics).types.len();
            let _ = m.impl_map();

            for p in m.params() {
                n += p.name().len();

                for a in p.attributes() {
                    n += a.value().len();
                }
            }

            for a in m.attributes() {
                n += a.value().len();
            }
        }

        for i in ty.interface_impls() {
            let _ = i.interface(&generics);
        }

        n += index.nested(ty).count();
    }

    n
}

fn attributes(index: &Index) -> usize {
    let mut n = 0;

    for ty in index.types() {
        n += ty.has_attribute("ScopedEnumAttribute") as usize;
        n += ty.arches() as usize;

        for f in ty.fields() {
            n += f.has_attribute("ConstAttribute") as usize;
            n += f.arches() as usize;
        }

        for m in ty.methods() {
            n += m.has_attribute("DoesNotReturnAttribute") as usize;

            for p in m.params() {
                n += p.has_attribute("ConstAttribute") as usize;
            }
        }
    }

    n
}

fn lookups(index: &Index, names: &[(String, String)]) -> usize {
    names
        .iter()
        .map(|(ns, n)| index.get(ns, n).count() + index.get_item(ns, n).count())
        .sum()
}

fn members(index: &Index) -> usize {
    index
        .types()
        .map(|t| t.properties().count() + t.events().count())
        .sum()
}

fn read(reps: usize) {
    let sets: [(&str, &[&str]); 3] = [
        ("Win32", &[WIN32]),
        ("WinRT", &[WINRT]),
        ("Win32+Wdk+WinRT", &[WIN32, WDK, WINRT]),
    ];

    for (label, paths) in sets {
        println!("== {label}");
        time("File::read", reps, || files(paths));
        println!();
        let index = time("Index::new", reps, || Index::new(files(paths)));
        println!(
            " types={} items={}",
            index.types().count(),
            index.iter_items().count()
        );
        let arch = time("Index::new_for_architecture(X64)", reps, || {
            Index::new_for_architecture(files(paths), 2)
        });
        println!();
        let count = time("types() X64", reps, || arch.types().count());
        println!(" {count}");

        let names: Vec<(String, String)> = index
            .iter()
            .map(|(namespace, name, _)| (namespace.to_string(), name.to_string()))
            .collect();

        let count = time("get+get_item per name", reps, || lookups(&index, &names));
        println!(" {count}");
        let count = time("attribute probes", reps, || attributes(&index));
        println!(" {count}");
        let count = time("decode walk", reps, || walk(&index));
        println!(" {count}");
        let count = time("properties+events", reps, || members(&index));
        println!(" {count}");
    }
}

fn merge(reps: usize) {
    let out = std::env::temp_dir().join("tool-bench-merge.winmd");
    println!("== merge");

    for (label, input) in [("Win32", WIN32), ("WinRT", WINRT)] {
        time(label, reps, || {
            windows_metadata::merge()
                .input(path(input))
                .output(&out)
                .merge()
                .unwrap();
        });
        let bytes = std::fs::read(&out).unwrap();
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&bytes, &mut hasher);
        println!(
            " {} {:016x}",
            bytes.len(),
            std::hash::Hasher::finish(&hasher)
        );
    }

    let _ = std::fs::remove_file(out);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map_or("all", String::as_str);
    let reps = args.get(2).map_or(5, |r| r.parse().unwrap());

    match mode {
        "all" => {
            read(reps);
            merge(reps);
        }
        "read" => read(reps),
        "merge" => merge(reps),
        "walk" => {
            let index = Index::new(files(&[WIN32, WDK, WINRT]));
            let count = time("decode walk", reps, || walk(&index));
            println!(" {count}");
        }
        "index" => {
            time("Index::new", reps, || {
                Index::new(files(&[WIN32, WDK, WINRT]))
            });
            println!();
        }
        _ => panic!("unknown mode: {mode}"),
    }
}
