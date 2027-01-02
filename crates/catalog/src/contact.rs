//! Finding phone numbers and addresses in what people write to each other,
//! so nobody's goes out in chat, in the game and on the market alike:
//! phone numbers (also spelled out), street and email addresses, post codes
//! and IP addresses. It goes by shape, so it misses what's cut up over
//! several lines or written so that only a person would see it, and now and
//! then it hides something harmless. Coordinates, counts and dates mostly
//! stay.

use std::ops::Range;

/// A word, number or the like, by where it is in the characters.
struct Token {
    at: Range<usize>,
    /// Lower case.
    low: String,
    /// It starts with a capital.
    big: bool,
}

const STREETS: &[&str] = &["street", "st", "str", "road", "rd", "avenue", "ave", "av", "lane", "ln", "drive", "dr", "boulevard", "blvd", "court", "ct", "crescent", "cres", "terrace", "parkway", "pkwy", "highway", "hwy", "turnpike", "cul"];
/// Words that end a street's name, and plenty else.
const MAYBE: &[&str] = &["way", "place", "pl", "circle", "cir", "close", "square", "sq", "row", "trail", "alley", "gardens", "grove", "walk", "loop", "hill", "mews"];
/// What's never in a street's name, so "2 blocks down the road" stays.
const NOT_A_NAME: &[&str] = &[
    "the", "a", "an", "this", "that", "my", "your", "our", "their", "his", "her", "its", "to", "of", "on", "in", "at", "by", "for", "from", "with", "and", "or", "is", "are", "was", "be", "more", "less", "down", "up", "along", "past", "off", "over",
    "under", "into", "out", "it", "we", "i", "you", "they", "he", "she", "block", "blocks", "wide", "long", "tall", "deep", "times", "people", "players", "friends", "minutes", "min", "mins", "seconds", "secs", "sec", "hours", "hour",
    "days", "day", "miles", "steps", "am", "pm", "if", "so", "then", "but", "no", "not", "can", "will", "one", "way", "percent", "levels", "level", "make", "build", "need", "want", "go", "going", "come", "turn", "stone", "dirt", "wood", "gravel",
    "cobblestone", "sand", "brick", "plank", "planks", "wooden",
];
const STATES: &[&str] = &[
    "AL", "AK", "AZ", "AR", "CA", "CO", "CT", "DE", "DC", "FL", "GA", "HI", "ID", "IL", "IN", "IA", "KS", "KY", "LA", "ME", "MD", "MA", "MI", "MN", "MS", "MO", "MT", "NE", "NV", "NH", "NJ", "NM", "NY", "NC", "ND", "OH", "OK", "OR", "PA", "RI", "SC", "SD", "TN",
    "TX", "UT", "VT", "VA", "WA", "WV", "WI", "WY",
];
const TENS: &[&str] = &["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred"];

/// The text with every phone number and address in it starred out, as long
/// as it was.
pub fn mask(text: &str) -> String {
    let found = find(text);
    if found.is_empty() {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    for r in found {
        chars[r].iter_mut().filter(|c| !c.is_whitespace()).for_each(|c| *c = '*');
    }
    chars.into_iter().collect()
}

/// Whether there's a phone number or an address in it.
pub fn has(text: &str) -> bool {
    !find(text).is_empty()
}

/// Whether a line looks like personal details or a way to move elsewhere: a
/// link, an address with an at sign, a run of digits, or a request to add
/// them on another app. A younger player's line with any of these isn't sent.
pub fn personal(text: &str) -> bool {
    let lower = text.to_lowercase();
    let squashed: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    const MARKS: [&str; 14] = ["http", "www", ".com", ".net", ".org", ".gg", "dot com", "discord", "snapchat", "instagram", "tiktok", "whatsapp", "telegram", "addme"];
    if lower.contains('@') || MARKS.iter().any(|m| lower.contains(m) || m.len() > 5 && !m.starts_with('.') && squashed.contains(&m.replace(' ', ""))) {
        return true;
    }
    // seven digits or more in all, as a phone number has, however they're spaced
    lower.chars().filter(char::is_ascii_digit).count() >= 7
}

/// Single letters said one at a time ("b a d") put together, so spacing
/// words out doesn't get them past the list.
pub fn join_spelled(text: &str) -> String {
    let mut out: Vec<String> = vec![];
    let mut run = String::new();
    for w in text.split_whitespace() {
        if w.chars().count() == 1 && w.chars().all(char::is_alphanumeric) {
            run.push_str(w);
            continue;
        }
        if !run.is_empty() {
            out.push(std::mem::take(&mut run));
        }
        out.push(w.to_string());
    }
    if !run.is_empty() {
        out.push(run);
    }
    out.join(" ")
}

/// Where they are, counted in characters.
pub fn find(text: &str) -> Vec<Range<usize>> {
    // invisible characters between the digits would hide them from this and
    // from nobody's eyes
    let all: Vec<(usize, char)> = text.chars().enumerate().filter(|(_, c)| !unseen(*c)).map(|(i, c)| (i, digit(c))).collect();
    let chars: Vec<char> = all.iter().map(|c| c.1).collect();
    // nearly everything said has none of these, and ends here
    if chars.is_empty() {
        return vec![];
    }
    let tokens = tokens(&chars);
    let mut found = vec![];
    emails(&chars, &mut found);
    ips(&chars, &mut found);
    phones(&chars, &tokens, &mut found);
    streets(&chars, &tokens, &mut found);
    codes(&chars, &tokens, &mut found);
    found.into_iter().map(|r| all[r.start].0..all[r.end - 1].0 + 1).collect()
}

fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{fe0f}' | '\u{20e3}')
}

/// Other scripts' digits, and dashes and spaces of every length, as plain ones.
fn digit(c: char) -> char {
    for zero in ['\u{ff10}', '\u{660}', '\u{6f0}', '\u{966}', '\u{1d7ce}', '\u{1d7d8}', '\u{1d7e2}', '\u{1d7ec}', '\u{1d7f6}'] {
        if let Some(n) = (c as u32).checked_sub(zero as u32).filter(|n| *n < 10) {
            return (b'0' + n as u8) as char;
        }
    }
    match c {
        '\u{2460}'..='\u{2468}' => (b'1' + (c as u32 - 0x2460) as u8) as char,
        '\u{24ea}' => '0',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\n' => c,
        c if c.is_whitespace() => ' ',
        c => c,
    }
}

fn tokens(chars: &[char]) -> Vec<Token> {
    let mut all = vec![];
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let from = i;
        while i < chars.len() && (chars[i].is_alphanumeric() || "'\u{2019}".contains(chars[i]) && chars.get(i + 1).is_some_and(|c| c.is_alphabetic())) {
            i += 1;
        }
        let word: String = chars[from..i].iter().collect();
        all.push(Token { at: from..i, low: word.to_lowercase(), big: chars[from].is_uppercase() });
    }
    all
}

/// Whether two tokens have nothing but spaces and these between them.
fn joined(chars: &[char], a: &Token, b: &Token, marks: &str) -> bool {
    let gap = &chars[a.at.end..b.at.start];
    gap.len() <= 3 && gap.iter().all(|c| c.is_whitespace() || marks.contains(*c))
}

fn emails(chars: &[char], found: &mut Vec<Range<usize>>) {
    let part = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    for at in (0..chars.len()).filter(|i| chars[*i] == '@') {
        let from = (0..at).rev().take_while(|i| part(chars[*i])).last();
        let end = (at + 1..chars.len()).take_while(|i| part(chars[*i])).last();
        let (Some(from), Some(end)) = (from, end) else { continue };
        let host: String = chars[at + 1..=end].iter().collect();
        let host = host.trim_end_matches(['.', '-', '_']);
        if host.rsplit_once('.').is_some_and(|(name, top)| !name.is_empty() && top.len() >= 2 && top.chars().all(char::is_alphabetic)) {
            found.push(from..at + 1 + host.chars().count());
        }
    }
    // "ada at example dot com"
    let t = tokens(chars);
    for w in t.windows(5) {
        if matches!(w[1].low.as_str(), "at" | "a") && w[3].low == "dot" && matches!(w[4].low.as_str(), "com" | "net" | "org" | "edu" | "gov" | "co" | "uk" | "de" | "fr" | "ca" | "au") {
            found.push(w[0].at.start..w[4].at.end);
        }
    }
}

/// Four numbers up to 255 with dots between: where a computer is, and so
/// about where its player is.
fn ips(chars: &[char], found: &mut Vec<Range<usize>>) {
    for (from, to) in runs(chars, |c| c.is_ascii_digit() || c == '.') {
        let s: String = chars[from..to].iter().collect();
        let s = s.trim_end_matches('.');
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| p.len() <= 3 && p.parse::<u16>().is_ok_and(|n| n < 256)) {
            found.push(from..from + s.len());
        }
    }
}

fn runs(chars: &[char], is: impl Fn(char) -> bool) -> Vec<(usize, usize)> {
    let mut all = vec![];
    let mut from = None;
    for i in 0..=chars.len() {
        match (chars.get(i).is_some_and(|c| is(*c)), from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                all.push((f, i));
                from = None;
            }
            _ => {}
        }
    }
    all
}

/// One group of digits in what may be a phone number.
struct Group {
    at: Range<usize>,
    digits: String,
    /// Said as words ("five", "double two").
    said: bool,
}

fn said(word: &str) -> Option<&'static str> {
    Some(match word {
        "zero" | "oh" | "o" => "0",
        "one" => "1",
        "two" => "2",
        "three" => "3",
        "four" => "4",
        "five" => "5",
        "six" => "6",
        "seven" => "7",
        "eight" => "8",
        "nine" => "9",
        _ => return None,
    })
}

fn phones(chars: &[char], tokens: &[Token], found: &mut Vec<Range<usize>>) {
    // someone talking about a phone: then looser shapes are one too
    let about = tokens.iter().any(|t| matches!(t.low.as_str(), "phone" | "call" | "text" | "txt" | "cell" | "mobile" | "tel" | "telephone" | "ring" | "facetime" | "whatsapp" | "sms" | "fone"));
    let mut groups: Vec<Group> = vec![];
    let mut i = 0;
    let mut flush = |groups: &mut Vec<Group>| {
        if is_phone(chars, groups, about) {
            let mut from = groups[0].at.start;
            while from > 0 && "+(".contains(chars[from - 1]) {
                from -= 1;
            }
            found.push(from..groups[groups.len() - 1].at.end);
        }
        groups.clear();
    };
    while i < tokens.len() {
        let t = &tokens[i];
        let mut at = t.at.clone();
        let group = if t.low.chars().all(|c| c.is_ascii_digit()) {
            Some((t.low.clone(), false))
        } else if let (Some(n), Some(d)) = (match t.low.as_str() { "double" => Some(2), "triple" => Some(3), _ => None }, tokens.get(i + 1).and_then(|n| said(&n.low).or(Some(n.low.as_str()).filter(|l| l.len() == 1 && l.as_bytes()[0].is_ascii_digit())))) {
            i += 1;
            at.end = tokens[i].at.end;
            Some((d.repeat(n), true))
        } else {
            said(&t.low).map(|d| (d.to_string(), true))
        };
        match group {
            Some((digits, said)) => {
                if groups.last().is_some_and(|g| !beside(chars, g, &at, said)) {
                    flush(&mut groups);
                }
                groups.push(Group { at, digits, said });
            }
            None => flush(&mut groups),
        }
        i += 1;
    }
    flush(&mut groups);
}

/// Whether a group goes on from the last: one mark or so between, and never
/// what makes it a negative number, as in coordinates.
fn beside(chars: &[char], last: &Group, next: &Range<usize>, said: bool) -> bool {
    let gap: String = chars[last.at.end..next.start].iter().collect();
    matches!(gap.as_str(), " " | "-" | "." | "/" | ")" | ") " | " (" | "(" | " - " | ")-" | "  " | "_" | " . " | "*") || (last.said && said || last.digits.len() == 1 && next.len() == 1) && matches!(gap.as_str(), ", " | "," | "... " | "...")
}

fn is_phone(chars: &[char], groups: &[Group], about: bool) -> bool {
    let Some(first) = groups.first() else { return false };
    let all: String = groups.iter().map(|g| g.digits.as_str()).collect();
    let (n, lens): (usize, Vec<usize>) = (all.len(), groups.iter().map(|g| g.digits.len()).collect());
    if !(7..=16).contains(&n) {
        // longer than any: a run of single digits may still hold one
        return n > 16 && lens.iter().all(|l| *l == 1) && !counting(&groups.iter().map(|g| g.digits.as_str()).collect::<Vec<_>>());
    }
    let words: Vec<&str> = groups.iter().map(|g| g.digits.as_str()).collect();
    let plus = first.at.start > 0 && chars[first.at.start - 1] == '+';
    // round numbers ("1000000 beads"), unless it's a phone's they talk of
    if groups.len() == 1 {
        return plus || about || !all.ends_with("0000");
    }
    let gaps: Vec<String> = groups.windows(2).map(|w| chars[w[0].at.end..w[1].at.start].iter().collect()).collect();
    let marked = gaps.iter().all(|g| g != " " && g != "  ") || gaps.iter().any(|g| g.contains(')') || g.contains('('));
    // a date, and years from and to
    let year = |g: &str| g.len() == 4 && (g.starts_with("19") || g.starts_with("20"));
    if n == 8 && (lens == [4, 2, 2] && year(words[0]) || lens == [2, 2, 4] && year(words[2]) || lens == [4, 4] && year(words[0]) && year(words[1])) {
        return false;
    }
    if counting(&words) && !(about && lens.iter().all(|l| *l > 1)) {
        return false;
    }
    if plus {
        return true;
    }
    // one at a time, in figures or words
    if groups.iter().filter(|g| g.digits.len() == 1 || g.said).count() * 2 > groups.len() && (groups.iter().filter(|g| g.said).count() > 2 || lens.iter().filter(|l| **l == 1).count() >= 4) {
        return true;
    }
    if about {
        return groups.len() <= 7;
    }
    // what phone numbers are cut into: coordinates have a short middle number
    match lens.as_slice() {
        [3, 4] | [4, 4] | [4, 3] => marked,
        [a, b] => n >= 9 && *a >= 3 && *b >= 4,
        [_, m, l] if *m >= 3 && *l >= 3 => n >= 9 && (marked || n >= 10),
        [1..=3, 2, l] if *l >= 4 => marked && words[0].starts_with('0'),
        [1..=2, 3, 3, 4] | [1..=3, 3..=4, 3..=4, 3..=4] => true,
        // in twos, as in France: a list of counts doesn't start with a nought
        l if l.len() >= 4 && l.iter().all(|l| *l == 2) => n >= 8 && words[0].starts_with('0'),
        [a, rest @ ..] if rest.len() >= 3 && *a >= 2 && rest.iter().all(|l| (2..=4).contains(l)) => words[0].starts_with('0') || marked && n >= 9,
        _ => false,
    }
}

/// "1 2 3 4 5 6 7", up or down by the same each time.
fn counting(words: &[&str]) -> bool {
    let n: Vec<i64> = words.iter().filter_map(|w| w.parse().ok()).collect();
    if n.len() < 4 || n.len() != words.len() {
        return false;
    }
    let by = n[1] - n[0];
    // "8 9 10" and "9 8 7" too
    by != 0 && n.windows(2).all(|w| w[1] - w[0] == by)
}

fn streets(chars: &[char], tokens: &[Token], found: &mut Vec<Range<usize>>) {
    let low = |i: usize| tokens.get(i).map_or("", |t| t.low.as_str());
    // someone saying where they live, and not just where their base is
    let home = (0..tokens.len()).any(|i| matches!(low(i), "address" | "zip" | "zipcode" | "postcode") || matches!(low(i), "live" | "lives" | "living" | "stay" | "staying") && matches!(low(i + 1), "at" | "on" | "in" | "near") || matches!(low(i), "house" | "home") && matches!(low(i + 1), "is" | "at" | "on"));
    let number = |t: &Token| {
        let n = t.low.chars().take_while(char::is_ascii_digit).count();
        (1..=5).contains(&n) && t.low.chars().count() <= n + 1 && !t.low.ends_with(['x', 'k', 'm', 's'])
    };
    let street = |i: usize, from: usize| {
        let t = &tokens[i];
        let ends = STREETS.contains(&t.low.as_str()) || (t.low.len() > 7 && (t.low.ends_with("strasse") || t.low.ends_with("stra\u{df}e")));
        ends || MAYBE.contains(&t.low.as_str()) && (home || t.big && tokens[from + 1].big)
    };
    for i in 0..tokens.len() {
        let t = &tokens[i];
        // 12 Oak Street, 12b N. Oak St
        if number(t) || TENS.contains(&t.low.as_str()) {
            let mut end = None;
            for j in i + 1..tokens.len().min(i + 6) {
                if !joined(chars, &tokens[j - 1], &tokens[j], if j == i + 1 { ",-" } else { ".-" }) {
                    break;
                }
                // "21 st" is a day: there's a name in between, or the name's a number
                if (j > i + 1 || tokens[j].low.contains("stra") && tokens[j].low.len() > 7) && street(j, i) {
                    end = Some(j);
                    break;
                }
                // 12 rue de la Paix
                if j == i + 1 && matches!(low(j), "rue" | "avenue" | "boulevard" | "chemin" | "impasse") && j + 1 < tokens.len() && (home || tokens[j + 1].big || matches!(low(j + 1), "de" | "du" | "des")) {
                    end = Some((j + 1..tokens.len().min(j + 4)).take_while(|k| *k == j + 1 || tokens[*k].big || matches!(low(*k - 1), "de" | "du" | "des" | "la")).last().unwrap_or(j + 1));
                    break;
                }
                if NOT_A_NAME.contains(&tokens[j].low.as_str()) || j > i + 1 && number(&tokens[j]) && tokens[j].low.chars().all(|c| c.is_ascii_digit()) {
                    break;
                }
            }
            if let Some(end) = end {
                found.push(t.at.start..onwards(chars, tokens, end));
                continue;
            }
        }
        // Hauptstrasse 12, calle Mayor 5
        let named = t.low.len() > 7 && (t.low.ends_with("strasse") || t.low.ends_with("stra\u{df}e") || t.low.ends_with("straat"));
        if named && tokens.get(i + 1).is_some_and(|n| number(n) && joined(chars, t, n, ",")) {
            found.push(t.at.start..onwards(chars, tokens, i + 1));
            continue;
        }
        if matches!(t.low.as_str(), "calle" | "avenida" | "rua" | "ulica") {
            if let Some(end) = (i + 2..tokens.len().min(i + 6)).find(|j| number(&tokens[*j])) {
                found.push(t.at.start..onwards(chars, tokens, end));
                continue;
            }
        }
        // PO Box 12
        if t.low == "box" && i > 0 && (low(i - 1) == "po" || i > 1 && low(i - 1) == "o" && low(i - 2) == "p") && tokens.get(i + 1).is_some_and(|n| n.low.starts_with(|c: char| c.is_ascii_digit())) {
            let from = if low(i - 1) == "po" { i - 1 } else { i - 2 };
            found.push(tokens[from].at.start..onwards(chars, tokens, i + 1));
            continue;
        }
        // "I live on Oak Street", "I live at 12 Oak"
        let says = matches!(t.low.as_str(), "live" | "lives" | "living" | "stay" | "staying") && matches!(low(i + 1), "at" | "on" | "in" | "near") || matches!(t.low.as_str(), "address" | "house" | "home") && matches!(low(i + 1), "is" | "at" | "on");
        if says && i + 2 < tokens.len() {
            let from = if matches!(low(i + 2), "at" | "on") { i + 3 } else { i + 2 };
            if from >= tokens.len() || NOT_A_NAME.contains(&low(from)) {
                continue;
            }
            if let Some(end) = (from + 1..tokens.len().min(from + 4)).take_while(|j| joined(chars, &tokens[j - 1], &tokens[*j], ".-")).find(|j| STREETS.contains(&low(*j))) {
                found.push(tokens[from].at.start..onwards(chars, tokens, end));
            } else if number(&tokens[from]) && tokens.get(from + 1).is_some_and(|n| joined(chars, &tokens[from], n, ",") && n.low.chars().all(char::is_alphabetic) && n.low.len() > 2 && !NOT_A_NAME.contains(&n.low.as_str())) {
                found.push(tokens[from].at.start..onwards(chars, tokens, from + 1));
            }
        }
    }
}

/// Where an address ends: a flat's number and the town go with it, when
/// there's a post code after them.
fn onwards(chars: &[char], tokens: &[Token], street: usize) -> usize {
    let mut end = street;
    while tokens.get(end + 1).is_some_and(|t| matches!(t.low.as_str(), "apt" | "apartment" | "unit" | "suite" | "flat" | "floor") && joined(chars, &tokens[end], t, ",.#")) && tokens.get(end + 2).is_some_and(|t| t.at.len() <= 5) {
        end += 2;
    }
    for j in end + 1..tokens.len().min(end + 7) {
        if !joined(chars, &tokens[j - 1], &tokens[j], ",.-") {
            break;
        }
        if tokens[j].low.len() == 5 && tokens[j].low.chars().all(|c| c.is_ascii_digit()) {
            end = j;
            break;
        }
    }
    tokens[end].at.end
}

/// Post codes: a state and its zip, a zip they say is one, and British and
/// Canadian ones in capitals.
fn codes(chars: &[char], tokens: &[Token], found: &mut Vec<Range<usize>>) {
    let word = |t: &Token| chars[t.at.clone()].iter().collect::<String>();
    let zip = |t: &Token| t.low.len() == 5 && t.low.chars().all(|c| c.is_ascii_digit());
    for (i, t) in tokens.iter().enumerate() {
        if zip(t) && (1..=3).filter_map(|n| i.checked_sub(n)).any(|j| matches!(tokens[j].low.as_str(), "zip" | "zipcode" | "postcode" | "postal")) {
            found.push(t.at.clone());
        }
        let Some(next) = tokens.get(i + 1).filter(|n| joined(chars, t, n, ",")) else { continue };
        if zip(next) && STATES.contains(&word(t).as_str()) {
            found.push(t.at.start..next.at.end);
        }
        let shape = |t: &Token| word(t).chars().map(|c| if c.is_ascii_digit() { '9' } else if c.is_ascii_uppercase() { 'A' } else { '?' }).collect::<String>();
        let (a, b) = (shape(t), shape(next));
        if b == "9AA" && matches!(a.as_str(), "A9" | "A99" | "AA9" | "AA99" | "A9A" | "AA9A") || a == "A9A" && b == "9A9" {
            found.push(t.at.start..next.at.end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_numbers_are_found() {
        for s in [
            "555-123-4567",
            "(555) 123-4567",
            "555.123.4567",
            "555 123 4567",
            "5551234567",
            "+1 555 123 4567",
            "1-555-123-4567",
            "+44 20 7946 0958",
            "020 7946 0958",
            "07700 900123",
            "06 12 34 56 78",
            "+33 6 12 34 56 78",
            "555-1234",
            "call me 555 1234",
            "my phone is 12 34 56 78",
            "5 5 5 1 2 3 4 5 6 7",
            "five five five one two three four",
            "five, five, five, one, two, three, four",
            "triple five one two double three",
            "555 123 four five six seven",
            "\u{ff15}\u{ff15}\u{ff15}\u{ff11}\u{ff12}\u{ff13}\u{ff14}\u{ff15}\u{ff16}\u{ff17}",
            "555\u{200b}123\u{200b}4567",
            "555\u{2013}123\u{2013}4567",
        ] {
            assert_ne!(mask(s), s);
        }
        assert_eq!(mask("text me on (555) 123-4567 ok?"), "text me on ***** ******** ok?");
        assert_eq!(mask("it's five five five one two three four!"), "it's **** **** **** *** *** ***** ****!");
    }

    #[test]
    fn addresses_are_found() {
        for s in [
            "12 Oak Street",
            "i live at 1234 maple ave",
            "1234 N. Main St., Apt 4B",
            "12b high road",
            "221B Baker Street",
            "twelve oak lane",
            "21 Maple Way",
            "my address is 9 willow close",
            "i live at 12 elm",
            "i live on oak street",
            "PO Box 1234",
            "P.O. Box 77",
            "12 rue de la Paix",
            "Hauptstra\u{df}e 12",
            "calle Mayor 5",
            "Springfield, IL 62704",
            "my zip code is 62704",
            "SW1A 1AA",
            "K1A 0B1",
            "ada@example.com",
            "ada at example dot com",
            "join 203.0.113.9:47126",
        ] {
            assert_ne!(mask(s), s);
        }
        assert_eq!(mask("come to 12 Oak Street, Springfield, IL 62704 later"), "come to ** *** ******* ************ ** ***** later");
        assert_eq!(mask("caf\u{e9}: 12 Oak St!"), "caf\u{e9}: ** *** **!");
    }

    #[test]
    fn ordinary_lines_stay() {
        for s in [
            "",
            "hi!",
            "I have 3 apples",
            "my base is at 120, 64, -300",
            "come to 1200 64 -3400",
            "come to 1200 64 3400",
            "at 12 64 88",
            "it's 2 blocks down the road",
            "go 20 blocks down the road, then left",
            "we need 64 stone to fix the road",
            "make a 5 wide road",
            "1 2 3 4 5 6 7 8 9 10",
            "10 9 8 7 6 5 4 3 2 1 go!",
            "one two three four five six seven",
            "ten, nine, eight, seven",
            "1000000 beads",
            "since 2026-12-31",
            "31/12/2026",
            "from 2020-2024",
            "the 21 st of May",
            "1st place!",
            "3 more ways to win",
            "I live in the swamp",
            "I live at the village",
            "my house is on the hill",
            "my house is 20 blocks that way",
            "see you at 12:30",
            "I got 10 20 30 40 50 points",
            "v2026.52.1",
            "@ada come here",
            "level 30, 1500 XP, 99 arrows",
            "two people on this street",
            "one street over",
            "drive the cart to 400",
            "we need 2 more for the court",
        ] {
            assert_eq!(mask(s), s);
        }
    }

    #[test]
    fn a_mask_is_as_long_as_what_it_hides_and_holds_nothing_more() {
        for s in ["555-123-4567", "12 Oak Street", "ada@example.com"] {
            let m = mask(s);
            assert_eq!(m.chars().count(), s.chars().count());
            assert_eq!(mask(&m), m);
        }
    }
}
