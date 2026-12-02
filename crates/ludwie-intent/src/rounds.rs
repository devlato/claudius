//! The rounds the evals measure the readings and the request model on that are not examples the readings learn from:
//! requests typed with a slip, requests that ask for no change, and the rounds of questions. They are kept out of the
//! repository, which is public: a round read by anyone but its scores is spent. They live in a folder of their own
//! (`LUDWIE_ROUNDS`; the private request-model repository's `rounds/`), one file each, read when an eval asks for
//! them. The app does not use them. The lessons are kept from every one of them (`held_out`), and the tuning commands
//! that write lessons stop when the folder is not there (`dir`), so that a round measures only what was never taught.
//!
//! The files: `sealed-slips1.jsonl` and `sealed-slips2.jsonl` (requests typed with a slip, as examples),
//! `sealed-round8.jsonl`, `sealed-round9.jsonl` and `sealed-round11.jsonl` to `sealed-round14.jsonl` (rounds of
//! requests, as examples), `sealed-no-change1.txt`, `no-change2.txt`, `no-change3.txt` and `sealed-no-change11.txt` to
//! `sealed-no-change14.txt` (requests that ask for no change, a line each), `sealed-questions1.tsv` to
//! `sealed-questions4.tsv`, `questions5.tsv`, `sealed-questions6.tsv`, `sealed-questions7.tsv`,
//! `sealed-question-slips1.tsv` and `sealed-question-slips2.tsv` (a question, a tab and the plain question it asks),
//! and `sealed-questions8.tsv` and `sealed-questions9.tsv` (the song it was typed on, the question and the plain
//! question, tabs between). A name without `sealed-` is an open round, whose misses may be read.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::ask::Example;

/// The folder of the rounds (`LUDWIE_ROUNDS`), if this computer has it.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("LUDWIE_ROUNDS").map(PathBuf::from).filter(|d| d.is_dir())
}

/// what a round's reading says when the rounds are not on this computer
const NOT_HERE: &str = "the evaluation rounds are not on this computer: LUDWIE_ROUNDS names their folder (the private \
                        request-model repository's rounds/)";

/// The round in file `name` of the rounds' folder, read the first time it is asked for and kept for the program's life
/// (so that a round's items borrow as long as the program runs, as the rounds written into the code did).
fn file(name: &'static str) -> &'static str {
    static READ: OnceLock<Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
    let mut read = READ.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    read.entry(name).or_insert_with(|| {
        let dir = dir().unwrap_or_else(|| panic!("{NOT_HERE}"));
        let text = std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("rounds/{name}: {e}"));
        Box::leak(text.into_boxed_str())
    })
}

/// a round kept for the program's life, as the rounds written into the code were
fn kept<T>(items: Vec<T>) -> &'static [T] {
    Box::leak(items.into_boxed_slice())
}

fn examples(name: &'static str) -> Vec<Example> {
    file(name).lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn lines(name: &'static str) -> Vec<&'static str> {
    file(name).lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// the questions of a round kept as lines of a question, a tab and the plain question it asks
fn tabbed(name: &'static str) -> Vec<(&'static str, &'static str)> {
    file(name).lines().filter_map(|l| l.split_once('\t')).map(|(q, plain)| (q.trim(), plain.trim())).collect()
}

/// the questions of a round kept as lines of the song, the question and the plain question it asks, tabs between
fn tabbed_on_songs(name: &'static str) -> Vec<(&'static str, &'static str, &'static str)> {
    file(name)
        .lines()
        .filter_map(|l| {
            let mut cols = l.splitn(3, '\t');
            Some((cols.next()?.trim(), cols.next()?.trim(), cols.next()?.trim()))
        })
        .collect()
}

/// Requests typed with a slip (a letter left out, one too many, one for another, two side by side swapped), written on
/// 16 November 2026 with round 8, while the model that first learnt slips was taught and before it was measured: how
/// the model reads words as they are typed (`LUDWIE_NEEDLE_SET=slips`). Like round 8, only their score is read.
pub fn slips() -> Vec<Example> {
    examples("sealed-slips1.jsonl")
}

/// Requests that ask for no change to the song, none of them taught: what the rules read nothing for, the model is
/// asked about, and it should offer nothing either (sealed).
pub fn no_change_1() -> &'static [&'static str] {
    static R: OnceLock<&'static [&'static str]> = OnceLock::new();
    R.get_or_init(|| kept(lines("sealed-no-change1.txt")))
}

/// The first round of questions about the song, each with the plain question it asks (sealed).
pub fn question_round_1() -> &'static [(&'static str, &'static str)] {
    static R: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
    R.get_or_init(|| kept(tabbed("sealed-questions1.tsv")))
}

/// The second round of questions (sealed).
pub fn question_round_2() -> &'static [(&'static str, &'static str)] {
    static R: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
    R.get_or_init(|| kept(tabbed("sealed-questions2.tsv")))
}

/// The third round of questions (sealed).
pub fn question_round_3() -> &'static [(&'static str, &'static str)] {
    static R: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
    R.get_or_init(|| kept(tabbed("sealed-questions3.tsv")))
}

/// Questions typed with a slip, the first round (sealed).
pub fn question_slips_1() -> &'static [(&'static str, &'static str)] {
    static R: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
    R.get_or_init(|| kept(tabbed("sealed-question-slips1.tsv")))
}

/// The fourth round of questions (sealed).
pub fn question_round_4() -> &'static [(&'static str, &'static str)] {
    static R: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
    R.get_or_init(|| kept(tabbed("sealed-questions4.tsv")))
}

/// The second round of slips, written on 19 November 2026 with round 11 (sealed); any that a lesson said word for
/// word, slots and all, were taken out before it was used.
pub fn slips_2() -> Vec<Example> {
    examples("sealed-slips2.jsonl")
}

/// Round 11, written on 19 November 2026 by an agent from a brief alone (no lesson, no round, no code; the brief round
/// 10's, with a new set of requests), before the model taught after it: sealed, so that only its score is read.
pub fn round_11() -> Vec<Example> {
    examples("sealed-round11.jsonl")
}

/// the requests that ask for no change written with round 11 (sealed)
pub fn no_change_11() -> Vec<&'static str> {
    lines("sealed-no-change11.txt")
}

/// the sixth round of questions, written and sealed with round 11
pub fn question_round_6() -> Vec<(&'static str, &'static str)> {
    tabbed("sealed-questions6.tsv")
}

/// Round 12, written on 27 November 2026 by two agents from a brief alone (round 11's, on the same song, thirty
/// requests of each kind between them), each request labelled again by a third agent that saw neither writer's
/// labels, and kept where the labels agree and no lesson says it word for word, before the model taught after it:
/// sealed, so that only its score is read.
pub fn round_12() -> Vec<Example> {
    examples("sealed-round12.jsonl")
}

/// the requests that ask for no change written with round 12 (sealed)
pub fn no_change_12() -> Vec<&'static str> {
    lines("sealed-no-change12.txt")
}

/// the seventh round of questions, written, labelled and sealed with round 12
pub fn question_round_7() -> Vec<(&'static str, &'static str)> {
    tabbed("sealed-questions7.tsv")
}

/// the second round of questions typed with a slip, written and sealed with the second round of slips
pub fn question_slips_2() -> Vec<(&'static str, &'static str)> {
    tabbed("sealed-question-slips2.tsv")
}

/// the second round of requests that ask for no change, written with the second round of slips (open)
pub fn no_change_2() -> Vec<&'static str> {
    lines("no-change2.txt")
}

/// Requests of round 10 that its song cannot do (open): written as changes (less delay on the strings, the kick and
/// the bass to the middle, the guitar into a banjo, the strings into flutes, a marimba on the whistle), on a song whose
/// strings have no delay, whose kick and bass are in the middle already, and with no banjo, flute or marimba to swap
/// to. What is right on that song is no change, so they are measured with the requests that ask for none.
pub fn no_change_3() -> Vec<&'static str> {
    lines("no-change3.txt")
}

/// the fifth round of questions, written with the second round of slips (open)
pub fn question_round_5() -> Vec<(&'static str, &'static str)> {
    tabbed("questions5.tsv")
}

/// The thirteenth round (27 November 2026): requests on three songs, Night Bus, Copper Sun (lo-fi) and Glass Harbour
/// (drum and bass), written by three agents who saw only a brief and labelled again apart by a fourth, kept where
/// writer and labeller agree and where no lesson says them word for word. Each says the song it was typed on (`song`).
/// Sealed: read only through its score.
pub fn round_13() -> Vec<Example> {
    examples("sealed-round13.jsonl")
}

/// the requests that ask for no change written, labelled and sealed with round 13
pub fn no_change_13() -> Vec<&'static str> {
    lines("sealed-no-change13.txt")
}

/// the eighth round of questions, written, labelled and sealed with round 13: each the song it was typed on, the
/// question as typed and the plain question it asks
pub fn question_round_8() -> Vec<(&'static str, &'static str, &'static str)> {
    tabbed_on_songs("sealed-questions8.tsv")
}

/// The fourteenth round (28 November 2026), written, labelled and kept as round 13 was, on its three songs. Sealed:
/// read only through its score.
pub fn round_14() -> Vec<Example> {
    examples("sealed-round14.jsonl")
}

/// the requests that ask for no change written, labelled and sealed with round 14
pub fn no_change_14() -> Vec<&'static str> {
    lines("sealed-no-change14.txt")
}

/// the ninth round of questions, written, labelled and sealed with round 14: each the song it was typed on, the
/// question as typed and the plain question it asks
pub fn question_round_9() -> Vec<(&'static str, &'static str, &'static str)> {
    tabbed_on_songs("sealed-questions9.tsv")
}

/// Rounds 8 and 9, written as examples with their set (`round8`, `round9`) before the model taught after each, and
/// sealed: kept apart from the open examples of `data/asks.jsonl`.
pub fn examples_sealed() -> Vec<Example> {
    let mut all = examples("sealed-round8.jsonl");
    all.extend(examples("sealed-round9.jsonl"));
    all
}

/// Every request and question the evals measure on, in lower case: the examples held out in a set and, where the
/// rounds are on this computer (`dir`), the slips, the requests that ask for no change and every round of questions.
/// No lesson is one of them (`teach::lessons`). The tuning commands that write lessons stop without the rounds, so
/// that what they teach is kept from every round.
pub fn held_out() -> HashSet<String> {
    let said = |q: &str| q.trim().to_lowercase();
    let examples_held = crate::ask::examples().into_iter().filter(|e| e.set.is_some()).map(|e| said(&e.ask));
    if dir().is_none() {
        return examples_held.collect();
    }
    let questions = question_round_1()
        .iter()
        .chain(question_round_2())
        .chain(question_round_3())
        .chain(question_slips_1())
        .chain(question_round_4());
    examples_held
        .chain(examples_sealed().into_iter().map(|e| said(&e.ask)))
        .chain(slips().into_iter().chain(slips_2()).map(|e| said(&e.ask)))
        .chain(no_change_1().iter().map(|q| said(q)))
        .chain(no_change_2().into_iter().map(said))
        .chain(no_change_3().into_iter().map(said))
        .chain(no_change_11().into_iter().map(said))
        .chain(round_11().into_iter().map(|e| said(&e.ask)))
        .chain(round_12().into_iter().chain(round_13()).chain(round_14()).map(|e| said(&e.ask)))
        .chain(no_change_12().into_iter().chain(no_change_13()).chain(no_change_14()).map(said))
        .chain(question_round_6().into_iter().chain(question_round_7()).map(|(q, _)| said(q)))
        .chain(question_round_8().into_iter().chain(question_round_9()).map(|(_, q, _)| said(q)))
        .chain(questions.map(|(q, _)| said(q)))
        .chain(question_slips_2().into_iter().chain(question_round_5()).map(|(q, _)| said(q)))
        .collect()
}
