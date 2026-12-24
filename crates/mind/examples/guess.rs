//! Reads a network and a file of lessons, and writes what the network thinks of each position, and to a third file how the mean square of the
//! error changes with each number of the network. `train/check.py` compares both with PyTorch.

use mind::net::{Net, seen};
use mind::school::{Lesson, RECORD};

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let [net, lessons] = std::array::from_fn(|i| std::fs::read(&names[i]).expect("a file to read"));
    let net = Net::read(&net).expect("a network");
    let mut slope = Net::zero(net.squares);
    let records = lessons.as_chunks::<RECORD>().0;
    for lesson in records.iter().map(Lesson::read) {
        let p = &lesson.position;
        println!("{}", net.guess(&net.sums(p), p.turn));
        let [mine, theirs] = [p.turn, 1 - p.turn].map(|side| {
            let mut rows = Vec::new();
            seen(p, net.squares, side, |row| rows.push(row));
            rows
        });
        net.learn(&mine, &theirs, lesson.worth, &mut slope);
    }
    slope.parts().into_iter().flatten().for_each(|n| *n /= records.len() as f32);
    std::fs::write(&names[2], slope.write()).expect("a file to write");
}
