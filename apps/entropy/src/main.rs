//! `entropy`: the command line of Entropy. All of it is `entropy::cli`, which the window's program runs too.

fn main() {
    entropy::cli::run(std::env::args().skip(1).collect())
}
