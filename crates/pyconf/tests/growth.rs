//! A long literal must take time in proportion to its length.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use rinx_pyconf::{BoundValue, read_module};

/// The longer literal has this many times as many entries as the shorter one.
const FACTOR: usize = 32;

/// The longer one may take this many times as long as the shorter one, far from
/// the square of `FACTOR`.
const LIMIT: u32 = 32 * 5;

/// The shortest time reading each of `texts` took in a few rounds, which take
/// them in turn, so that a load on the machine meets both. While the second takes
/// too long there are more rounds: a load passes, a slow reader stays slow.
fn shortest_times(texts: &[String; 2]) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 2 && shortest[1] < shortest[0] * LIMIT {
            break;
        }
        for ((text, times), shortest) in texts.iter().zip([20, 1]).zip(&mut shortest) {
            for _ in 0..times {
                let start = Instant::now();
                let reading = read_module(text);
                *shortest = start.elapsed().min(*shortest);
                let value = reading.binding("x").map(|binding| &binding.value);
                assert!(matches!(
                    value,
                    Some(BoundValue::Literal(_) | BoundValue::Partial { .. })
                ));
            }
        }
    }
    shortest
}

#[test]
fn test_a_large_dict_or_set_is_read_in_linear_time() {
    // Given — entries as literals, a dict with a computed value, tuples as keys
    // and a set
    let written = |entry: fn(usize) -> String, last: &str| {
        [500, 500 * FACTOR].map(|count| {
            let mut text = String::from("x = {");
            for index in 0..count {
                let _ = write!(text, "{}, ", entry(index));
            }
            format!("{text}{last}}}\n")
        })
    };
    let cases = [
        written(|index| format!("'k{index}': {index}"), ""),
        written(|index| format!("'k{index}': {index}"), "'last': release"),
        written(|index| format!("('k', {index}): {index}"), ""),
        written(|index| format!("{index}"), ""),
        written(|index| format!("{index}"), "release"),
    ];

    for texts in cases {
        // When
        let [short, long] = shortest_times(&texts);

        // Then
        assert!(
            long < short * LIMIT,
            "{short:?} {long:?}: {}",
            &texts[0][..20]
        );
    }
}
