//! Ready-made requests the dev bridge offers (MCP prompts): what a player
//! picks from their helper's own menu in place of writing it out. Each says
//! which tools to use and what finished looks like, so any helper does the
//! whole job: plan, make, look, test.

use serde_json::{json, Value};

struct Prompt {
    name: &'static str,
    title: &'static str,
    about: &'static str,
    /// What it asks for: a name, what it is, and whether it must be given.
    asks: &'static [(&'static str, &'static str, bool)],
    text: &'static str,
}

const PROMPTS: &[Prompt] = &[
    Prompt {
        name: "make_a_mini_game",
        title: "Make a mini game",
        about: "Starts a game from the closest starting shape and turns it into yours",
        asks: &[("idea", "The game in a sentence or two", true), ("name", "What it's called", false)],
        text: "Make a Potluck mini game with me. The idea: {idea}\nIts name: {name}\n\n\
            1. Read guide, then its pages games, hud and stage. Pick the starting shape closest to the idea and read it with guide's example.\n\
            2. Tell me in a few lines what you'll keep, what you'll change and what the player will see and do in the first minute. Then start it with new_game.\n\
            3. Change it a step at a time. Give it a screen of its own: its own score and goal, and none of Potluck's parts it doesn't use. Give it a color or two and a camera that fit the idea.\n\
            4. After each step run check and test, then play with a few bots, and look at hud_preview at every size. Write a test for each rule you add.\n\
            5. When it works, tell me how to start it from Play, what each knob does and three things we could try next. Don't share it unless I ask.",
    },
    Prompt {
        name: "give_my_game_its_own_look",
        title: "Give my game its own look",
        about: "A screen, colors, cameras and uniforms that are yours, not Potluck's",
        asks: &[("creation", "The game's id (its folder's name)", true), ("look", "The look you want, in a few words", false)],
        text: "Give my Potluck game \"{creation}\" a look of its own. What I'd like: {look}\n\n\
            1. Read its files, then guide's pages hud and stage. Take a hud_preview as it is now.\n\
            2. Suggest two directions, each in two lines (type, two or three colors, where things sit, what the camera does), and let me pick.\n\
            3. Then restyle or replace Potluck's parts in potluck.toml, draw the rest in the client half, and turn off every part the game doesn't use. Keep words large enough to read on a handheld, and never tell teams apart by color alone.\n\
            4. No camera shake, no bobbing and no fast flashing.\n\
            5. Look at hud_preview at every size and at a screenshot in play, fix what overlaps or runs off, then run its tests. Show me before and after.",
    },
    Prompt {
        name: "why_is_it_slow",
        title: "Find out why it's slow",
        about: "Finds what a creation spends its time on, and fixes it",
        asks: &[("creation", "Its id (its folder's name)", true)],
        text: "Find out why my Potluck creation \"{creation}\" is slow, and fix it.\n\n\
            1. Read its log, then play it with 8 bots for 60 seconds and note how long its ticks take. A tick has 15 ms; under 3 ms is good.\n\
            2. Read its code for the usual causes: work for every player inside a loop over every player, searching blocks or creatures each tick, sending every player the same thing each tick, setting blocks one at a time where arena.fill would do, and timers that are never stopped.\n\
            3. Measure before you change anything (run can time a function), change one thing at a time, and play it again the same way after each.\n\
            4. Its tests must still pass. Tell me the tick times before and after and what made the difference.",
    },
    Prompt {
        name: "get_it_ready_to_share",
        title: "Get it ready to share",
        about: "Checks everything the market and players will notice, before it goes out",
        asks: &[("creation", "Its id (its folder's name)", true)],
        text: "Get my Potluck creation \"{creation}\" ready to share on the market.\n\n\
            1. Run check and test, then play it with bots, and fix what goes wrong. Read its log for errors.\n\
            2. Read guide's page found. Check its name, a one or two sentence about that says what you do in it, its genre, its player counts and its license, and that everything it uses from others is in [uses] and credited.\n\
            3. Check that every action has a pad button, that words are plain and short, that nothing depends on color alone and nothing shakes or flashes, and that hud_preview is clean at every size.\n\
            4. Start it over with saves if it keeps anything, and try a first visit.\n\
            5. Ask me to stand somewhere good, then take the cover with screenshot.\n\
            6. Give me a list of what you fixed and what's left. Share it with publish only when I say so, by its code first.",
    },
];

/// `prompts/list`.
pub fn list() -> Value {
    json!({ "prompts": PROMPTS.iter().map(|p| json!({
        "name": p.name,
        "title": p.title,
        "description": p.about,
        "arguments": p.asks.iter().map(|(n, d, must)| json!({ "name": n, "description": d, "required": must })).collect::<Vec<_>>(),
    })).collect::<Vec<_>>() })
}

/// `prompts/get`: one filled in with what the player gave.
pub fn get(name: &str, args: &Value) -> Result<Value, String> {
    let p = PROMPTS.iter().find(|p| p.name == name).ok_or_else(|| format!("There's no prompt called \"{name}\"."))?;
    let mut text = p.text.to_string();
    for (n, what, must) in p.asks {
        let given: String = args.get(*n).and_then(Value::as_str).unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(600).collect();
        if given.is_empty() && *must {
            return Err(format!("{} needs {n}: {}.", p.title, what.to_lowercase()));
        }
        text = text.replace(&format!("{{{n}}}"), if given.is_empty() { "suggest one" } else { &given });
    }
    Ok(json!({ "description": p.about, "messages": [{ "role": "user", "content": { "type": "text", "text": text } }] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_made_requests_name_real_tools_and_pages() {
        let listed = list();
        assert_eq!(listed["prompts"].as_array().unwrap().len(), 4);
        let got = get("make_a_mini_game", &json!({ "idea": "tag on ice" })).unwrap();
        let text = got["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(text.contains("tag on ice") && text.contains("suggest one") && !text.contains('{'), "{text}");
        assert!(get("why_is_it_slow", &json!({})).unwrap_err().contains("creation"));
        assert!(get("nope", &json!({})).is_err());
        for t in ["guide", "new_game", "check", "test", "play", "hud_preview", "log", "run", "saves", "screenshot", "publish"] {
            assert!(super::super::TOOLS.iter().any(|x| x.0 == t), "{t} is a tool");
            assert!(PROMPTS.iter().any(|p| p.text.contains(t)), "{t} is used");
        }
        for page in ["games", "hud", "stage", "found"] {
            assert!(crate::guide::page(page).is_ok(), "{page} is a page");
        }
    }
}
