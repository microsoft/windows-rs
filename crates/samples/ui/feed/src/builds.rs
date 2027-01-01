//! A local stand-in for a build assistant. Generate each report on demand so the sample
//! needs neither a service nor a file of old conversations.

pub const LATEST: usize = 5000;
const BASELINE: usize = 2314;

fn timings(build: usize) -> [usize; 3] {
    [
        30 + build * 7 % 47,
        60 + build * 13 % 89,
        10 + build * 3 % 17,
    ]
}

fn report(build: usize) -> String {
    let [compile, test, package] = timings(build);
    let total = compile + test + package;
    format!(
        "Build {build} finished in {total}s. Compile: {compile}s, tests: {test}s, packaging: {package}s."
    )
}

fn compare(first: usize, second: usize) -> String {
    let a = timings(first);
    let b = timings(second);
    let total = |times: [usize; 3]| times.iter().sum::<usize>();
    let change = total(b) as i32 - total(a) as i32;
    let mut answer = format!(
        "Build {second} took {}s compared with {}s for build {first} ({change:+}s).\n",
        total(b),
        total(a),
    );
    for ((stage, before), after) in ["Compile", "Tests", "Packaging"].into_iter().zip(a).zip(b) {
        answer.push_str(&format!("\n{stage}: {before}s to {after}s"));
    }
    answer
}

pub fn history(index: usize) -> (String, Option<usize>) {
    let build = index / 2 + 1;
    let question = index.is_multiple_of(2);
    let text = match (build, question) {
        (LATEST, true) => format!("Compare builds {BASELINE} and {LATEST}"),
        (LATEST, false) => return (compare(BASELINE, LATEST), Some(BASELINE)),
        (_, true) if build.is_multiple_of(3) => {
            format!("How did build {build} compare to the previous one?")
        }
        (_, false) if build.is_multiple_of(3) => compare(build - 1, build),
        (_, true) if build.is_multiple_of(2) => format!("Break down the time for build {build}."),
        (_, true) => format!("How long did build {build} take?"),
        (_, false) => report(build),
    };
    (text, None)
}

#[derive(Clone)]
pub struct Reply {
    pub text: String,
    pub source: Option<usize>,
}

/// One build number asks for its report. Two ask for a comparison.
pub fn reply(question: &str) -> Reply {
    let builds = question
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let mut numbers = Vec::new();
    for number in builds.take(2) {
        let Ok(build @ 1..=LATEST) = number.parse::<usize>() else {
            return Reply {
                text: format!("I don't have build {number}. Try a number from 1 to {LATEST}."),
                source: None,
            };
        };
        numbers.push(build);
    }
    let text = match numbers.as_slice() {
        [build] => report(*build),
        [a, b] => compare(*a, *b),
        _ => format!(
            "Here's the latest comparison. Ask about one build or enter two numbers \
            to compare them.\n\n{}",
            compare(LATEST - 1, LATEST)
        ),
    };
    Reply {
        text,
        source: numbers.first().copied(),
    }
}
