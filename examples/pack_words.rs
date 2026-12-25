//! Builds `data/words.bin`: pack_words letters.bin lexicon.txt words.bin

use infotransfer::words::{Words, pack, sounds, spelled};

fn main() {
    let path: Vec<String> = std::env::args().skip(1).collect();
    let lexicon = std::fs::read_to_string(&path[1]).expect("read the lexicon");
    let file = pack(&std::fs::read(&path[0]).expect("read the network"), &lexicon).expect("a letters file");
    let words = Words::new(&file).expect("the packed file opens again");
    let wrong = lexicon.lines().filter_map(|l| l.split_once(' ')).filter(|(word, said)| {
        let said = sounds(&said.replace(' ', ""));
        let got = word.split_once('#').map_or_else(|| Some(words.say(word)), |(w, r)| words.say_as(w, r.chars().next()?));
        got != Some(said) || !words.knows(word)
    });
    println!("{} bytes, {} words said wrongly", file.len(), wrong.count());
    for word in path.iter().skip(3) {
        println!("{word} {} {}", words.knows(word), spelled(&words.say(word)));
    }
    std::fs::write(&path[2], file).expect("write the result");
}
