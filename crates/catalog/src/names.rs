//! Friendly names for players: what a new player is called, and what the
//! market calls a video creator who plays incognito, so neither stands out.

const PET_ADJECTIVES: [&str; 48] = [
    "Brave", "Bright", "Calm", "Clever", "Cozy", "Curious", "Dapper", "Eager", "Fancy", "Fluffy", "Friendly", "Gentle", "Giddy", "Glad", "Golden", "Happy", "Humble", "Jolly", "Kind", "Lively", "Lucky", "Merry", "Mighty", "Mossy",
    "Nimble", "Noble", "Peppy", "Plucky", "Polite", "Proud", "Quick", "Quiet", "Rosy", "Silly", "Sleepy", "Snappy", "Snug", "Sunny", "Swift", "Tidy", "Toasty", "Tiny", "Warm", "Whistling", "Wild", "Wise", "Witty", "Zesty",
];
const PET_ANIMALS: [&str; 40] = [
    "Badger", "Beaver", "Bunny", "Capybara", "Cricket", "Crow", "Duckling", "Falcon", "Ferret", "Finch", "Fox", "Frog", "Gecko", "Goat", "Heron", "Hedgehog", "Kitten", "Koala", "Lamb", "Llama", "Magpie", "Marmot", "Mole", "Moth", "Newt", "Otter", "Owl", "Panda",
    "Penguin", "Pony", "Puffin", "Quail", "Robin", "Seal", "Sparrow", "Squirrel", "Tortoise", "Turtle", "Vole", "Wombat",
];

/// A friendly name made from `seed` (any text): the same seed, the same name.
/// Adjective, adjective, animal, as in Dustin Kirkland's petname, with the
/// words run together and 20 letters at most.
pub fn petname(seed: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seed.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let mut next = |n: usize| {
        h ^= h >> 29;
        h = h.wrapping_mul(0xbf58476d1ce4e5b9);
        h ^= h >> 32;
        (h % n as u64) as usize
    };
    let a = PET_ADJECTIVES[next(PET_ADJECTIVES.len())];
    let mut b = PET_ADJECTIVES[next(PET_ADJECTIVES.len())];
    if b == a {
        b = PET_ADJECTIVES[(PET_ADJECTIVES.iter().position(|w| *w == a).unwrap_or(0) + 1) % PET_ADJECTIVES.len()];
    }
    let animal = PET_ANIMALS[next(PET_ANIMALS.len())];
    let full = format!("{a}{b}{animal}");
    if full.chars().count() <= 20 {
        full
    } else {
        format!("{a}{animal}")
    }
}
