//! Punycode, the ASCII form of a label in an international domain name
//! (RFC 3492).
//!
//! Only the code itself, as markdown-it uses it. The crate `idna` has it too,
//! but depends on Unicode's tables for checking and mapping a name, which
//! markdown-it does not do.

const BASE: u32 = 36;
const T_MIN: u32 = 1;
const T_MAX: u32 = 26;
const SKEW: u32 = 38;
const DAMP: u32 = 700;
const INITIAL_BIAS: u32 = 72;
/// The first character that is not ASCII.
const INITIAL_CHARACTER: u32 = 128;

/// `label` in Punycode, without `xn--`. `None` when the numbers get too large,
/// which takes a label of thousands of characters.
pub(crate) fn encode(label: &str) -> Option<String> {
    let mut encoded: String = label.chars().filter(char::is_ascii).collect();
    let ascii = u32::try_from(encoded.len()).ok()?;
    if ascii > 0 {
        encoded.push('-');
    }
    let mut others: Vec<u32> = label
        .chars()
        .filter(|character| !character.is_ascii())
        .map(u32::from)
        .collect();
    others.sort_unstable();
    others.dedup();

    let mut next = INITIAL_CHARACTER;
    let mut bias = INITIAL_BIAS;
    let mut delta: u32 = 0;
    let mut handled = ascii;
    for other in others {
        delta = delta.checked_add((other - next).checked_mul(handled + 1)?)?;
        next = other;
        for character in label.chars().map(u32::from) {
            if character < next {
                delta = delta.checked_add(1)?;
            } else if character == next {
                push_number(delta, bias, &mut encoded);
                bias = adapted_bias(delta, handled + 1, handled == ascii);
                delta = 0;
                handled += 1;
            }
        }
        delta = delta.checked_add(1)?;
        next += 1;
    }
    Some(encoded)
}

/// The label that `encoded`, without `xn--`, stands for, or `None` if it is not
/// Punycode.
pub(crate) fn decode(encoded: &str) -> Option<String> {
    let (ascii, numbers) = encoded.rsplit_once('-').unwrap_or(("", encoded));
    if !ascii.is_ascii() {
        return None;
    }
    let mut label: Vec<char> = ascii.chars().collect();
    let mut digits = numbers.bytes();
    let mut next = INITIAL_CHARACTER;
    let mut bias = INITIAL_BIAS;
    let mut place: u32 = 0;
    let mut is_first = true;
    while digits.len() > 0 {
        let delta = read_number(&mut digits, bias)?;
        let length = u32::try_from(label.len()).ok()? + 1;
        place = place.checked_add(delta)?;
        next = next.checked_add(place / length)?;
        place %= length;
        label.insert(place as usize, char::from_u32(next)?);
        place += 1;
        bias = adapted_bias(delta, length, is_first);
        is_first = false;
    }
    Some(label.into_iter().collect())
}

/// The highest digit that ends a number at the digit with the weight `k`.
fn threshold(k: u32, bias: u32) -> u32 {
    k.saturating_sub(bias).clamp(T_MIN, T_MAX)
}

/// Appends `number` as a sequence of digits, the least significant first.
fn push_number(number: u32, bias: u32, output: &mut String) {
    let mut left = number;
    let mut k = BASE;
    loop {
        let threshold = threshold(k, bias);
        if left < threshold {
            output.push(digit(left));
            return;
        }
        let above = left - threshold;
        output.push(digit(threshold + above % (BASE - threshold)));
        left = above / (BASE - threshold);
        k += BASE;
    }
}

/// Reads what [`push_number`] writes.
fn read_number(digits: &mut impl Iterator<Item = u8>, bias: u32) -> Option<u32> {
    let mut number: u32 = 0;
    let mut weight: u32 = 1;
    let mut k = BASE;
    loop {
        let value = char::from(digits.next()?).to_digit(BASE)?;
        // `to_digit` counts 0 to 9 first, Punycode the letters.
        let value = if value < 10 { value + 26 } else { value - 10 };
        number = number.checked_add(value.checked_mul(weight)?)?;
        let threshold = threshold(k, bias);
        if value < threshold {
            return Some(number);
        }
        weight = weight.checked_mul(BASE - threshold)?;
        k += BASE;
    }
}

/// The digit for `value`: `a` to `z`, then `0` to `9`.
fn digit(value: u32) -> char {
    let rotated = if value < 26 { value + 10 } else { value - 26 };
    char::from_digit(rotated, BASE).unwrap_or_default()
}

/// The bias after `delta`, the number for the `handled`th character.
fn adapted_bias(delta: u32, handled: u32, is_first: bool) -> u32 {
    let mut delta = delta / if is_first { DAMP } else { 2 };
    delta += delta / handled;
    let mut k = 0;
    while delta > (BASE - T_MIN) * T_MAX / 2 {
        delta /= BASE - T_MIN;
        k += BASE;
    }
    k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Labels and their encoding by Python's `punycode` codec, the third and
    /// fourth of which are examples of RFC 3492.
    const LABELS: [(&str, &str); 7] = [
        ("münchen", "mnchen-3ya"),
        ("ü", "tda"),
        ("他们为什么不说中文", "ihqwcrb4cv8a8dqg056pqjye"),
        ("3年b組金八先生", "3b-ww4c5e180e575a65lsy2b"),
        ("a-é", "a--cja"),
        ("☃😀", "n3hy180o"),
        ("ab", "ab-"),
    ];

    #[test]
    fn test_encode_writes_what_python_does() {
        for (label, encoded) in LABELS {
            // Given / When / Then
            assert_eq!(encode(label).as_deref(), Some(encoded));
        }
    }

    #[test]
    fn test_decode_reads_what_python_does() {
        for (label, encoded) in LABELS {
            // Given / When / Then
            assert_eq!(decode(encoded).as_deref(), Some(label));
        }
    }

    #[test]
    fn test_decode_refuses_what_is_no_punycode() {
        // Given
        let too_large = "9".repeat(20);

        // When / Then
        for encoded in ["a-\u{e9}", "é-tda", "t", "99999a", "!", &too_large] {
            assert_eq!(decode(encoded), None, "{encoded}");
        }
    }

    #[test]
    fn test_threshold_stays_between_its_limits() {
        // Given / When / Then
        assert_eq!(threshold(36, 72), 1);
        assert_eq!(threshold(80, 72), 8);
        assert_eq!(threshold(180, 72), 26);
    }

    #[test]
    fn test_push_number_and_read_number_agree() {
        for number in [0, 1, 25, 26, 1000, 12_345_678] {
            // Given
            let mut written = String::new();

            // When
            push_number(number, INITIAL_BIAS, &mut written);

            // Then
            let read = read_number(&mut written.bytes(), INITIAL_BIAS);
            assert_eq!(read, Some(number), "{written}");
        }
        assert_eq!(read_number(&mut "9".bytes(), 0), None);
    }

    #[test]
    fn test_digit_counts_letters_first() {
        // Given / When / Then
        assert_eq!([0, 25, 26, 35].map(digit), ['a', 'z', '0', '9']);
    }

    #[test]
    fn test_adapted_bias_grows_with_the_number() {
        // Given / When / Then
        assert_eq!(adapted_bias(0, 1, true), 0);
        assert_eq!(adapted_bias(19_853, 1, true), 21);
        assert!(adapted_bias(1_000_000, 1, false) > 100);
    }
}
