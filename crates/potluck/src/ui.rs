//! The HUD and every menu. Menus are lists of items worked out from the
//! game's state each frame and rebuilt only when they change, so a pad
//! (up, down, left, right, A, B) and a mouse both work everywhere.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::blocks;
use crate::creations::{Library, Origin};
use crate::creatures::Herd;
use crate::input::{glyph, Controls};
use crate::player::{MainCamera, Me, MAX_HEALTH};
use crate::script::{KnobValue, Scripts};
use crate::settings::Settings;
use crate::textures::BlockAtlas;

pub mod goalweb;
pub mod draw;
mod wood;
pub use draw::draw_menu;
#[cfg(test)]
pub(crate) mod fits;

pub const INK: Color = Color::srgb(0.98, 0.96, 0.9);
pub const DIM: Color = Color::srgba(0.98, 0.96, 0.9, 0.62);
pub const MINT: Color = Color::srgb(0.37, 0.88, 0.78);
pub const GOLD: Color = Color::srgb(1.0, 0.77, 0.36);
pub const RED: Color = Color::srgb(1.0, 0.45, 0.42);

pub const SWATCHES: &[&str] = &[
    "#4f7a3a", "#6fa64a", "#2f5d50", "#3a6fb0", "#5fe0c8", "#b18cff", "#ff7fa0", "#e84a4a", "#ffc35c", "#f0e0b0", "#8a7a52", "#3b2a1c", "#f5f5f5", "#2a2a2e",
];

/// The months, for the birthday.
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Title,
    Playing,
    /// First run: picking a name.
    FirstName,
    Pause,
    Inside(String),
    Tweak(String),
    Share(String),
    /// A coding helper asks to share a creation (its id, and to Everyone):
    /// the player says yes or no.
    AgentShare(String, bool),
    Join,
    Servers,
    /// On a server of many worlds: its worlds, through their portals.
    Portals,
    Code,
    Library,
    Settings,
    /// Suggesting a remix's change to the creation it came from.
    Suggest(String),
    /// A play tester's feedback, from the pause menu.
    Feedback,
    /// The changes others suggested to one of mine.
    Suggestions(String),
    Report(String),
    /// A sign-in link to the market, as a QR code.
    Link,
    /// Playing as the same account on another device.
    Devices,
    /// Who's playing, asked once before the first thing that goes online;
    /// then the act that asked.
    Age(Box<Act>),
    /// First run: link to an account you already have, or carry on as new.
    FirstLink,
    /// What a parent decides, behind their PIN.
    Parents,
    /// Creations' actions, and the buttons they're on.
    Controls,
    /// The game's own controls, and the keys and mouse buttons they're on.
    Keys,
    /// A creation's question (`ui.ask`), with its choices.
    /// A creation's own screen (`hud.open`).
    Own,
    /// Make with an AI helper.
    Helper,
    /// New game's list of starting shapes, and naming a game made from one.
    NewGame,
    NameGame(String),
    /// Arrange the HUD of one of the player's own creations (`arrange`).
    Arrange,
    Panel,
    /// The whole map, with its list on the right (`map`).
    Map,
    /// One waypoint, on the map.
    Waypoint(u32),
    /// Writing on the sign there (`holders`).
    Sign([i32; 3]),
    /// A place someone shared in chat, by the line's id, on the map.
    Shared(u64),
    /// Saying something, and the last lines (`chat`).
    Chat,
    /// Every block, to put one in your hand (creative).
    Blocks,
    /// Sharing this world from home: its code, a QR code, who may join.
    ShareWorld,
    /// Friends to invite into the world shared now.
    Invite,
    /// Friends: your friend code, requests, friends and blocks.
    Friends,
    /// What friends made on the market, to look through and add.
    FriendsMade,
    /// One of them, by code: add it, bring it into this world.
    FriendMade(String),
    /// One of the player's own on the market that this device hasn't got.
    MyMade(String),
    /// Taking one of the player's creations (by id) off the market.
    Unpublish(String),
    /// Putting the version before the newest back on the market.
    GoBack(String),
    /// The command log, one command in it, and whether to undo that
    /// (`logpage`).
    CommandLog,
    LogEntry(u64),
    LogUndo,
    /// A draft for the player's friends to try.
    TestDraft(String),
    /// A maker the player follows, by handle.
    Following(String),
    /// Waiting for a seat in the Arcade.
    Seat,
    /// A game of the player's own, by its code: in the Arcade or not.
    Offer(String),
    /// How a game of the player's own is doing on the market.
    Numbers(String),
    /// Streamer mode and the camera tools; and the free camera, with nothing drawn.
    Film,
    /// The camera crew's choices.
    Crew,
    Shooting,
    /// Something a game offers, in Potluck's own words.
    Get,
    /// Going back a version, or taking a creation off the market.
    Undo(String),
    /// One friend, by handle: their world, removing or blocking them.
    Friend(String),
    /// Who to invite to the party, one of the party, and the party leaving
    /// for somewhere (`party`).
    PartyInvite,
    PartyMember(String),
    Trip,
    /// The market's program for video creators, and incognito (`video`).
    Video,
    /// Before a server that isn't LinuxGroove's hears a hidden player's name.
    OwnName(String),
    /// A parent's PIN before a younger player's new friend; then the act.
    ParentOk(Box<Act>),
    /// The worlds the player keeps, to play (or host, when true).
    Worlds(bool),
    /// Everything there is to play, or (true) to make with (`discover`).
    Discover(bool),
    /// The page of one game, world or thing to make with, by its key: a
    /// creation's id here, a code, or what the market calls it.
    GamePage(String),
    /// Reporting something on the market, by its code.
    ReportCode(String),
    /// This world: sharing it, its creations, its rules (from the pause menu).
    ThisWorld,
    /// One kept world: rename it or delete it.
    Forget(String),
    /// Setting up a new world (or, when true, one to host): its seed, mode,
    /// rules, day, start, creations and settings file.
    NewWorld(bool),
    /// Sharing a kept world on the market, as a world or a game.
    PublishWorld(String),
    /// What the player carries: the backpack and the hotbar (survival).
    Backpack,
    /// A chest, crate or barrel (a creation's container panel): its squares, with the backpack beside them.
    Chest,
    /// A search over what the containers near the player hold (a creation's
    /// panel with `find`): what's where, to take, and what to put away.
    Find,
    /// The item guide: every block and item to look up, what makes each and
    /// what it makes (`recipes`), with a table's + to make one.
    Guide,
    /// Choosing how you look (`skins`), with yourself in the mirror.
    Look,
    /// Making a look of your own from the maker's lists (`skins::FIELDS`),
    /// in the mirror as it's made.
    Maker,
    /// Who made the game, and its music and fonts (`music::Tracks::credits`).
    About,
    /// The goals creations list, and which are done.
    Goals,
}

impl Screen {
    /// A question or a step of the first run: opened over what asked it, and
    /// never come back to (B answers it, or isn't there).
    pub fn is_question(&self) -> bool {
        matches!(self, Screen::Age(_) | Screen::ParentOk(_) | Screen::FirstName | Screen::FirstLink | Screen::Report(_) | Screen::ReportCode(_) | Screen::Unpublish(_) | Screen::GoBack(_) | Screen::AgentShare(..) | Screen::Panel | Screen::Trip | Screen::Seat)
    }
    /// Whether the player sees themselves in the mirror here (`skins::Mirror`).
    pub fn mirror(&self) -> bool {
        matches!(self, Screen::Look | Screen::Maker)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A button on a creation's own screen, by its number; and leaving it.
    HudPress(u32),
    /// Make with an AI helper: the page, its switch, and copying something
    /// for the helper.
    OpenHelper,
    /// New game: the starting shapes, one of them, and making it (and playing
    /// it at once, or looking inside).
    OpenNewGame,
    PickShape(String),
    MakeGame(String, bool),
    /// Arrange the HUD: opening it for a creation, turning one of its
    /// choices, carrying the part, putting it down (or back), and undoing.
    Arrange(String),
    ArrangeTurn(&'static str, i32),
    ArrangeMove,
    ArrangePut(bool),
    ArrangeUndo,
    HelperOn(bool),
    CopyText(String),
    HudClose,
    Resume,
    /// Pause menu: throw away one of what's in hand.
    ThrowAway,
    /// Pause menu: show or hide hit boxes (F4).
    HitBoxes,
    /// Pause menu: float and watch, or stop.
    Spectate,
    CycleMode,
    /// Into the world as it is (the title's own, which isn't kept): `--play`.
    PlayAlone,
    /// The kept worlds, to play alone or (true) to host for friends.
    OpenWorlds(bool),
    /// Discover: Play, or (true) Make and collect.
    Discover(bool),
    /// Look by a genre, or (true) a theme; empty to look by none.
    DiscoverBy(bool, String),
    /// Look for games for a number of players: the next one round.
    DiscoverPlayers,
    /// More of a long shelf.
    DiscoverMore,
    /// Search only where friends are, or everywhere again.
    DiscoverFriends,
    /// What one maker made: in Make and collect (true) or Play.
    DiscoverMaker(bool, String),
    /// Follows a maker, or stops.
    Follow(String, bool),
    /// Players' games on our servers (`arcade::acts`).
    Arcade(crate::arcade::Ask),
    /// How the player's own game is doing (`numbers::acts`).
    Numbers(crate::numbers::Ask),
    /// Filming (`film::acts`).
    Film(crate::film::Ask),
    /// Yes or no to something a game offers (`shop::acts`).
    Shop(crate::shop::Ask),
    /// A maker the player follows.
    OpenFollowing(String),
    /// Discover's search.
    DiscoverSearch(bool),
    /// A game's, world's or thing's page, by its key.
    GamePage(String),
    /// Make something on the market a favorite, or not.
    Favorite(String, bool),
    /// A thumb up or down (or neither) for something, with what's good about it.
    Vote(String, Option<bool>, Vec<String>),
    /// Something on the market to report, by its code; and reporting it.
    OpenReportCode(String),
    ReportCode(String, String),
    /// The last thing played, again.
    Continue,
    /// The pause menu's page about this world.
    OpenThisWorld,
    /// Load this mini game (by creation id) in its own world, and open the
    /// page that invites friends.
    HostGame(String),
    /// The same, to play alone: straight in.
    SoloGame(String),
    /// Keep the screen as a creation's cover (`photos::cover`), or go back to
    /// the picture the game takes by itself.
    TakeCover(String),
    DropCover(String),
    /// Get a mini game from the market (by code), then load it (true: to
    /// host it for friends).
    GetGame(String, bool),
    /// Join a game on the official servers, by what they call it.
    JoinOfficialGame(String, String),
    /// The new-world screen, with the usual settings, to change before it's made.
    NewWorld(bool),
    /// Makes a new world with the usual settings in survival (true) or
    /// creative and plays it (or hosts it, the first bool): the first
    /// world's two choices.
    QuickWorld(bool, bool),
    /// One setting of the world being set up, turned on, off or round (the
    /// number is which way: -1 back, 1 on).
    NewOpt(String, i8),
    /// Makes the world being set up, and plays it (or hosts it).
    MakeWorld(bool),
    /// Writes the world being set up as a settings file and opens it in an editor.
    NewWorldFile,
    /// Reads the settings file again after it was edited.
    NewWorldReload,
    /// Leaves the new-world screen, dropping the settings file if one was made.
    NewWorldCancel(bool),
    /// A kept world's setting turned round ("cheats" or "daylight").
    WorldSetting(String, String),
    /// Opens a kept world's settings file in an editor.
    EditWorldFile(String),
    /// Reads a kept world's settings file again.
    ReloadWorldFile(String),
    PlayWorld(String, bool),
    /// A kept world's own page: rename it, delete it.
    OpenForget(String),
    ForgetWorld(String),
    /// A story's world, cleared to the way it began.
    StartOver(String),
    RenameWorld(String),
    /// The next danger round for a kept world.
    WorldDanger(String),
    /// One of a kept world's rules turned round, by `world.rule`'s name.
    WorldRule(String, String),
    /// The next mode round a kept world keeps everyone in.
    WorldMode(String),
    /// A kept world's page for sharing it on the market.
    OpenPublish(String),
    /// Share page: everyone can find it on the market, or only by its code.
    WorldEveryone,
    /// A kept world shared on the market: as a game when true.
    PublishWorld(String, bool),
    /// The same world's seed and start, shared as a story.
    PublishStory(String),
    /// Potluck's own story: begin it, or go on with the player's copy.
    Story,
    Host,
    JoinAddress(String),
    /// The Join screen with an address filled in, from a `potluck://join/` link: the player still presses Join.
    JoinLink(String),
    OpenJoin,
    /// The official server, at the address the market gives.
    PlayOfficial,
    /// Through a portal of a server of many worlds, by its id.
    Portal(String),
    OpenPortals,
    OpenServers,
    OpenCode,
    LoadCode(String),
    OpenLibrary,
    OpenSettings,
    OpenAbout,
    OpenGoals,
    /// Another group of goals, next (1) or before (-1).
    /// A goal on the Goals screen, selected so a pad can scroll to it.
    GoalInfo,
    Inside(String),
    Tweak(String),
    Remix(String),
    Share(String),
    /// The player's answer to a coding helper's request to share (yes or no).
    AgentShare(bool),
    EditFolder(String),
    Run(String),
    Stop(String),
    ResetKnobs(String),
    Back,
    Leave,
    Quit,
    Survival,
    InvertY,
    Lighting,
    /// How much of the touch controls shows.
    TouchGlass,
    /// Health and hunger as icons, numbers or bars.
    Vitals,
    /// Share to the market: to Everyone (true) or by code only.
    ShareTo(String, bool),
    /// The same, again, though the market says nothing has changed.
    ShareForce(String, bool),
    Suggest(String),
    SendSuggestion(String),
    /// The pause menu's Send feedback, for play testers, and sending it.
    OpenFeedback,
    SendFeedback,
    OpenSuggestions(String),
    /// Load a suggestion's remix (code, version) to try it.
    TrySuggestion(String, u32),
    Merge(String, i64),
    CloseSuggestion(String, i64),
    Report(String),
    SendReport(String, String),
    /// A sign-in link to a market page (path, what it's for).
    Market(String, String),
    OpenUrl(String),
    OpenDevices,
    /// A code for another device to type.
    MakeLinkCode,
    /// Play as the account a link or recovery code belongs to.
    LinkDevice(String),
    UnlinkDevice,
    /// Under 13 (true) or not, from the Age screen.
    SetAge(bool),
    OpenParents,
    UnlockParents(String),
    SetPin(String),
    /// Interact at one of the Green's arches (0 to 3, west to east).
    Arch(usize),
    /// Put a creation shared to Everyone in the jam running now.
    EnterJam(String),
    OpenControls,
    /// The game's own keys and mouse buttons.
    OpenKeys,
    /// Wait for the next key or mouse button for one of the game's controls.
    RebindKey(String),
    /// The next pad button for one of the game's own controls.
    RebindPad(String),
    ResetPad,
    /// Switches the controls page between pad buttons and keys and mouse.
    KeysDevice,
    /// Every control of the game's back on its own key.
    ResetKeys,
    /// Save what's changed on Picture and sound.
    SaveSettings,
    /// Wait for the next button or key for a creation's action.
    Rebind(String, String),
    /// Every creation's actions back on the buttons it chose.
    ResetControls,
    /// An answer to the creation's question on the screen: a choice from 0,
    /// or None for Close.
    Answer(Option<u32>),
    OpenMap,
    /// Go to the spot picked on the map.
    MapGo,
    /// The map back on where you are.
    MapHome,
    /// The map's list of waypoints, a page further.
    MapPage,
    /// A waypoint where you stand, or at the spot picked on the map.
    MarkHere,
    MarkCursor,
    /// The minimap nearer, further or off.
    MinimapZoom,
    /// Ground arrows for story goals round: main story only, all, off.
    StoryArrows,
    OpenWaypoint(u32),
    GoWaypoint(u32),
    RenameWaypoint(u32, String),
    /// The sign being written on says what its lines say now.
    WriteSign,
    /// Start typing on the sign that's open.
    EditSign,
    RecolourWaypoint(u32),
    /// Show a waypoint on the minimap and over the world, or not.
    ShowWaypoint(u32),
    /// Share a waypoint in chat, for others' maps.
    ShareWaypoint(u32),
    DeleteWaypoint(u32),
    /// A place shared in chat, by the line's id: look at it, keep it as a
    /// waypoint, go there.
    OpenShared(u64),
    KeepShared(u64),
    GoShared(u64),
    /// Go to a friend in this world.
    GoPlayer(u32),
    OpenChat,
    /// Say something in chat.
    Say(String),
    /// Chat: Tab, completing the command being typed.
    Complete,
    /// Chat's selector: put this option in the field (nothing: back).
    Pick(String),
    /// Share where you are in chat.
    SharePlace,
    /// Every block to choose from (creative); in survival, the backpack.
    OpenBlocks,
    /// A square of the crafting grid: with something on the cursor, put it in
    /// (all of it, or one); with nothing, pick up what's in it (all, or half).
    Cell(usize, bool),
    /// Drop what's on the cursor evenly over the squares it was dragged past.
    Spread(Vec<Spot>),
    /// Move a backpack slot's whole stack into the crafting grid.
    ToGrid(usize),
    /// Throw away what's held on the cursor (a click outside the menu).
    DropCursor,
    /// A square of the crafting grid, sent back to the pockets (shift).
    FromGrid(usize),
    /// Take what the grid makes, once or as many times as it can.
    Result(bool),
    /// The next recipe that fits what's in the grid.
    ResultNext,
    /// Take everything back out of the grid.
    ClearGrid,
    /// The backpack's right panel: crafting, or the equipment page.
    /// Open a crafting table's grid, from the world.
    OpenTable,
    /// A container's square: take its stack (or half) out, onto the cursor.
    StashTake(usize, bool),
    /// The same, straight into the pockets (shift).
    StashQuick(usize, bool),
    /// What's on the cursor (all of it, or one) into the container.
    StashDrop(bool),
    /// A backpack slot's stack (or half): put it in the container at once.
    StashPut(usize, bool),
    /// Search the containers near you (from the backpack).
    OpenFind,
    /// Put on a piece of armor from the pockets, by name.
    PutOn(String),
    /// Take off what's worn at a place (head, body, legs, feet, arm).
    TakeOff(String),
    /// A find in the search: take a stack of it out, into the pockets.
    FoundTake(usize),
    /// Put away all you carry of one thing (an index into what you carry).
    FoundPut(usize),
    /// Put away everything that already has a home in a container near you.
    FoundAll,
    /// The item guide, from Blocks or the backpack.
    OpenGuide,
    /// A thing in the item guide: its recipes (false), or those that use it (true).
    Guide(crate::items::Thing, bool),
    /// The next recipes of the thing in the item guide.
    GuideMore,
    /// Make a recipe from the item guide at a table (creation, station, place).
    UseRecipe(String, String, usize),
    /// Put a block in your hand from Blocks.
    Hold(crate::items::Thing),
    OpenShareWorld,
    /// Share this world from home, with a code.
    ShareWorld,
    /// Who may join the world shared from home: friends, or anyone with the code.
    WorldWho,
    /// A new code for the world shared now: the old one stops working.
    NewWorldCode,
    StopSharing,
    OpenInvite,
    InviteFriend(String),
    /// Join a world shared from home by its code.
    JoinCode(String),
    OpenFriends,
    /// What friends made on the market.
    OpenFriendsMade,
    /// One of those, by code.
    OpenFriendMade(String),
    /// One of the player's own creations from the market, by code.
    OpenMyMade(String),
    /// Get one of them onto this device (and bring it into this world if true).
    GetMine(String, bool),
    /// Ask what uses a creation of the player's (by id), then offer to take it off.
    OpenUnpublish(String),
    /// Take it off the market: "withdraw", or "code" to keep it by code only.
    UnpublishDo(String, String),
    /// Sends a draft to the player's friends, or ends the one that's out.
    DraftOut(String),
    DraftEnd(String),
    OpenGoBack(String),
    /// The command log page's.
    Log(crate::logpage::Ask),
    OpenDraft(String),
    OpenUndo(String),
    GoBackDo(String),
    /// Whose creations the friends' market shows: everyone's, or one friend's (the way round).
    MadeWho(i8),
    /// The next (1) or last (-1) few of the friends' market's list.
    MadePage(i8),
    /// Asks the market for more of what friends made.
    MadeMore,
    /// Adds a friend's creation to the player's own, by code, without bringing it into a world.
    AddMade(String),
    /// Send a friend request to whoever's code this is.
    AddFriend(String),
    /// Show the requests past the first ten of a day.
    MoreAsking,
    /// No to all of those at once.
    NoToMore,
    /// Yes or no to a friend request, by its id.
    AnswerFriend(i64, bool),
    OpenFriend(String),
    /// Friends' whereabouts, the party and privacy (`party::acts`).
    Social(crate::party::Ask),
    Video(crate::video::Ask),
    RemoveFriend(String),
    BlockFriend(String),
    Unblock(String),
    NewFriendCode,
    /// The PIN typed on ParentOk.
    ParentOk(String),
    /// An act a parent said yes to, done now.
    Approved(Box<Act>),
    /// On the backpack: pick up what's in a slot (true for half of it), or,
    /// with something on the cursor, put it there (true for one of it).
    Slot(usize, bool),
    /// Put the backpack in order.
    Tidy,
    /// Put what's on the cursor back in the pockets.
    PutAway,
    /// Your look: the game's own four, to choose from.
    OpenLook,
    /// Wear a built-in look, by its key or code.
    Wear(String),
    /// Your look, asked the first time the game starts: no way back, and
    /// choosing goes on to the title.
    FirstLook,
    /// First run: the name prompt, after linking and before a look.
    AskName,
    /// The first time the game starts: birthday, then linking to an
    /// account, then a look.
    FirstRun,
    /// Ask the market which look the account wears (once a session).
    SyncSkin,
    /// The step after the birthday: link to an account you already have?
    AskLink,
    /// Move the birthday's month (0) or year (2) on or back.
    Birth(u8, i8),
    /// The birthday is set: works out which age band it makes.
    SetBirthday,
    /// The look maker, starting from what you wear.
    OpenMaker,
    /// Move a row of the maker on (1) or back (-1).
    Make(u8, i8),
    /// The tag on your back: none, yours, or a house tag the account may wear.
    TagChoice(i8),
    /// Wear the look made in the maker.
    WearMade,
    /// Shows the look a typed code spells in the mirror (the look maker's Look code page).
    UseLookCode(String),
    /// Done picking a color: back to the maker's rows.
    PickDone,
    /// The painter's Color row: opens the picker on the brush.
    PickBrush,
    /// Gives up on the color being picked: the row goes back to what it was.
    PickCancel,
    /// Pieces page: the slot a new piece is for, on (1) or back (-1).
    PieceSlot(i8),
    /// Start a piece of that slot and paint it.
    NewPiece,
    /// Paint one of the drafts saved here, by its place in the list.
    EditPiece(u8),
    /// The painter: the next color of the piece's palette, the layer over a
    /// face or the face itself, painting or rubbing out, saving, and wearing it.
    BrushNext,
    PaintLayer,
    /// The painter's box tools: show them or go back to painting, the next
    /// box (or the one before), a new box, taking this one away, moving it
    /// (axis, by) and making it longer or shorter (axis, by).
    Shape,
    BoxNext(i8),
    BoxAdd,
    /// Paints the whole box in the brush's color.
    BoxFill,
    BoxRemove,
    BoxMove(u8, i8),
    BoxSize(u8, i8),
    PaintTool,
    SavePiece,
    /// Send the piece being painted to the library.
    SharePiece,
    /// Send a saved piece to the library, by its place in the drafts.
    ShareDraft(u8),
    /// Fetch the library again, for the slot looked in.
    LibraryFetch,
    /// The slot the library shows: any, then each of the places.
    LibrarySlot(i8),
    /// Wear a piece from the library, by its place in the list.
    WearLibrary(u8),
    /// Star or report the piece picked last.
    StarLibrary,
    ReportLibrary,
    WearPiece,
    /// Leave the painter (the piece is saved).
    PaintDone,
}

/// A square things can be put down on: a slot of the pockets, or a square
/// of the crafting grid (row by row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Slot(usize),
    Cell(usize),
}

/// Something dragged across the squares with a button held: the right
/// button (one in each square) or the left (shared out on letting go).
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub right: bool,
    pub spots: Vec<Spot>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Button(Act),
    /// A place to go, with how things are there on the right ("3 worlds").
    Go(Act, String),
    /// The heading over a row or a shelf of tiles.
    Head,
    /// Something to open, with its picture (`discover`).
    Place(Act, Box<crate::discover::Tile>),
    Slider { key: String, value: f64, min: f64, max: f64 },
    Toggle { key: String, value: bool },
    Swatch { key: String, value: String },
    /// A text field; typed letters go in.
    Field { key: String, value: String },
    Note,
    Big,
    /// A QR code of the label, for a phone's camera.
    Qr,
    /// A small button that sits in a row with the ones beside it.
    Chip(Act),
    /// A line of chat: the label is who said it, in their colour.
    Line { color: [u8; 3], words: String },
    /// A creation on the Creations sheet, as a card with its picture; the
    /// act is what A does (Look inside).
    Card(Act),
    /// One of a few choices, turned with left and right (the act moves it
    /// on), with a colour beside it when it's a colour.
    Choice { act: Act, value: String, colour: Option<[f32; 3]> },
    /// A block on the Blocks sheet, as its picture; A puts it in your hand.
    Tile(crate::items::Thing),
    /// A slot of the pockets on the backpack (`items::POCKETS`): A moves
    /// what's in it, X half of it.
    Slot(usize),
    /// A square of an open container (a chest): A takes what's in it.
    Stash(usize),
    /// A square of the crafting grid (from 0, row by row): A puts what's
    /// being moved in it, or takes back what's in it.
    Cell(usize),
    /// What the crafting grid makes: A takes it, X takes all it can.
    Result,
    /// A place on the Equipment page (`script::WEAR_SLOTS`): A takes off
    /// what's worn there, or puts on a piece that fits from the pockets.
    Gear(usize),
    /// A goal on the Goals screen's web (`goalweb`).
    Node(goalweb::Node),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub kind: Kind,
}

pub fn button(label: impl Into<String>, act: Act) -> Item {
    Item { label: label.into(), kind: Kind::Button(act) }
}
/// A place to go, with how things are there on the right.
/// Whether letters typed this frame go to an item screen's search box. Not
/// the key that closes the screen, and not Interact (F: "Put one in", "Take
/// one back", "Make all"), which the screen's own hints promise does that.
/// Letters still go in once the search box has been chosen.
fn types_into_search(screen: &Screen, closes: bool, interact: bool, typed: &str) -> bool {
    matches!(screen, Screen::Blocks | Screen::Backpack | Screen::Guide | Screen::Chest) && !closes && !interact && typed.chars().any(|ch| ch.is_alphabetic())
}

pub fn go(label: impl Into<String>, act: Act, state: impl Into<String>) -> Item {
    Item { label: label.into(), kind: Kind::Go(act, state.into()) }
}
/// The one shape of a question (a dialog): what it asks (words, and a field
/// when it needs typing), then the safe choice, which is the one B takes and
/// where the focus starts, then the other choices, the ones that can't be
/// undone last, and anything the last try said.
pub fn dialog(title: impl Into<String>, asks: Vec<Item>, safe: Item, choices: Vec<Item>, status: &str) -> (String, Vec<Item>) {
    let mut v = asks;
    v.push(safe);
    v.extend(choices);
    if !status.is_empty() {
        v.push(note(status));
    }
    (title.into(), v)
}
pub fn note(label: impl Into<String>) -> Item {
    Item { label: label.into(), kind: Kind::Note }
}
pub fn toggle(label: impl Into<String>, key: &str, value: bool) -> Item {
    Item { label: label.into(), kind: Kind::Toggle { key: key.into(), value } }
}
pub fn field(label: impl Into<String>, key: &str, value: String) -> Item {
    Item { label: label.into(), kind: Kind::Field { key: key.into(), value } }
}

impl Item {
    pub fn selectable(&self) -> bool {
        !matches!(self.kind, Kind::Note | Kind::Head | Kind::Big | Kind::Qr | Kind::Line { .. } | Kind::Node(goalweb::Node { state: goalweb::State::Hub, .. }))
    }
}

/// `Focus::picking` when the color being picked is the piece painter's brush.
pub const BRUSH_ROW: u8 = 255;

/// The line that adds Potluck to a helper, by the helper's name; `{}` is
/// the dev bridge's address.
pub const HELPERS: &[(&str, &str)] = &[
    ("Claude Code", "claude mcp add --transport http potluck {}"),
    ("Codex", "codex mcp add potluck --url {}"),
    ("Gemini CLI", "gemini mcp add --transport http potluck {}"),
];
/// First things to ask one.
pub const ASKS: &[&str] = &["Make a Potluck game like Zone Rush where the floor melts", "Make a creature that follows me and digs up treasure", "Give my game a screen of its own: round health, no hotbar"];

/// Where B goes from a screen when the trail has nothing (it was opened by
/// a test, a link or a restart): up one level, never anywhere odd.
pub fn back_default(screen: &Screen, in_world: bool) -> Screen {
    match screen {
        Screen::Servers | Screen::OwnName(_) => Screen::Join,
        Screen::GamePage(_) => Screen::Discover(false),
        Screen::ReportCode(k) => Screen::GamePage(k.clone()),
        Screen::Controls => Screen::Keys,
        Screen::Devices | Screen::Parents | Screen::Keys | Screen::Look => Screen::Settings,
        Screen::Video => Screen::About,
        Screen::Invite => Screen::ShareWorld,
        Screen::Friend(_) | Screen::ParentOk(_) | Screen::PartyInvite | Screen::PartyMember(_) => Screen::Friends,
        Screen::FriendMade(_) => Screen::FriendsMade,
        Screen::MyMade(_) | Screen::Helper | Screen::NewGame | Screen::Arrange => Screen::Library,
        Screen::NameGame(_) => Screen::NewGame,
        Screen::Waypoint(_) | Screen::Shared(_) => Screen::Map,
        Screen::Inside(_) | Screen::Library if in_world => Screen::Playing,
        _ if in_world => Screen::Pause,
        _ => Screen::Title,
    }
}

/// The act that opens a screen when opening it does more than show it (asks
/// the market, fills in the fields), for going back to it.
pub fn reopen(screen: &Screen) -> Option<Act> {
    Some(match screen {
        Screen::Settings => Act::OpenSettings,
        Screen::Discover(make) => Act::Discover(*make),
        Screen::Friends => Act::OpenFriends,
        Screen::FriendsMade => Act::OpenFriendsMade,
        Screen::Library => Act::OpenLibrary,
        Screen::Keys => Act::OpenKeys,
        Screen::ShareWorld => Act::OpenShareWorld,
        Screen::Map => Act::OpenMap,
        _ => return None,
    })
}

/// A screen B can go back to, and the line it was left on.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub screen: Screen,
    pub sel: usize,
    pub scroll: i32,
    pub first: usize,
}

#[derive(Resource)]
pub struct Focus {
    /// The list as a finger scrolls it (`touch::scroll`).
    pub touch: TouchList,
    /// What Arrange the HUD is changing (`arrange`).
    pub arrange: crate::arrange::State,
    pub log: crate::logpage::State,
    pub screen: Screen,
    /// The creation's own screen that's open (`Screen::Own`), and where its
    /// buttons are.
    pub own: Option<crate::hud::Own>,
    pub own_spots: Vec<(usize, Rect)>,
    /// The AI helper that last connected, by the name it gave.
    pub helper: Option<String>,
    pub sel: usize,
    pub scroll: i32,
    /// Text fields' contents, by key.
    pub fields: BTreeMap<String, String>,
    /// Worlds found on the local network: (name, address).
    pub lan: Vec<(String, String)>,
    /// What the last share or code load said.
    pub status: String,
    pub reload_at: Option<(String, f32)>,
    sig: String,
    /// What the sign or notice board on the screen shows, for `signview` to draw on the model.
    pub art: Option<crate::signview::Art>,
    pub items: Vec<Item>,
    /// Suggested changes to the creation on the Suggestions screen.
    pub suggestions: Vec<crate::share::Suggestion>,
    /// The market link on the Link screen: (address, what it's for).
    pub link: Option<(String, String)>,
    /// Servers listed on the market.
    pub servers: Vec<crate::share::Listed>,
    /// Discover: its pages and what the market said (`discover::ask`).
    pub discover: crate::discover::State,
    /// The seat in the Arcade being waited for, and where a game of the
    /// player's own stands with it.
    pub seat: Option<crate::arcade::Seat>,
    pub stands: Option<crate::arcade::Stands>,
    pub numbers: Option<crate::numbers::Numbers>,
    /// What a game offers now, and the one whose thing was just got.
    pub offered: Option<crate::shop::Offered>,
    pub got: Option<String>,
    /// The worlds kept for mini games, what the market said of which the
    /// official servers run, and the code being fetched to play (and whether
    /// to host it).
    pub games_worlds: Vec<crate::worlds::Kept>,
    /// What was chosen before the market's answer changed the menu: chosen
    /// again on the next frame, wherever it is by then.
    pub hold: Option<Item>,
    /// The next menu drawn puts the choice on its first field.
    pub to_field: bool,
    /// The kept world that's open, for This world.
    pub this_world: Option<String>,
    pub games_heard: crate::games::Heard,
    pub games_wanted: Option<(String, bool)>,
    /// The kept worlds, as the Worlds screen lists them.
    pub worlds: Vec<crate::worlds::Kept>,
    /// The new world being set up (`Screen::NewWorld`), its settings file's
    /// folder once one's been made, and the page open.
    pub new_world: crate::worldcfg::WorldConfig,
    pub draft_id: Option<String>,
    pub new_page: usize,
    /// The page open on a kept world's own screen (`CHANGE_PAGES`).
    pub change_page: usize,
    /// What the player carries, as the backpack shows it (`game::pockets`
    /// copies it in while it's open).
    pub pockets: crate::items::Slots,
    /// What they're wearing (head, body, legs, feet, arm), as the backpack shows it.
    pub worn: [crate::items::Thing; 5],
    /// What's in hand and the player's look, for the Equipment page.
    pub holding: crate::items::Thing,
    pub figure: Vec<crate::creatures::Part>,
    /// The goals the player has done, as the Goals screen shows them
    /// (`game` copies them in while it's open), and the group it's on.
    pub goals_done: std::collections::BTreeSet<String>,
    pub goals_group: usize,
    /// The goal the web's view is by (the arrows move it, the pointer
    /// doesn't), and how far the player has looked away from it.
    pub goals_at: usize,
    pub goals_pan: Vec2,
    /// What's on the cursor (`Me.cursor`, copied in while a screen of squares
    /// is open), and what's being dragged across the squares with it.
    pub cursor: Option<(crate::items::Thing, u32)>,
    pub drag: Option<Drag>,
    /// The crafting grid on the backpack: 0 when there is none, 2 for the
    /// one in the backpack, 3 at a table.
    pub craft_size: u8,
    /// Its squares, 3 by 3 row by row (a 2 by 2 uses the top left): a thing
    /// and how many. What's in them stays in the pockets until something is
    /// made, and is only left out of what the backpack shows.
    pub cells: [(crate::items::Thing, u32); 9],
    /// Which of the recipes that fit the grid it shows.
    pub grid_pick: usize,
    /// Who this device plays as on the market, once asked.
    pub account: Option<crate::share::Account>,
    /// The jam running now, once the market's said.
    pub jam: Option<crate::share::JamNow>,
    /// A creation's action waiting for its new button: (creation, action).
    pub rebinding: Option<(String, String)>,
    /// One of the game's controls waiting for its new key (a keymap id).
    pub rebinding_key: Option<String>,
    /// A game control waiting for its next pad button.
    pub rebinding_pad: Option<String>,
    /// The controls page shows pad buttons (a pad was the last thing used).
    pub keys_pad: bool,
    /// Frames a chest stays up with no panel while the host asks again.
    pub chest_grace: u32,
    /// Frames to let pass before taking the key, so the click that began it isn't it.
    pub key_wait: u8,
    /// A code for another device to type, on the Devices screen.
    pub link_code: Option<String>,
    /// Parent settings are unlocked until the screen is left.
    pub parents_open: bool,
    /// Wrong PINs lately: a few in a row wait a while.
    pub pin_misses: Vec<crate::time::Instant>,
    /// The creation's question on the Panel screen.
    pub panel: Option<crate::script::Panel>,
    /// What Settings says under the dev bridge: its address, or why it
    /// couldn't start.
    pub bridge: Option<String>,
    /// Its address alone, while it's on.
    pub bridge_address: Option<String>,
    /// A coding helper's request to share a creation, waiting for the player.
    pub agent_share: Option<crate::bridge::Publishing>,
    /// A creation the market says hasn't changed since its last version, and
    /// whether it was going to Everyone: Share again anyway is offered.
    pub unchanged: Option<(String, bool)>,
    /// The keyboard on the screen, when a pad is typing into a field.
    pub keyboard: Option<crate::keyboard::Keys>,
    /// The title and items of the screens other modules make: the map's
    /// (`map::fill`) and chat's (`chat::fill`).
    pub made: (String, Vec<Item>),
    /// The page of Settings open (`SETTINGS_PAGES`).
    pub settings_page: usize,
    /// The shelf of Creations open (`shelves`).
    pub shelf: usize,
    /// The browse screen (Creations, a friend's or my market creation) that a
    /// creation's page was opened from, with where its list was, so Back and
    /// Esc go there and not into the game, from the page and from the screens
    /// off it (share, tweak, report).
    pub inside_from: Option<(Screen, usize, i32, usize)>,
    /// The screens B goes back through, nearest last: opening a screen
    /// pushes the one it was opened from (`go`), and B pops (`up`).
    pub trail: Vec<Crumb>,
    /// Where a screen opened by going back puts its choice, once it's open.
    restore: Option<Crumb>,
    /// The page of Blocks open (`BLOCK_PAGES`).
    pub blocks_page: usize,
    /// The thing the item guide shows, and whether it's the recipes that use it.
    pub guide: Option<(crate::items::Thing, bool)>,
    /// Which recipes of it are showing, `GUIDE_RECIPES` at a time.
    pub guide_page: usize,
    /// Whether a table is within reach, as the item guide last heard (`game`).
    pub near_table: bool,
    /// The page of the look maker open (`skins::MAKER_PAGES`).
    pub maker_page: usize,
    /// Parent settings' page, once unlocked (`PARENT_PAGES`).
    pub parents_page: usize,
    /// The look being made.
    pub maker: crate::skins::Made,
    /// The maker's row whose color is being picked (hue, saturation, brightness in `pick`).
    pub picking: Option<u8>,
    /// What the look was when the picker opened, for Cancel.
    pub pick_before: Option<crate::skins::Made>,
    /// The piece brush's color when its picker opened, to go back to.
    pub brush_before: [f64; 3],
    pub pick: [f64; 3],
    /// The piece being painted (`pieces`), when the maker's painter is open:
    /// the brush's color (hue, saturation, brightness), whether it paints a
    /// layer over a face, whether it rubs out, and where the dot is on the screen.
    pub draft: Option<crate::pieces::Piece>,
    pub brush: [f64; 3],
    pub over: bool,
    pub erase: bool,
    /// The painter's box tools are showing, and which box they work on.
    pub shaping: bool,
    pub box_sel: usize,
    pub reticle: Vec2,
    /// The slot a new piece is for, and the drafts saved here (`pieces::drafts`).
    pub new_slot: usize,
    pub drafts: Vec<(String, crate::pieces::Piece)>,
    /// The library's pieces, the slot it shows (0 is any), and the one picked last.
    pub library: Vec<crate::share::LibPiece>,
    pub lib_slot: usize,
    pub lib_pick: Option<usize>,
    /// Your look is open the first time the game starts (`Act::FirstLook`).
    pub first_look: bool,
    /// The first time the game starts: birthday, then linking to an
    /// account, then a look (`Act::FirstRun`). No way back through any of it.
    pub first_run: bool,
    /// The account's look was fetched this session.
    pub skin_pulled: bool,
    /// The birthday being typed: month (0 to 11) and year.
    pub birth: [i32; 2],
    /// Each piece of music's credit, for About (`music::Tracks::credits`).
    pub music_credits: Vec<String>,
    /// How many cards a row of the Creations sheet holds, as last drawn.
    pub cols: usize,
    /// The first item drawn, when a menu is taller than the window.
    first: usize,
    qr: Option<(String, Handle<Image>)>,
    /// The makers this player follows, once the market said, and how many
    /// follow them.
    pub makers: Option<Vec<crate::share::Maker>>,
    pub followers: i64,
    /// The page of Social open (`SOCIAL_PAGES`).
    pub social: usize,
    /// The player's friends, once the market's said.
    pub friends: Option<crate::share::Friends>,
    /// Friends' whereabouts and the party, as the market last said, what it
    /// said since `party::tick` looked, who may see what, and the seconds
    /// until the party goes.
    pub live: crate::party::View,
    pub video: Option<crate::video::State>,
    pub live_news: Vec<crate::party::News>,
    pub privacy: Option<serde_json::Map<String, serde_json::Value>>,
    pub trip_left: f32,
    /// The requests past the first ten of a day are shown too.
    pub more_asking: bool,
    /// What friends made, as far as the market's been asked, newest first.
    pub friends_made: Option<Vec<crate::share::FriendMade>>,
    /// The player's own creations on the market, as last asked or kept.
    pub my_made: Option<Vec<crate::share::MyMade>>,
    /// Codes being fetched as the player's own: (code, bring into the world).
    pub mine_get: Vec<(String, bool)>,
    /// The market couldn't be reached for the player's list: what's here is the last kept.
    pub market_offline: bool,
    /// What uses the creation being taken off: (code, worlds and games, remixes).
    pub uses: Option<(String, i64, i64)>,
    /// The market has more of it than is here.
    pub made_more: bool,
    /// Whose creations the friends' market shows (0 is everyone's, then makers in `made_makers`' order).
    pub made_who: usize,
    /// The kind page of the friends' market (`MADE_PAGES`).
    pub made_page: usize,
    /// How far down its list the screen is, in creations.
    pub made_at: usize,
    /// Codes being added to the library quietly: not brought into the world on arriving.
    pub quiet: Vec<String>,
    /// Friends' worlds open now, for Join a world.
    pub open_worlds: Vec<crate::share::OpenWorld>,
    /// This world, while it's shared from home.
    pub shared: Option<SharedWorld>,
}

/// A world shared from home, as Share this world shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SharedWorld {
    pub code: String,
    /// Its page on the market, for the QR code.
    pub url: String,
    /// "friends" or "code".
    pub who: String,
    pub name: String,
    /// Who's here, and whether they came through LinuxGroove's relay.
    pub players: Vec<(String, bool)>,
    /// Since the last heartbeat to the market.
    pub since_beat: f32,
    /// The addresses the market last heard, for friends on the same network
    /// and to start hole punching from.
    pub sent_addrs: Vec<String>,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            touch: TouchList::default(),
            arrange: Default::default(),
            log: Default::default(),
            seat: None,
            stands: None,
            numbers: None,
            offered: None,
            got: None,
            video: None,
            screen: Screen::Title,
            sel: 0,
            scroll: 0,
            fields: BTreeMap::new(),
            lan: vec![],
            status: String::new(),
            reload_at: None,
            sig: String::new(),
            art: None,
            items: vec![],
            suggestions: vec![],
            link: None,
            servers: vec![],
            discover: Default::default(),
            games_worlds: vec![],
            hold: None,
            to_field: false,
            this_world: None,
            games_heard: Default::default(),
            games_wanted: None,
            worlds: vec![],
            new_world: Default::default(),
            draft_id: None,
            new_page: 0,
            change_page: 0,
            pockets: Default::default(),
            worn: [0; 5],
            holding: 0,
            figure: vec![],
            goals_done: Default::default(),
            goals_group: 0,
            goals_at: 0,
            goals_pan: Vec2::ZERO,
            cursor: None,
            drag: None,
            craft_size: 0,
            cells: [(0, 0); 9],
            grid_pick: 0,
            account: None,
            jam: None,
            rebinding: None,
            rebinding_key: None,
            rebinding_pad: None,
            keys_pad: false,
            chest_grace: 0,
            key_wait: 0,
            link_code: None,
            parents_open: false,
            pin_misses: vec![],
            panel: None,
            bridge: None,
            bridge_address: None,
            helper: None,
            own: None,
            own_spots: vec![],
            agent_share: None,
            unchanged: None,
            keyboard: None,
            made: (String::new(), vec![]),
            settings_page: 0,
            shelf: 0,
            inside_from: None,
            trail: vec![],
            restore: None,
            blocks_page: 0,
            guide: None,
            guide_page: 0,
            near_table: false,
            maker_page: 0,
            parents_page: 0,
            maker: Default::default(),
            picking: None,
            pick_before: None,
            brush_before: [0.0, 0.8, 0.9],
            shaping: false,
            box_sel: 0,
            pick: [0.0; 3],
            draft: None,
            brush: [0.0, 0.8, 0.9],
            over: false,
            erase: false,
            reticle: Vec2::new(-1.0, -1.0),
            new_slot: 0,
            drafts: vec![],
            library: vec![],
            lib_slot: 0,
            lib_pick: None,
            first_look: false,
            first_run: false,
            skin_pulled: false,
            birth: [0, 2000],
            music_credits: vec![],
            cols: 4,
            first: 0,
            qr: None,
            social: 0,
            makers: None,
            followers: 0,
            friends: None,
            live: Default::default(),
            live_news: vec![],
            privacy: None,
            trip_left: 0.0,
            more_asking: false,
            friends_made: None,
            my_made: None,
            mine_get: vec![],
            market_offline: false,
            uses: None,
            made_more: false,
            made_who: 0,
            made_page: 0,
            made_at: 0,
            quiet: vec![],
            open_worlds: vec![],
            shared: None,
        }
    }
}

impl Focus {
    /// Whether the menus are laid out for fingers: by touch, until a pad is
    /// picked up.
    pub fn by_touch(&self, pad: bool) -> bool {
        (crate::touch::on() || self.touch.always) && !pad
    }

    /// The piece the painter has open, if it does.
    pub fn painting_piece(&self) -> Option<&crate::pieces::Piece> {
        if self.screen == Screen::Maker {
            self.draft.as_ref()
        } else {
            None
        }
    }

    /// Opens the color picker on a maker row that's on Custom, at its color.
    pub fn start_picking(&mut self, field: usize) {
        self.pick_before = Some(self.maker);
        self.picking = Some(field as u8);
        self.pick = crate::skins::rgb_to_hsv(self.maker.colour(field));
        self.fields.remove("pick_hex");
    }

    /// Opens the color picker on the piece painter's brush.
    pub fn start_brush_picking(&mut self) {
        self.brush_before = self.brush;
        self.pick_before = None;
        self.picking = Some(BRUSH_ROW);
        self.pick = self.brush;
        self.fields.remove("pick_hex");
    }

    /// The color being picked, whether it is a maker row's or the brush's.
    pub fn pick_rgb(&self) -> [u8; 3] {
        match self.picking {
            Some(BRUSH_ROW) => crate::skins::hsv_to_rgb(self.brush[0], self.brush[1], self.brush[2]),
            Some(f) => self.maker.colour(f as usize).map(|v| (v * 255.0).round() as u8),
            None => [0; 3],
        }
    }

    /// Gives the thing being picked this color.
    pub fn pick_set(&mut self, rgb: [u8; 3]) {
        match self.picking {
            Some(BRUSH_ROW) => self.brush = crate::skins::rgb_to_hsv(rgb.map(|b| b as f32 / 255.0)),
            Some(f) => self.maker.set_custom(f as usize, rgb),
            None => {}
        }
    }

    pub fn playing(&self) -> bool {
        self.screen == Screen::Playing
    }
    /// Opens a creation's page, remembering the list it was chosen from.
    pub fn enter_inside(&mut self, id: String) {
        let from = match &self.screen {
            Screen::Library | Screen::MyMade(_) | Screen::FriendMade(_) | Screen::GamePage(_) => Some((self.screen.clone(), self.sel, self.scroll, self.first)),
            Screen::Inside(_) | Screen::Tweak(_) | Screen::Share(_) | Screen::TestDraft(_) | Screen::Undo(_) | Screen::GoBack(_) | Screen::Unpublish(_) | Screen::Suggest(_) | Screen::Suggestions(_) | Screen::Report(_) | Screen::AgentShare(..) | Screen::Arrange => self.inside_from.take(),
            _ => None,
        };
        self.go(Screen::Inside(id));
        self.inside_from = from;
    }
    /// Back from a creation's page to the list it was opened from.
    pub fn leave_inside(&mut self) -> bool {
        let Some((screen, sel, scroll, first)) = self.inside_from.take() else { return false };
        self.go(screen);
        self.sel = sel;
        self.scroll = scroll;
        self.first = first;
        true
    }
    /// Opens a screen, putting the one it's opened from on the trail B goes
    /// back through. Going to a screen already on the trail comes back to it,
    /// at the line it was left on; the roots (the title, the world, the pause
    /// menu) start the trail again, and questions aren't gone back to.
    pub fn go(&mut self, s: Screen) {
        let from = Crumb { screen: self.screen.clone(), sel: self.sel, scroll: self.scroll, first: self.first };
        let mut again = None;
        // going back has already taken the screen off the trail
        if s == self.screen || self.restore.as_ref().is_some_and(|c| c.screen == s) {
        } else if matches!(s, Screen::Title | Screen::Playing | Screen::Pause) {
            self.trail.clear();
        } else if let Some(n) = self.trail.iter().rposition(|c| c.screen == s) {
            again = self.trail.get(n).cloned();
            self.trail.truncate(n);
        } else if !from.screen.is_question() && from.screen != Screen::Playing {
            self.trail.push(from);
        }
        self.go_to(s);
        if let Some(c) = self.restore.take().or(again) {
            if c.screen == self.screen {
                self.sel = c.sel;
                self.scroll = c.scroll;
                self.first = c.first;
            }
        }
    }
    /// Goes back to a screen B came from, at the line it was left on, without
    /// putting anything more on the trail.
    pub fn go_back(&mut self, c: Crumb) {
        self.restore = Some(c.clone());
        self.go(c.screen);
        self.restore = None;
    }
    /// Keeps where a screen opened by going back puts its choice, for the act that opens it.
    pub fn restore_for(&mut self, c: Crumb) {
        self.restore = Some(c);
    }
    /// B: the screen to go back to, taken off the trail.
    pub fn up(&mut self) -> Option<Crumb> {
        self.trail.pop()
    }
    fn go_to(&mut self, s: Screen) {
        if !matches!(s, Screen::Inside(_) | Screen::Tweak(_) | Screen::Share(_) | Screen::TestDraft(_) | Screen::Undo(_) | Screen::GoBack(_) | Screen::Unpublish(_) | Screen::Suggest(_) | Screen::Suggestions(_) | Screen::Report(_) | Screen::AgentShare(..) | Screen::Arrange) {
            self.inside_from = None;
        }
        // leaving the backpack takes the grid's things back (they never left)
        if self.screen == Screen::Backpack && s != Screen::Backpack {
            self.shut_grid();
        }
        self.screen = s;
        if self.screen == Screen::Title {
            self.status.clear();
        }
        self.sel = 0;
        self.scroll = 0;
        // a new screen starts at its top
        self.first = 0;
    }
    /// Puts the crafting grid away.
    pub fn shut_grid(&mut self) {
        self.craft_size = 0;
        self.figure.clear();
        self.cells = [(0, 0); 9];
        self.grid_pick = 0;
    }

    /// The square of `cells` for the grid's `k`th, row by row.
    pub fn cell_of(&self, k: usize) -> usize {
        let size = self.craft_size.max(2) as usize;
        (k / size) * 3 + k % size
    }

    /// How many of a thing the grid's squares hold.
    pub fn reserved(&self, t: crate::items::Thing) -> u32 {
        self.cells.iter().filter(|c| c.1 > 0 && c.0 == t).map(|c| c.1).sum()
    }

    /// The pockets as the backpack shows them: what's in the grid's squares
    /// left out, from the last slots first.
    pub fn shown(&self) -> crate::items::Slots {
        let mut s = self.pockets;
        for t in self.cells.iter().filter(|c| c.1 > 0).map(|c| c.0).collect::<std::collections::BTreeSet<_>>() {
            let mut left = self.reserved(t);
            for slot in s.0.iter_mut().rev().filter(|x| x.thing == t && !x.empty()) {
                let k = left.min(slot.count);
                slot.count -= k;
                left -= k;
            }
        }
        s
    }

    /// Lets go of what the grid holds more of than is carried now.
    pub fn trim_grid(&mut self) {
        for i in 0..9 {
            let (t, n) = self.cells[i];
            if n == 0 {
                continue;
            }
            let others: u32 = self.cells.iter().enumerate().filter(|(j, c)| *j != i && c.0 == t && c.1 > 0).map(|(_, c)| c.1).sum();
            let room = self.pockets.count(t).saturating_sub(others);
            self.cells[i].1 = n.min(room);
            if self.cells[i].1 == 0 {
                self.cells[i] = (0, 0);
            }
        }
    }

    /// The grid's squares by name, for finding what they make.
    pub fn grid_cells(&self) -> crate::recipes::Cells {
        let mut out: crate::recipes::Cells = Default::default();
        for (i, c) in self.cells.iter().enumerate() {
            if c.1 > 0 {
                out[i] = Some((crate::items::name(c.0).to_string(), c.1));
            }
        }
        out
    }

    /// The recipes the grid's squares make now.
    pub fn grid_matches(&self) -> Vec<crate::recipes::Matched> {
        if self.craft_size == 0 {
            return vec![];
        }
        crate::recipes::matches(self.craft_size as usize, &self.grid_cells())
    }

    /// The page open on a screen with pages, to change.
    fn page_mut(&mut self) -> Option<&mut usize> {
        match self.screen {
            Screen::Settings => Some(&mut self.settings_page),
            Screen::Library => Some(&mut self.shelf),
            Screen::Discover(make) => Some(&mut self.discover.pages[make as usize]),
            Screen::GamePage(_) => Some(&mut self.discover.part),
            Screen::Friends => Some(&mut self.social),
            Screen::FriendsMade => Some(&mut self.made_page),
            Screen::Blocks => Some(&mut self.blocks_page),
            Screen::Maker => Some(&mut self.maker_page),
            Screen::Goals => Some(&mut self.goals_group),
            Screen::Parents if self.parents_open => Some(&mut self.parents_page),
            Screen::NewWorld(_) => Some(&mut self.new_page),
            Screen::Forget(ref id) if !id.is_empty() => Some(&mut self.change_page),
            _ => None,
        }
    }
}

/// How far a click of the wheel moves the goals' web.
const PITCH_Y: f32 = goalweb::PITCH.y;
/// Settings' pages, by what they're about.
pub const SETTINGS_PAGES: &[&str] = &["You", "Controls", "Picture and sound", "Online", "Family"];
/// Parent settings' pages, once the PIN's typed.
pub const PARENT_PAGES: &[&str] = &["What they can do", "The PIN"];
/// What a danger means, in a line.
fn danger_note(d: crate::script::Danger) -> &'static str {
    match d {
        crate::script::Danger::Peaceful => "No creatures come after you in survival.",
        crate::script::Danger::Gentle => "Creatures that come after you are few and nip gently. Fall and you keep what you carry.",
        crate::script::Danger::Normal => "More creatures, and they bite harder. Fall and what you carry is left where you fell.",
        crate::script::Danger::Hard => "Many creatures, and they bite hard. Fall and what you carry is left where you fell.",
    }
}

/// The new-world screen's pages.
pub const NEW_WORLD_PAGES: &[&str] = &["World", "Rules", "Day and start", "Creations", "Settings file"];
/// A kept world's own screen's pages.
pub const CHANGE_PAGES: &[&str] = &["World", "Rules", "Settings file"];

/// The shelves of the Creations sheet: what's in this world only in one.
pub fn shelves(in_world: bool) -> &'static [&'static str] {
    if in_world {
        &["My Creations", "In this world", "Everything", "From friends", "Made by Potluck"]
    } else {
        &["My Creations", "Everything", "From friends", "Made by Potluck"]
    }
}

/// The friends' market's pages: everything, then one kind of creation each.
pub const MADE_PAGES: &[&str] = &["Everything", "Creatures", "Blocks", "Items", "Food", "Tools", "Games", "Changes", "HUDs", "Things"];
/// The kind each of `MADE_PAGES` shows ("" is all of them).
const MADE_KINDS: &[&str] = &["", "creature", "block", "item", "food", "tool", "game", "mod", "hud", "thing"];
/// Creations on one screen of the friends' market.
pub const MADE_PER_SCREEN: usize = 5;

/// The makers in what's loaded from friends, by name: (handle, name).
pub fn made_makers(list: &[crate::share::FriendMade]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![];
    for m in list {
        if !v.iter().any(|(h, _)| *h == m.handle) {
            v.push((m.handle.clone(), m.by.clone()));
        }
    }
    v.sort_by_key(|(_, n)| n.to_lowercase());
    v
}

/// The player's own creations the market has and this device hasn't: none
/// that's gone from the market, none whose code a local creation already has.
pub fn cloud_made<'a>(focus: &'a Focus, lib: &crate::creations::Library) -> Vec<&'a crate::share::MyMade> {
    let Some(all) = &focus.my_made else { return vec![] };
    let mut v: Vec<&crate::share::MyMade> = all
        .iter()
        .filter(|m| !m.removed && m.listing != "removed")
        .filter(|m| !lib.marks.values().any(|k| k.code == m.code) && !lib.drafts.values().any(|d| d.code == m.code) && !lib.list.values().any(|c| c.code.as_deref() == Some(m.code.as_str())))
        .collect();
    v.sort_by_key(|m| std::cmp::Reverse(m.updated));
    v
}

/// Now, in Unix seconds.
pub fn now_unix() -> i64 {
    crate::time::SystemTime::now().duration_since(crate::time::SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// How long friends can still load a draft, in words.
pub fn draft_left(focus: &Focus, d: &crate::creations::Draft, now: i64) -> String {
    // what the market says, or a week from when it was sent
    let until = focus.my_made.as_ref().and_then(|l| l.iter().find(|m| m.code == d.code)).map(|m| m.expires).filter(|e| *e > 0).unwrap_or(d.sent + 7 * 86400);
    match (until - now).max(0) {
        0 => "It has run out.".into(),
        s if s < 86400 => "It runs out today.".into(),
        s if s < 2 * 86400 => "Friends can load it for one more day.".into(),
        s => format!("Friends can load it for {} more days.", s / 86400),
    }
}

/// What the friends' market shows now: the page's kind, and one friend's if chosen.
pub fn made_shown(focus: &Focus) -> Vec<&crate::share::FriendMade> {
    let Some(all) = &focus.friends_made else { return vec![] };
    let kind = MADE_KINDS[focus.made_page.min(MADE_KINDS.len() - 1)];
    let who = made_makers(all).get(focus.made_who.wrapping_sub(1)).map(|(h, _)| h.clone());
    all.iter().filter(|m| kind.is_empty() || m.kind == kind).filter(|m| who.as_ref().is_none_or(|h| *h == m.handle)).collect()
}

/// The pages of Blocks.
pub const BLOCK_PAGES: &[&str] = &["Building", "Nature", "Things", "Colors", "Tools", "Gear", "Food", "Stuff", "From creations"];

/// The blocks on a page of Blocks: the game's own by what they're for, or
/// those creations here made. Never air or bedrock.
pub fn block_shelf(page: &str) -> Vec<blocks::BlockId> {
    use blocks::Shape;
    if page == "From creations" {
        // a block that turns shows once, facing north
        return crate::made::table().iter().map(|e| e.id).filter(|&id| blocks::base(id) == id).collect();
    }
    let ground = [blocks::GRASS, blocks::DIRT, blocks::SAND, blocks::GRAVEL, blocks::SNOW, blocks::FARMLAND, blocks::RED_SAND];
    let on_page: Vec<blocks::BlockId> = blocks::game_ids()
        .filter(|&id| {
            let b = blocks::block(id);
            // what carries as another block (a sign on a wall) shows as that
            b.shape != Shape::Air && id != blocks::BEDROCK && blocks::base(id) == id && (b.carried == 0 || b.carried == id)
        })
        .filter(|&id| {
            let b = blocks::block(id);
            let named = b.name.to_lowercase();
            let on = if blocks::form(id).is_some() {
                "Building"
            } else if ["wool", "plaster", "rug", "glazed tile", "stained glass"].iter().any(|w| named.contains(w))
                || blocks::bed(id).is_some()
                || blocks::is_candle(id) && id != blocks::CANDLE
                || blocks::is_colored_more(id)
            {
                "Colors"
            } else if b.shape == Shape::Model || b.light {
                "Things"
            } else if matches!(b.shape, Shape::Cross | Shape::Water) || b.shape == Shape::Cutout && id != blocks::GLASS || ground.contains(&id) || (blocks::COAL_ORE..=blocks::MOONSILVER_ORE).contains(&id) {
                "Nature"
            } else {
                "Building"
            };
            on == page
        })
        .collect();
    // each block's stairs, slab and wall come right after it
    let (shapes, mut rest): (Vec<_>, Vec<_>) = on_page.into_iter().partition(|&id| blocks::form(id).is_some());
    let mut v = Vec::with_capacity(shapes.len() + rest.len());
    for id in rest.drain(..) {
        v.push(id);
        v.extend(shapes.iter().copied().filter(|&s| blocks::cut_from(s) == Some(id)));
    }
    let left: Vec<_> = shapes.into_iter().filter(|s| !v.contains(s)).collect();
    v.extend(left);
    // colors go wool, plaster, rugs, beds, banners, stained glass and its
    // panes, concrete, terracotta, glazed tiles and candles, each in the
    // colors' order
    if page == "Colors" {
        const KINDS: [&str; 11] = ["wool", "plaster", "rug", "bed", "banner", "glass", "pane", "concrete", "terracotta", "tile", "candle"];
        let rank = |id: blocks::BlockId| {
            let name = blocks::block(id).name;
            let kind = KINDS.iter().position(|k| name.ends_with(k)).unwrap_or(KINDS.len());
            let color = if name.starts_with("Cream") { Some(0) } else { blocks::COLORS.iter().position(|(stem, _)| name.starts_with(stem)) };
            (kind, color.unwrap_or(16))
        };
        v.sort_by_key(|&id| rank(id));
    }
    v
}

/// What the game's own items are for, by their picture: the page of Blocks
/// that shows them.
fn item_page(icon: &str) -> &'static str {
    const TOOLS: &[&str] = &["pickaxe_", "axe_", "shovel_", "hoe_", "shears", "bucket", "fishing_rod", "watering_can", "sickle", "hammer", "flint_and_steel"];
    const FOOD: &[&str] = &["bread", "roasted_carrots", "fish_", "berries", "apple", "baked_potato", "pumpkin_pie", "berry_pie", "bean_stew", "fish_stew", "porridge", "honey", "fried_egg", "raw_meat", "cooked_meat", "seeds"];
    const ARMS: &[&str] = &["sword_", "armor_", "shield", "bow", "arrow", "sling", "spear"];
    let any = |l: &[&str]| l.iter().any(|p| icon.starts_with(p));
    if icon == "bucket_milk" {
        "Food"
    } else if any(TOOLS) {
        "Tools"
    } else if any(FOOD) {
        "Food"
    } else if any(ARMS) {
        "Gear"
    } else {
        "Stuff"
    }
}

/// The creation whose items are the Brews page of Blocks (its items' icons
/// start with its id).
const BREWS_BY: &str = "brewing/";

/// The things on a page of Blocks: the blocks of `block_shelf` and the
/// game's items by what they're for, with what creations made last.
pub fn thing_shelf(page: &str) -> Vec<crate::items::Thing> {
    use crate::items;
    let mut v: Vec<items::Thing> = block_shelf(page).into_iter().map(items::of_block).collect();
    let game = items::ITEMS.iter().enumerate().filter(|(_, i)| item_page(i.icon) == page).map(|(n, _)| items::FIRST_ITEM + n as items::Thing);
    v.extend(game);
    // what the Brewing creation makes (the vials and every brew) goes with
    // the food
    let brewed = |t: &items::Thing| items::made_item(*t).is_some_and(|i| i.icon.starts_with(BREWS_BY));
    let made = (items::FIRST_MADE_ITEM..items::FIRST_MADE_ITEM + items::MADE_ITEMS as items::Thing).filter(|&t| items::made_item(t).is_some());
    if page == "Food" {
        v.extend(made.filter(brewed));
    } else if page == "From creations" {
        v.extend(made.filter(|t| !brewed(t)));
    }
    v
}

/// How many recipes the item guide shows at a time.
pub const GUIDE_RECIPES: usize = 4;

/// A search over blocks and items, as typed in any item search box: words
/// that must each be somewhere in a name (any case), and `@creation` words
/// that must each be part of the id of the creation that made the thing
/// (`@bricks` finds Brickworks' blocks; `@potluck` the game's own).
pub struct Search {
    words: Vec<String>,
    makers: Vec<String>,
    by_block: std::collections::HashMap<crate::blocks::BlockId, String>,
}

impl Search {
    pub fn new(typed: &str) -> Search {
        let norm = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let (mut words, mut makers) = (vec![], vec![]);
        for w in typed.split_whitespace() {
            match w.strip_prefix('@') {
                Some(m) => makers.push(norm(m)),
                None => words.push(w.to_lowercase()),
            }
        }
        let by_block = if makers.is_empty() { Default::default() } else { crate::made::table().into_iter().map(|e| (e.id, e.creation)).collect() };
        Search { words, makers, by_block }
    }

    /// Whether anything is typed.
    pub fn on(&self) -> bool {
        !self.words.is_empty() || !self.makers.is_empty()
    }

    /// The id of what made a thing: a creation's, or `potluck` for the game's own.
    fn maker(&self, t: crate::items::Thing) -> String {
        let id = match crate::items::block(t) {
            Some(b) => self.by_block.get(&b).cloned(),
            None => crate::items::made_item(t).and_then(|i| i.icon.split('/').next()).map(str::to_string),
        };
        id.unwrap_or_else(|| "potluck".into())
    }

    pub fn matches(&self, t: crate::items::Thing) -> bool {
        let name = crate::items::name(t).to_lowercase();
        if !self.words.iter().all(|w| name.contains(w.as_str())) {
            return false;
        }
        if self.makers.is_empty() {
            return true;
        }
        let maker: String = self.maker(t).chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        self.makers.iter().all(|m| maker.contains(m.as_str()))
    }

    /// Whether a name alone (a chest's contents, which are names) matches
    /// the words; `@creation` words can't be told from a name, so they pass.
    pub fn matches_name(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.words.iter().all(|w| name.contains(w.as_str()))
    }
}

/// Whether a search hides a square of the backpack or a chest: while
/// something is typed only the squares holding a match are shown, packed
/// together, so "flow" narrows a chest to its flowers.
pub fn hidden_by_search(find: &Search, focus: &Focus, kind: &Kind) -> bool {
    if !find.on() {
        return false;
    }
    match kind {
        Kind::Slot(i) => focus.pockets.0.get(*i).is_none_or(|s| s.empty() || !find.matches(s.thing)),
        Kind::Stash(i) => focus.panel.as_ref().and_then(|p| p.things.get(*i)).is_none_or(|(name, _)| !find.matches_name(name)),
        _ => false,
    }
}

/// Where the field with this key is in a menu's items.
pub fn field_at(items: &[Item], key: &str) -> Option<usize> {
    items.iter().position(|i| matches!(&i.kind, Kind::Field { key: k, .. } if k == key))
}

/// Every block and item to look up in the item guide or search for on
/// Blocks, in the order of Blocks' pages, that match what's typed in a
/// search (see `Search`).
pub fn guide_things(search: &str) -> Vec<crate::items::Thing> {
    let q = Search::new(search);
    BLOCK_PAGES.iter().flat_map(|p| thing_shelf(p)).filter(|&t| !q.on() || q.matches(t)).collect()
}

/// The recipes the item guide shows for what it's on now, all of them.
pub fn guide_recipes(focus: &Focus) -> Vec<crate::recipes::Found> {
    match focus.guide {
        Some((t, used)) => crate::recipes::find(crate::items::name(t), used),
        None => vec![],
    }
}

/// A screen's pages (LB and RB, or Tab), and the one open.
pub fn pages(focus: &Focus, info: &WorldInfo) -> Option<(&'static [&'static str], usize)> {
    match focus.screen {
        Screen::Settings => Some((SETTINGS_PAGES, focus.settings_page.min(SETTINGS_PAGES.len() - 1))),
        Screen::Library => {
            let list = shelves(info.in_world);
            Some((list, focus.shelf.min(list.len() - 1)))
        }
        Screen::Blocks => Some((BLOCK_PAGES, focus.blocks_page.min(BLOCK_PAGES.len() - 1))),
        Screen::FriendsMade => Some((MADE_PAGES, focus.made_page.min(MADE_PAGES.len() - 1))),
        Screen::Friends => Some((SOCIAL_PAGES, focus.social.min(SOCIAL_PAGES.len() - 1))),
        Screen::Goals => Some((goalweb::tabs(), focus.goals_group.min(goalweb::tabs().len() - 1))),
        Screen::Discover(make) => {
            let list = if make { crate::discover::MAKE } else { crate::discover::PLAY };
            Some((list, focus.discover.pages[make as usize].min(list.len() - 1)))
        }
        Screen::GamePage(_) => Some((crate::discover::PARTS, focus.discover.part.min(crate::discover::PARTS.len() - 1))),
        Screen::Maker => Some((crate::skins::MAKER_PAGES, focus.maker_page.min(crate::skins::MAKER_PAGES.len() - 1))),
        Screen::Parents if focus.parents_open => Some((PARENT_PAGES, focus.parents_page.min(PARENT_PAGES.len() - 1))),
        Screen::NewWorld(_) => Some((NEW_WORLD_PAGES, focus.new_page.min(NEW_WORLD_PAGES.len() - 1))),
        Screen::Forget(ref id) if !id.is_empty() => Some((CHANGE_PAGES, focus.change_page.min(CHANGE_PAGES.len() - 1))),
        _ => None,
    }
}

#[derive(Resource, Default)]
pub struct Toasts(pub Vec<(String, f32)>);

impl Toasts {
    pub fn push(&mut self, s: impl Into<String>) {
        let s = s.into();
        if self.0.iter().any(|(t, _)| *t == s) {
            return;
        }
        self.0.push((s, 6.0));
        if self.0.len() > 4 {
            self.0.remove(0);
        }
    }
}

#[derive(Resource, Default)]
pub struct Acts(pub Vec<Act>);

#[derive(Resource, Clone)]
pub struct Fonts {
    /// Small text: hints, descriptions, the HUD (Barlow Medium).
    pub ui: Handle<Font>,
    /// Menu lines, tabs and names (Barlow SemiBold).
    pub lines: Handle<Font>,
    /// Screen titles and the little capitals over them (Bungee, which is all capitals).
    pub heading: Handle<Font>,
    pub code: Handle<Font>,
    /// The fonts creations' screens can be in besides those, by the names
    /// they call them (`potluck_hud::FONTS`).
    pub moods: std::collections::HashMap<&'static str, Handle<Font>>,
    /// The game's name as a picture for the title screen: the colored block letters (assets/title/potluck.png, trimmed from assets/title/source/).
    pub logo: Handle<Image>,
    /// Pixel-art wood for signs and notice boards (`ui::wood`): light planks and dark.
    pub planks: Handle<Image>,
    pub planks_wide: Handle<Image>,
    pub dark_wide: Handle<Image>,
    pub dark: Handle<Image>,
    pub dark_small: Handle<Image>,
}

/// Creations' fonts, all under the SIL Open Font License (`assets/fonts/hud`).
const MOODS: &[(&str, &[u8])] = &[
    ("Round", include_bytes!("../../../assets/fonts/hud/VarelaRound-Regular.ttf")),
    ("Old book", include_bytes!("../../../assets/fonts/hud/IMFellDWPica-Regular.ttf")),
    ("Carved", include_bytes!("../../../assets/fonts/hud/MarcellusSC-Regular.ttf")),
    ("Handwritten", include_bytes!("../../../assets/fonts/hud/PatrickHand-Regular.ttf")),
    ("Cartoon", include_bytes!("../../../assets/fonts/hud/BubblegumSans-Regular.ttf")),
    ("Spooky", include_bytes!("../../../assets/fonts/hud/Creepster-Regular.ttf")),
    ("Terminal", include_bytes!("../../../assets/fonts/hud/VT323-Regular.ttf")),
    ("Space", include_bytes!("../../../assets/fonts/hud/Audiowide-Regular.ttf")),
    ("Stencil", include_bytes!("../../../assets/fonts/hud/BlackOpsOne-Regular.ttf")),
];

pub fn fonts(mut fonts: ResMut<Assets<Font>>, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    let ui = fonts.add(Font::from_bytes(include_bytes!("../../../assets/fonts/Barlow-Medium.ttf").to_vec()));
    let lines = fonts.add(Font::from_bytes(include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf").to_vec()));
    let heading = fonts.add(Font::from_bytes(include_bytes!("../../../assets/fonts/Bungee-Regular.ttf").to_vec()));
    let png = include_bytes!("../../../assets/title/potluck.png");
    let logo = Image::from_buffer(png, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::linear(), RenderAssetUsages::RENDER_WORLD)
        .map(|img| images.add(img))
        .unwrap_or_default();
    let moods = MOODS.iter().map(|(name, bytes)| (*name, fonts.add(Font::from_bytes(bytes.to_vec())))).collect();
    let planks = images.add(wood::planks());
    let planks_wide = images.add(wood::planks_wide());
    let dark_wide = images.add(wood::dark_wide());
    let dark = images.add(wood::dark());
    let dark_small = images.add(wood::dark_small());
    commands.insert_resource(Fonts { ui, lines, heading, code: Handle::default(), moods, logo, planks, planks_wide, dark_wide, dark, dark_small });
}

/// What the world shows in the top corner and the title.
#[derive(Resource, Default, Clone)]
pub struct WorldInfo {
    pub line: String,
    /// The line is off the screen for now (still on the pause menu).
    pub quiet: bool,
    pub in_world: bool,
    /// The other players here, for streamer mode to cover (`streamer::names`).
    pub names: Vec<(String, u32)>,
    /// In someone else's world, rather than one this game runs.
    pub joined: bool,
    /// One of a server of many worlds: its portals as this player sees them,
    /// whether this is the Lobby, and whether there's a way back to it.
    pub portals: Option<(Vec<crate::portals::View>, bool, bool)>,
    /// This player runs it: the host, or an op.
    pub ops: bool,
    /// This world has no map, minimap or waypoints (a Lobby's).
    pub no_map: bool,
    /// Potluck's parts a game took off the screen or drew its own way
    /// (`hud::decide`), by their names in `potluck_hud::PARTS`.
    pub hidden: std::collections::BTreeSet<&'static str>,
    /// It took the full map's or the backpack's screen away.
    pub map_off: bool,
    pub backpack_off: bool,
    /// What the camera crew and the recorder are doing, for the filming menus.
    pub film: crate::film::Panel,
}

impl WorldInfo {
    /// Whether Potluck leaves this part of the HUD undrawn.
    pub fn hides(&self, part: &str) -> bool {
        self.hidden.contains(part)
    }
}

// ---------- the menus' contents ----------

/// Armor the Armor creation lets players put on, by what it's called.
pub fn is_armor_name(n: &str) -> bool {
    n == "Shield" || ["cap", "helmet", "coat", "leggings", "boots", "crown", "cloak"].iter().any(|w| n.to_lowercase().ends_with(w))
}

fn info_survival(settings: &Settings) -> bool {
    settings.survival
}

/// What's waiting under Social, in a word or two.
fn social_state(focus: &Focus) -> String {
    if !focus.live.invites.is_empty() {
        return "a party invites you".into();
    }
    if let Some(a) = focus.live.asks.first() {
        return format!("{} asks to join you", a.name);
    }
    if let Some(p) = focus.live.with_others() {
        return format!("party of {}", p.members.len());
    }
    let asks = focus.friends.as_ref().map_or(0, |f| f.asking.len());
    if asks > 0 {
        return if asks == 1 { "1 request".into() } else { format!("{asks} requests") };
    }
    match focus.open_worlds.len().max(focus.live.friends.iter().filter(|f| f.playing.is_some()).count()) {
        0 => String::new(),
        1 => "1 friend playing".into(),
        n => format!("{n} friends playing"),
    }
}

/// The title: where to go, with how things are there, then what's going on
/// right now, as tiles.
fn title_items(focus: &Focus, lib: &Library, settings: &Settings) -> Vec<Item> {
    let d = &focus.discover;
    // ten lines are all the title has room for, so the usual note gives way to the Story line
    let mut v = if focus.status.is_empty() { vec![] } else { vec![note(focus.status.clone())] };
    if let Some(r) = d.recent.first() {
        v.push(go("Continue", Act::Continue, r.name.clone()));
    }
    let playing = d.playing();
    v.push(go("Story", Act::Story, if d.worlds.iter().any(|w| w.story && w.from.as_deref() == Some(crate::worlds::OFFICIAL_STORY)) { "Go on".to_string() } else { String::new() }));
    v.push(go("Play", Act::Discover(false), if playing > 0 { format!("{playing} playing now") } else { String::new() }));
    v.push(button("Make and collect", Act::Discover(true)));
    v.push(go("My worlds", Act::OpenWorlds(false), match d.worlds.len() {
        0 => String::new(),
        1 => "1 world".into(),
        n => format!("{n} worlds"),
    }));
    v.push(go("Social", Act::OpenFriends, social_state(focus)));
    v.push(button("Workshop", Act::OpenLibrary));
    v.push(button("Settings", Act::OpenSettings));
    v.push(button("Quit", Act::Quit));
    let strip = crate::discover::strip(focus, lib, settings);
    if !strip.is_empty() {
        v.push(Item { label: "Right now".into(), kind: Kind::Head });
        v.extend(strip);
    }
    v
}

pub fn menu_items(focus: &Focus, lib: &Library, scripts: &Scripts, settings: &Settings, info: &WorldInfo) -> (String, Vec<Item>) {
    let (title, items) = all_items(focus, lib, scripts, settings, info);
    if settings.streamer {
        return (crate::streamer::cover(&title, &info.names), crate::streamer::menu(items, focus, &info.names));
    }
    (title, items)
}

/// What's on the screen that's open, before streamer mode covers any of it.
fn all_items(focus: &Focus, lib: &Library, scripts: &Scripts, settings: &Settings, info: &WorldInfo) -> (String, Vec<Item>) {
    let settings_pad = focus.keys_pad;
    match &focus.screen {
        Screen::Title => ("Potluck".into(), title_items(focus, lib, settings)),
        Screen::Playing => (String::new(), vec![]),
        Screen::Goals => ("Goals".into(), goalweb::items(focus.goals_group, &focus.goals_done)),
        Screen::About => {
            let mut v = vec![
                note(format!("Potluck {}, a LinuxGroove game.", crate::share::version())),
                note("Created by Drew VanDine, Kaden VanDine and Ken VanDine."),
            ];
            if !settings.young {
                v.push(button("I make videos", Act::Video(crate::video::Ask::Open)));
            }
            if !focus.music_credits.is_empty() {
                v.push(note("Music"));
                v.extend(focus.music_credits.iter().map(|c| note(c.clone())));
                v.push(button("Copy the music credits, for a video", Act::CopyText(format!("Music in Potluck: {}", focus.music_credits.join("; ")))));
                if !focus.status.is_empty() {
                    v.push(note(focus.status.clone()));
                }
            }
            v.push(note("Animations: KayKit Character Animations by Kay Lousberg, CC0."));
            v.push(note("Fonts: Bungee by David Jonathan Ross and Barlow by Jeremy Tribby. For games of players' own: Varela Round, IM Fell DW Pica by Igino Marini, Marcellus SC and Audiowide by Astigmatic, Patrick Hand by Patrick Wagesreiter, Bubblegum Sans by Sudtipos, Creepster by Font Diner, VT323 by Peter Hull and Black Ops One. All under the SIL Open Font License."));
            v.push(note(format!("If something goes wrong, the game's log is in {}.", crate::crashlog::folder().display())));
            v.push(note("The code is free software under the GNU AGPL, version 3 or later, the base game's creations are CC BY 4.0, and every other creation carries its maker's own license."));
            ("About".into(), v)
        }
        Screen::Map | Screen::Waypoint(_) | Screen::Shared(_) | Screen::Chat => focus.made.clone(),
        Screen::Sign(_) => {
            // read first; Edit starts typing on the board
            if !focus.fields.contains_key("sign_edit") {
                return ("Sign".into(), vec![button("Edit", Act::EditSign), button("Close", Act::Resume)]);
            }
            let mut v: Vec<Item> = (1..=crate::holders::LINES).map(|i| {
                let key = format!("sign{i}");
                field(format!("Line {i}"), &key, focus.fields.get(&key).cloned().unwrap_or_default())
            }).collect();
            v.push(note(format!("Up to {} letters a line.", crate::holders::LINE_LEN)));
            v.push(button("Done", Act::WriteSign));
            ("Sign".into(), v)
        }
        Screen::Pause if lib.game_world() => {
            // only what a round has use for
            let mut v = vec![note(info.line.clone()), button("Back to the game", Act::Resume)];
            if let Some((_, lobby, back)) = &info.portals {
                if *back && !*lobby {
                    v.push(button("Back to the Lobby", Act::Portal(crate::portals::LOBBY.into())));
                }
                v.push(button("Other worlds here", Act::OpenPortals));
            }
            if settings.chat {
                v.push(button("Chat", Act::OpenChat));
            }
            if !info.joined {
                v.push(button(if focus.shared.is_some() { "This game is shared" } else { "Share this game" }, Act::OpenShareWorld));
                // the game's knobs are the host's to set
                if let Some(id) = lib.running.iter().find(|id| lib.is_minigame(id) && scripts.vms.get(*id).is_some_and(|vm| !vm.knobs.is_empty())) {
                    v.push(button("Game settings", Act::Tweak(id.clone())));
                }
            }
            v.push(go("Social", Act::OpenFriends, social_state(focus)));
            if let Some(id) = crate::photos::cover_of(lib) {
                v.push(button("Take cover picture", Act::TakeCover(id.clone())));
            }
            if focus.account.as_ref().is_some_and(|a| a.tester) {
                v.push(button("Send feedback", Act::OpenFeedback));
            }
            v.push(button("Settings", Act::OpenSettings));
            v.push(button("Leave the game", Act::Leave));
            ("Paused".into(), v)
        }
        Screen::Pause => {
            let mut v = vec![note(info.line.clone()), button("Back to the world", Act::Resume)];
            if let Some((_, lobby, back)) = &info.portals {
                if *back && !*lobby {
                    v.push(button("Back to the Lobby", Act::Portal(crate::portals::LOBBY.into())));
                }
                v.push(button("Other worlds here", Act::OpenPortals));
            }
            if !info.no_map {
                v.push(button("Map", Act::OpenMap));
            }
            if settings.chat {
                v.push(button("Chat", Act::OpenChat));
            }
            v.push(button("Goals", Act::OpenGoals));
            v.push(go("Social", Act::OpenFriends, social_state(focus)));
            v.push(go("This world", Act::OpenThisWorld, focus.shared.as_ref().map(|_| "shared".to_string()).unwrap_or_default()));
            if focus.account.as_ref().is_some_and(|a| a.tester) {
                v.push(button("Send feedback", Act::OpenFeedback));
            }
            if info.ops {
                v.push(button("Command log", Act::Log(crate::logpage::Ask::Look)));
            }
            v.push(button("Settings", Act::OpenSettings));
            v.push(button("Leave this world", Act::Leave));
            ("Paused".into(), v)
        }
        Screen::Inside(id) => {
            let Some(c) = lib.list.get(id) else { return ("Gone".into(), vec![button("Back", Act::Back)]) };
            let m = &c.manifest;
            let mut v = vec![note(format!("{} by {}", kind_name(&m.kind), m.by))];
            if !m.about.is_empty() {
                v.push(note(m.about.clone()));
            }
            if let Some(r) = &m.remix_of {
                v.push(note(format!("A remix of {r}")));
            }
            if c.stray_cover() {
                v.push(note("The cover picture in its folder isn't used: covers are pictures the game takes. Bring it into a world or play it, then choose Take cover picture."));
            }
            // a game is played in a world of its own, as from Play
            if lib.is_minigame(id) && !info.in_world {
                v.push(button("Play", Act::SoloGame(id.clone())));
                if settings.share_worlds {
                    v.push(button("Host for friends", Act::HostGame(id.clone())));
                }
            }
            let vm = scripts.vms.get(id);
            if vm.map(|v| !v.knobs.is_empty()).unwrap_or(false) {
                v.push(button("Tweak", Act::Tweak(id.clone())));
            }
            if c.editable() {
                v.push(button("Edit in my editor", Act::EditFolder(id.clone())));
                // where its screen is up, so every change is seen in the game
                if info.in_world && lib.running.contains(id) && settings.game_huds && (lib.is_minigame(id) || !m.hud.is_empty()) {
                    v.push(button("Arrange the HUD", Act::Arrange(id.clone())));
                }
                if info.in_world && lib.running.contains(id) && crate::photos::may_cover(lib, id) {
                    v.push(button("Take cover picture", Act::TakeCover(id.clone())));
                }
                if crate::photos::taken(id).is_file() {
                    v.push(button("Automatic cover", Act::DropCover(id.clone())));
                }
            } else {
                v.push(button("Remix (make my own copy)", Act::Remix(id.clone())));
            }
            let mark = lib.marks.get(id).filter(|m| m.version > 0);
            if c.editable() && settings.sharing {
                v.push(button(if mark.is_some() { "Share a new version" } else { "Share" }, Act::Share(id.clone())));
                if !settings.young && m.from.as_ref().is_some_and(|f| f.code.is_some() || f.base.is_some()) {
                    v.push(button("Suggest my change to the original", Act::Suggest(id.clone())));
                }
                if mark.is_some() {
                    v.push(button("Changes others suggested", Act::OpenSuggestions(id.clone())));
                }
            }
            if let Some(mk) = mark {
                v.push(button("See it on the market", Act::Market(format!("/c/{}", mk.code), m.name.clone())));
                // what the market says of it now, once it has been asked
                match focus.my_made.as_ref().and_then(|l| l.iter().find(|x| x.code == mk.code)) {
                    Some(x) if x.withdrawn || x.listing == "withdrawn" => {
                        v.push(note("It's off the market. What uses it keeps working, and anyone with its code can load it. Sharing it again lists it again under the same code."));
                    }
                    Some(x) if x.removed || x.listing == "removed" => {
                        v.push(note("It's no longer on the market. Sharing it again makes a new code."));
                    }
                    Some(x) if x.version > mk.version => {
                        v.push(note(format!(
                            "The market has version {} and this copy is from version {}, maybe with changes of yours. Sharing from here would make version {}.",
                            x.version, mk.version, x.version + 1
                        )));
                    }
                    _ => {}
                }
            }
            if !c.editable() && matches!(c.origin, Origin::Code(_)) {
                v.push(button("Report it", Act::Report(id.clone())));
            }
            if m.on_screen_only() {
                // a screen creation is for this player's own screen, in any world
                if lib.screens.contains(id) {
                    v.push(button("Take off my screen", Act::Stop(id.clone())));
                } else {
                    v.push(button("Show on my screen", Act::Run(id.clone())));
                }
            } else if !info.in_world && !lib.is_minigame(id) {
                v.push(note("This is a creation, not a world to visit. It runs inside a world: start or open one, then open it again from the pause menu's Creations and choose Bring into this world."));
            } else if info.in_world {
                if lib.running.contains(id) {
                    v.push(button("Take out of this world", Act::Stop(id.clone())));
                } else {
                    v.push(button("Bring into this world", Act::Run(id.clone())));
                }
            }
            v.push(button("Back", Act::Back));
            for line in crate::commands::made::Commands::page(c) {
                v.push(note(line));
            }
            let lic = format!("License {} · {} files · {:.1} KB", m.license, c.files.len(), c.size() as f32 / 1024.0);
            v.push(note(lic));
            if let Some(code) = &c.code {
                v.push(note(format!("Code {}", pretty_code(code))));
            }
            (m.name.clone(), v)
        }
        Screen::Tweak(id) => {
            let name = lib.list.get(id).map(|c| c.manifest.name.clone()).unwrap_or_default();
            let mut v = vec![note("Changes show at once, for everyone in this world.")];
            if let Some(vm) = scripts.vms.get(id) {
                for k in &vm.knobs {
                    let kind = match &k.value {
                        KnobValue::Number(n) => Kind::Slider { key: k.key.clone(), value: *n, min: k.min, max: k.max },
                        KnobValue::Toggle(b) => Kind::Toggle { key: k.key.clone(), value: *b },
                        KnobValue::Color(c) => Kind::Swatch { key: k.key.clone(), value: c.clone() },
                    };
                    v.push(Item { label: k.label.clone(), kind });
                }
            }
            if !lib.game_world() {
                v.push(button("Back to the code", Act::Inside(id.clone())));
            }
            v.push(button("Put the knobs back", Act::ResetKnobs(id.clone())));
            v.push(button("Done", Act::Resume));
            (format!("Tweak {name}"), v)
        }
        Screen::Share(id) => {
            let c = lib.list.get(id);
            let name = c.map(|c| c.manifest.name.clone()).unwrap_or_default();
            let mut v = vec![];
            if let Some(code) = c.and_then(|c| c.code.clone()) {
                v.push(Item { label: pretty_code(&code), kind: Kind::Big });
                if lib.marks.get(id).is_some_and(|m| m.version > 0) {
                    v.push(note(format!("{}/c/{code}", host(&settings.market))));
                }
                v.push(note("Say it or type it: anyone can load it from Enter a code."));
            }
            if !settings.sharing {
                v.push(note("A parent turned sharing off. It's under Settings, Family."));
            } else if c.is_some_and(|c| c.editable()) {
                if !settings.young {
                    let everyone = lib.marks.get(id).is_some_and(|m| m.everyone);
                    v.push(button(if everyone { "Publish this version to Everyone" } else { "Publish to Everyone" }, Act::ShareTo(id.clone(), true)));
                    v.push(note("On the market for anyone to find, once a moderator has looked at it."));
                }
                if let Some(j) = focus.jam.as_ref().filter(|_| !settings.young) {
                    if lib.marks.get(id).is_some_and(|m| m.everyone && m.version > 0) {
                        v.push(button(format!("Enter it in this week's jam: {}", j.theme), Act::EnterJam(id.clone())));
                        v.push(note("Stars it gets until the jam ends count. The four with the most go on the Green of every new world for a month."));
                    } else {
                        v.push(note(format!("This week's jam is \u{201c}{}\u{201d}: share it to Everyone to enter it.", j.theme)));
                    }
                }
                v.push(button("Share with friends by code", Act::ShareTo(id.clone(), false)));
                v.push(note(if settings.young { "Give the code to your friends: only people who have it can load it." } else { "Only people you give the code to can load it." }));
                v.push(button(if lib.drafts.contains_key(id) { "Your draft, out with friends" } else { "Test with friends" }, Act::OpenDraft(id.clone())));
                match lib.marks.get(id).map_or(0, |m| m.version) {
                    0 => {}
                    // nothing before the first to go back to
                    1 => v.push(button("Take it off the market", Act::OpenUnpublish(id.clone()))),
                    _ => v.push(button("Go back a version or take it down", Act::OpenUndo(id.clone()))),
                }
            } else {
                v.push(note("Remix it to share a version of your own."));
            }
            v.push(note(focus.status.clone()));
            if let Some((_, everyone)) = focus.unchanged.as_ref().filter(|(u, _)| u == id) {
                v.push(button(if *everyone { "Publish again anyway" } else { "Share again anyway" }, Act::ShareForce(id.clone(), *everyone)));
            }
            v.push(button("Back", Act::Inside(id.clone())));
            (format!("Share {name}"), v)
        }
        Screen::AgentShare(id, everyone) => {
            let name = lib.list.get(id).map(|c| c.manifest.name.clone()).unwrap_or_else(|| id.clone());
            let mut asks = vec![note(format!("Your coding helper asks to share \u{201c}{name}\u{201d} on the market as you."))];
            asks.push(note(if *everyone {
                "To Everyone: on the market for anyone to find, once a moderator has looked at it."
            } else {
                "By code only: only people you give the code to can load it."
            }));
            if lib.list.get(id).is_some_and(|c| c.cover_path().is_some()) {
                asks.push(note("Its cover picture goes with it."));
            }
            asks.push(note("Nothing is shared unless you say yes."));
            dialog(
                format!("Share {name}?"),
                asks,
                button("Not now", Act::AgentShare(false)),
                vec![button(if *everyone { "Publish to Everyone" } else { "Share by code" }, Act::AgentShare(true))],
                &focus.status,
            )
        }
        Screen::Feedback => {
            let typed = |k: &str| focus.fields.get(k).cloned().unwrap_or_default();
            let v = vec![
                note("Tell us what happened, or what you'd change. Where you are, the game's version and the end of its log go with it."),
                Item { label: "Brief title".into(), kind: Kind::Field { key: "fb_title".into(), value: typed("fb_title") } },
                Item { label: "Description".into(), kind: Kind::Field { key: "fb_body".into(), value: typed("fb_body") } },
                button("Send it", Act::SendFeedback),
                note(focus.status.clone()),
                button("Back", Act::Back),
            ];
            ("Send feedback".into(), v)
        }
        Screen::Suggest(id) => {
            let orig = lib.list.get(id).and_then(|c| c.manifest.remix_of.clone()).unwrap_or_else(|| "the original".into());
            let v = vec![
                note(format!("Your remix goes to the maker of {orig} as a suggestion. If they like it, they merge it into theirs, with your name on the change.")),
                Item { label: "What does it change?".into(), kind: Kind::Field { key: "suggest".into(), value: focus.fields.get("suggest").cloned().unwrap_or_default() } },
                button("Send it", Act::SendSuggestion(id.clone())),
                note(focus.status.clone()),
                button("Back", Act::Inside(id.clone())),
            ];
            ("Suggest a change".into(), v)
        }
        Screen::Suggestions(id) => {
            let mut v = vec![];
            if focus.suggestions.is_empty() && focus.status.is_empty() {
                v.push(note("Nothing yet. When someone remixes it and suggests their change, it shows up here."));
            }
            for s in &focus.suggestions {
                v.push(note(format!("\u{201c}{}\u{201d} from {}, in their {}", s.title, s.by, s.from_name)));
                v.push(button("Try it in this world", Act::TrySuggestion(s.from_code.clone(), s.from_version)));
                v.push(button("Merge it into mine", Act::Merge(id.clone(), s.id)));
                v.push(button("No thanks", Act::CloseSuggestion(id.clone(), s.id)));
            }
            v.push(note(focus.status.clone()));
            v.push(button("Back", Act::Inside(id.clone())));
            ("Suggested changes".into(), v)
        }
        Screen::Report(id) => {
            dialog(
                "Report it",
                vec![note("What's wrong with it? A moderator looks at every report, and enough of them hide it until then.")],
                button("Back", Act::Inside(id.clone())),
                REPORTS.iter().map(|(reason, label)| button(*label, Act::SendReport(id.clone(), (*reason).into()))).collect(),
                "",
            )
        }
        Screen::Link => {
            let mut v = vec![];
            let title = match &focus.link {
                Some((url, title)) => {
                    v.push(Item { label: url.clone(), kind: Kind::Qr });
                    v.push(note("Point a phone's camera at it to carry on there, signed in as you. It works once, in the next five minutes."));
                    // played with a controller there's likely no browser (or
                    // no way to use one), so the code to scan is all there is
                    if !settings_pad {
                        v.push(button("Open it on this screen", Act::OpenUrl(url.clone())));
                    }
                    title.clone()
                }
                None => {
                    v.push(note(if focus.status.is_empty() { "Asking the market for a link...".to_string() } else { focus.status.clone() }));
                    "Make and collect".into()
                }
            };
            v.push(button("Back", Act::Back));
            (title, v)
        }
        Screen::Devices if focus.first_run => {
            let typed = focus.fields.get("link").cloned().unwrap_or_default();
            let mut v = vec![
                note("On your other device, choose Settings, then Link a device, then make a code, and type it here. A recovery code from the market works too."),
                Item { label: "A code from another device, or a recovery code".into(), kind: Kind::Field { key: "link".into(), value: typed.clone() } },
                button("Play as that account here", Act::LinkDevice(typed)),
            ];
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::AskLink));
            ("Link to your account".into(), v)
        }
        Screen::Devices => {
            let mut v = vec![];
            match &focus.account {
                Some(a) if a.linked => v.push(note(format!("This device plays as {} (@{}), linked from another device.", a.name, a.handle))),
                Some(a) => v.push(note(format!("This device plays as {} (@{}).", a.name, a.handle))),
                None => {}
            }
            v.push(note("Play as you on another device too: your name, your block head and what you've shared come along."));
            if let Some(code) = &focus.link_code {
                v.push(Item { label: code.clone(), kind: Kind::Big });
                v.push(note("On the other device, choose Settings, then Link a device, and type this in the next ten minutes. It works once."));
            }
            v.push(button(if focus.link_code.is_some() { "Make another code" } else { "Make a code for another device" }, Act::MakeLinkCode));
            let typed = focus.fields.get("link").cloned().unwrap_or_default();
            v.push(Item { label: "A code from another device, or a recovery code".into(), kind: Kind::Field { key: "link".into(), value: typed.clone() } });
            v.push(button("Play as that account here", Act::LinkDevice(typed)));
            if focus.account.as_ref().is_some_and(|a| a.linked) {
                v.push(button("Unlink this device", Act::UnlinkDevice));
            }
            v.push(button("Your devices and recovery code on the market", Act::Market("/me/devices".into(), "Your devices".into())));
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenSettings));
            ("Link a device".into(), v)
        }
        Screen::Age(_) => {
            let [month, year] = focus.birth;
            let mut v = vec![
                note(if focus.first_run { "Welcome to Potluck, a block world where every creature, block and game is made by players, for you to read, change and share. First, when's your birthday? It sets what you can do online. It isn't kept, and a parent can change it later in Settings, Family." } else { "When's your birthday? Younger players share with friends, by code, and play on servers open to all ages. It isn't kept; a parent can change it later in Settings, Family." }),
                Item { label: "Month".into(), kind: Kind::Choice { act: Act::Birth(0, 1), value: MONTHS[month.clamp(0, 11) as usize].into(), colour: None } },
                Item { label: "Year".into(), kind: Kind::Choice { act: Act::Birth(2, 1), value: year.to_string(), colour: None } },
                field("Or type the year", "birthyear", focus.fields.get("birthyear").cloned().unwrap_or_default()),
                button("That's my birthday", Act::SetBirthday),
            ];
            if !focus.first_run {
                v.push(button("Back", Act::Back));
            }
            ("When's your birthday?".into(), v)
        }
        Screen::FirstLink => (
            "Played Potluck before?".into(),
            vec![
                note("If you already have an account on another device, link this one to it. Your name and your look come along, so there's nothing to set up again."),
                button("Link to my account", Act::OpenDevices),
                button("No, I'm new here", Act::AskName),
            ],
        ),
        Screen::FirstName => (
            "What should we call you?".into(),
            vec![
                note("This is the name other players see. We picked one for you; keep it or type your own. You can change it later in Settings."),
                Item { label: "Your name".into(), kind: Kind::Field { key: "name".into(), value: focus.fields.get("name").cloned().unwrap_or_else(|| settings.name.clone()) } },
                button("That's my name", Act::FirstLook),
            ],
        ),
        Screen::Parents => {
            let mut v = vec![];
            if !focus.parents_open {
                v.push(note("These are for a parent or carer. Type the PIN to change them."));
                let pin = focus.fields.get("pin").cloned().unwrap_or_default();
                v.push(Item { label: "PIN".into(), kind: Kind::Field { key: "pin".into(), value: pin.clone() } });
                v.push(button("Unlock", Act::UnlockParents(pin)));
            } else if pages(focus, info).is_some_and(|(_, n)| n == 1) {
                let pin = focus.fields.get("newpin").cloned().unwrap_or_default();
                let label = if settings.parent_pin.is_empty() { "A PIN, so only you can change these" } else { "A new PIN" };
                v.push(Item { label: label.into(), kind: Kind::Field { key: "newpin".into(), value: pin.clone() } });
                v.push(button(if settings.parent_pin.is_empty() { "Set the PIN" } else { "Change the PIN" }, Act::SetPin(pin)));
            } else {
                v.push(Item { label: "Under 13: by code, friends, all-ages servers".into(), kind: Kind::Toggle { key: "young".into(), value: settings.young } });
                v.push(Item { label: "Can share creations".into(), kind: Kind::Toggle { key: "sharing".into(), value: settings.sharing } });
                v.push(Item { label: "Can join servers from the market's list".into(), kind: Kind::Toggle { key: "servers".into(), value: settings.servers } });
                v.push(toggle("Can chat in a world", "chat", settings.chat));
                if settings.young {
                    v.push(toggle("Can type chat (off: quick lines)", "young_typing", !settings.young_quick_lines));
                }
                v.push(toggle("Can share worlds with friends", "share_worlds", settings.share_worlds));
                v.push(toggle("Can join friends' worlds", "join_worlds", settings.join_worlds));
                v.push(toggle("New friends need your OK (this PIN)", "friends_ok", settings.friends_ok));
                // only younger players are kept out of those worlds
                if settings.young {
                    v.push(toggle("Can play in worlds with unchecked creations", "unchecked", settings.unchecked));
                }
                v.push(toggle("Connect through LinuxGroove, hiding this address", "through_relay", settings.through_relay));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenSettings));
            ("Family".into(), v)
        }
        Screen::Join => {
            let mut v = vec![];
            // first, so it's never below the fold
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            if settings.join_worlds {
                for w in &focus.open_worlds {
                    let here = if w.players == 1 { "1 here".to_string() } else { format!("{} here", w.players) };
                    let label = if w.invited { format!("{} invited you: {}  ·  {here}", w.by, w.name) } else { format!("{}  ·  {here}", w.name) };
                    v.push(button(label, Act::JoinCode(w.code.clone())));
                }
                let typed = focus.fields.get("worldcode").cloned().unwrap_or_default();
                v.push(Item { label: "A world code, like K7F-Q2M".into(), kind: Kind::Field { key: "worldcode".into(), value: typed.clone() } });
                v.push(button("Join that world", Act::JoinCode(typed)));
            } else {
                v.push(note("A parent turned off joining friends' worlds over the internet. Worlds on this network still work."));
            }
            if focus.lan.is_empty() {
                v.push(note("Looking for worlds on this network..."));
            }
            for (name, addr) in &focus.lan {
                v.push(button(format!("{name}  ({addr})"), Act::JoinAddress(addr.clone())));
            }
            v.push(button("Servers on the market", Act::OpenServers));
            v.push(Item { label: "Or type an address".into(), kind: Kind::Field { key: "address".into(), value: focus.fields.get("address").cloned().unwrap_or_default() } });
            v.push(button("Join that address", Act::JoinAddress(focus.fields.get("address").cloned().unwrap_or_default())));
            v.push(button("Back", Act::Back));
            ("Join a friend".into(), v)
        }
        Screen::Portals => {
            let mut v = vec![];
            match &info.portals {
                Some((list, _, _)) if !list.is_empty() => {
                    for p in list {
                        let mut label = p.name.clone();
                        if p.here {
                            label.push_str("  ·  you're here");
                        } else {
                            if p.max > 0 {
                                label.push_str(&format!("  ·  {} of {}", p.players, p.max));
                            }
                            if !p.state.word().is_empty() && p.state != crate::portals::State::Open {
                                label.push_str(&format!(", {}", p.state.word()));
                            }
                        }
                        v.push(button(label, if p.here { Act::Resume } else { Act::Portal(p.id.clone()) }));
                        let mut about = p.about.clone();
                        if !p.mode.is_empty() && p.mode != "choose" {
                            if !about.is_empty() {
                                about.push_str("  ·  ");
                            }
                            about.push_str(&format!("{}{}", p.mode[..1].to_uppercase(), &p.mode[1..]));
                        }
                        if !p.why_not.is_empty() && !p.here {
                            if !about.is_empty() {
                                about.push_str("  ·  ");
                            }
                            about.push_str(&p.why_not);
                        }
                        if !about.is_empty() {
                            v.push(note(about));
                        }
                    }
                }
                _ => v.push(note("This world has no portals to other worlds.")),
            }
            v.push(button("Back", Act::Back));
            ("Worlds".into(), v)
        }
        Screen::Servers => {
            let mut v = vec![];
            if !settings.servers {
                v.push(note("A parent turned off servers from the market's list. Friends' worlds still work, from Join a friend."));
                v.push(button("Back", Act::Back));
                return ("Servers".into(), v);
            }
            if settings.young {
                v.push(note("Servers open to players of all ages."));
            }
            for s in focus.servers.iter().filter(|s| s.all_ages || !settings.young) {
                let full = s.max_players > 0 && s.players >= s.max_players;
                let label = format!("{}  ·  {} of {} here{}", s.name, s.players, s.max_players, if full { ", full" } else { "" });
                v.push(button(label, Act::JoinAddress(s.address.clone())));
                let mut about = s.about.clone();
                if !s.creations.is_empty() {
                    if !about.is_empty() {
                        about.push_str("  ·  ");
                    }
                    about.push_str(&format!("Runs {}", s.creations.join(", ")));
                }
                if s.join == "signed-in" || s.join == "list" {
                    if !about.is_empty() {
                        about.push_str("  ·  ");
                    }
                    about.push_str(if s.join == "list" { "Invited players only" } else { "Signed-in players only" });
                }
                if !about.is_empty() {
                    v.push(note(about));
                }
            }
            if focus.servers.is_empty() && focus.status.is_empty() {
                v.push(note("Asking the market..."));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::Back));
            ("Servers".into(), v)
        }
        Screen::Worlds(host) => {
            let host = *host;
            let mut v = vec![];
            if host {
                v.push(note("Friends on this network can join, or anyone you give the address to."));
            }
            if focus.worlds.is_empty() {
                // a first world is one choice away
                v.push(button("A new survival world", Act::QuickWorld(host, true)));
                v.push(note("Gather, build and get through the night. Most players start here."));
                v.push(button("A new creative world", Act::QuickWorld(host, false)));
                v.push(note("Every block, no danger: build anything."));
                v.push(button("Choose everything about a new world", Act::NewWorld(host)));
            } else {
                v.push(button("New world", Act::NewWorld(host)));
            }
            if !host {
                v.push(button("Join a world", Act::OpenJoin));
            }
            for k in &focus.worlds {
                let mode = if k.game { "a game" } else { crate::worlds::mode_word(k) };
                v.push(go(k.name.clone(), Act::PlayWorld(k.id.clone(), host), format!("{mode}  \u{b7}  {}", crate::worlds::ago(k.played))));
            }
            if !focus.worlds.is_empty() {
                v.push(button("Change or delete a world", Act::OpenForget(String::new())));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::Back));
            ((if host { "Host a world" } else { "My worlds" }).into(), v)
        }
        Screen::Discover(make) => crate::discover::items(focus, lib, settings, info, *make),
        Screen::GamePage(key) => crate::discover::thing_items(key, focus, lib, settings, info),
        Screen::ReportCode(code) => {
            let name = focus.discover.item(code).map(|i| i.name.clone()).unwrap_or_else(|| pretty_code(code));
            let choices = REPORTS.iter().map(|(reason, label)| button(*label, Act::ReportCode(code.clone(), reason.to_string()))).collect();
            dialog(format!("Report {name}"), vec![note("What's wrong with it? A moderator will look. Who made it isn't told who reported it.")], button("Back", Act::Back), choices, &focus.status)
        }
        Screen::ThisWorld => {
            let mut v = vec![];
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            if !info.joined {
                let state = match &focus.shared {
                    Some(sh) => pretty_world_code(&sh.code),
                    None => String::new(),
                };
                v.push(go("Share this world", Act::OpenShareWorld, state));
            }
            let n = lib.running.len();
            v.push(go("Creations here", Act::OpenLibrary, if n == 1 { "1 running".into() } else { format!("{n} running") }));
            v.push(button("Enter a code", Act::OpenCode));
            v.push(button("Friends' creations", Act::OpenFriendsMade));
            if let Some(id) = focus.this_world.clone().filter(|_| !info.joined) {
                v.push(button("Its name, rules and settings", Act::OpenForget(id)));
            }
            if let Some(j) = &focus.jam {
                v.push(go("This week's jam", Act::Market(format!("/jams/{}", j.slug), j.theme.clone()), j.theme.clone()));
            }
            v.push(go("Stream and film", Act::Film(crate::film::Ask::Open), if settings.streamer { "Streamer mode on" } else { "" }));
            v.push(button("Back", Act::Back));
            ("This world".into(), v)
        }
        Screen::Forget(id) if id.is_empty() => {
            let mut v: Vec<Item> = focus.worlds.iter().map(|k| button(k.name.clone(), Act::OpenForget(k.id.clone()))).collect();
            v.push(button("Back", Act::OpenWorlds(false)));
            ("Which world?".into(), v)
        }
        Screen::Forget(id) => {
            let Some(k) = focus.worlds.iter().find(|k| k.id == *id) else { return ("Gone".into(), vec![button("Back", Act::OpenWorlds(false))]) };
            let on = |b: bool| if b { "On" } else { "Off" };
            let mut v = vec![];
            match CHANGE_PAGES[focus.change_page.min(CHANGE_PAGES.len() - 1)] {
                "World" => {
                    let name = focus.fields.get("world_name").cloned().unwrap_or_else(|| k.name.clone());
                    v.push(field("Name", "world_name", name));
                    v.push(button("Rename it", Act::RenameWorld(id.clone())));
                    v.push(button(format!("Danger: {}", k.danger.label()), Act::WorldDanger(id.clone())));
                    v.push(note(danger_note(k.danger)));
                    v.push(button(format!("Starting kit for new players: {}", on(!k.kit.is_empty())), Act::WorldSetting(id.clone(), "starting_kit".into())));
                    if k.story {
                        v.push(button("Start the story over", Act::StartOver(id.clone())));
                        v.push(note("Clears what you built and your progress in this story. Close it first."));
                    }
                    if settings.sharing && !(k.story && k.from.is_some()) {
                        v.push(button("Share it on the market", Act::OpenPublish(id.clone())));
                    }
                    v.push(button(format!("Delete {} for good", k.name), Act::ForgetWorld(id.clone())));
                }
                "Rules" => {
                    v.push(button(format!("Fire spreads: {}", on(k.rules.fire_spreads)), Act::WorldRule(id.clone(), "fire_spreads".into())));
                    v.push(button(format!("Creatures start fires: {}", on(k.rules.mob_griefing)), Act::WorldRule(id.clone(), "mob_griefing".into())));
                    v.push(button(format!("Players can hurt each other: {}", on(k.rules.pvp)), Act::WorldRule(id.clone(), "pvp".into())));
                    v.push(button(format!("Keep what you carry: {}", on(k.rules.keep_inventory)), Act::WorldRule(id.clone(), "keep_inventory".into())));
                    if !k.story {
                        v.push(button(format!("Cheats: {}", on(k.cheats)), Act::WorldSetting(id.clone(), "cheats".into())));
                        if k.cheats {
                            v.push(button(format!("Commands for creations' makers: {}", on(k.makers)), Act::WorldSetting(id.clone(), "creation_developers".into())));
                        }
                    }
                    v.push(button(format!("Collaborative mode: {}", on(k.rules.guests_bring)), Act::WorldRule(id.clone(), "guests_bring".into())));
                    v.push(note("Collaborative mode lets everyone who joins bring their own creations and tweak the ones running."));
                    if k.story {
                        v.push(note("A story is played as written: survival, no cheats."));
                    } else {
                        v.push(button(format!("Mode kept: {}", crate::worlds::mode_label(k.mode)), Act::WorldMode(id.clone())));
                    }
                }
                _ => {
                    v.push(button(format!("The day goes by: {}", on(k.daylight)), Act::WorldSetting(id.clone(), "daylight".into())));
                    v.push(note("Every setting of this world is in one text file, with what each does. Change it with any editor, then read it back here, or just play: the game reads it when the world opens."));
                    v.push(button("Open the settings file", Act::EditWorldFile(id.clone())));
                    v.push(button("Read it again", Act::ReloadWorldFile(id.clone())));
                    if let Some(p) = crate::worlds::config_path(id) {
                        v.push(note(p.display().to_string()));
                    }
                }
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenWorlds(false)));
            (k.name.clone(), v)
        }
        Screen::NewWorld(host) => {
            let host = *host;
            let d = &focus.new_world;
            let on = |b: bool| if b { "On" } else { "Off" };
            let row = |label: &str, key: &str, value: String| Item { label: label.into(), kind: Kind::Choice { act: Act::NewOpt(key.into(), 1), value, colour: None } };
            let mut v = vec![];
            match NEW_WORLD_PAGES[focus.new_page.min(NEW_WORLD_PAGES.len() - 1)] {
                "World" => {
                    v.push(field("Name", "nw_name", focus.fields.get("nw_name").cloned().unwrap_or_else(|| d.name.clone())));
                    v.push(field("Seed", "nw_seed", focus.fields.get("nw_seed").cloned().unwrap_or_else(|| d.seed.clone())));
                    v.push(note("A seed is a number or any words: the same one makes the same land. Leave it empty for one of its own."));
                    let mode = match d.game.mode.as_str() {
                        "survival" => "Survival",
                        "creative" => "Creative",
                        _ => "Each player's own",
                    };
                    v.push(row("Game mode", "mode", mode.into()));
                    v.push(row("Keep everyone in it", "locked", on(d.game.locked).into()));
                    v.push(row("Danger", "difficulty", crate::worldcfg::danger_of(&d.game.difficulty).unwrap_or_default().label().into()));
                    v.push(row("Starting kit for new players", "starting_kit", on(!d.game.starting_kit.is_empty()).into()));
                }
                "Rules" => {
                    v.push(row("Cheats", "cheats", on(d.game.cheats).into()));
                    v.push(row("Keep what you carry", "keep_inventory", on(d.game.keep_inventory).into()));
                    v.push(row("Fire spreads", "fire_spreads", on(d.rules.fire_spreads).into()));
                    v.push(row("Creatures start fires", "mob_griefing", on(d.rules.mob_griefing).into()));
                    v.push(row("Players can hurt each other", "pvp", on(d.rules.pvp).into()));
                    v.push(row("Collaborative mode", "guests_bring", on(d.rules.guests_bring).into()));
                    v.push(note("Cheats are commands like /gamemode, /tp, /time and /give. Collaborative mode lets friends who join bring their own creations."));
                }
                "Day and start" => {
                    v.push(row("The day goes by", "cycle", on(d.time.cycle).into()));
                    v.push(row("Start at", "time", crate::worldcfg::time_label(&d.time.start)));
                    v.push(row("Begin in", "biome", crate::worldcfg::biome_label(&d.start.biome).into()));
                    v.push(note("Begin in puts new players at the nearest land of that kind. With no day cycle, the sun stays where Start at puts it."));
                }
                "Creations" => {
                    let mut own: Vec<&crate::creations::Creation> = lib.list.values().filter(|c| c.origin == crate::creations::Origin::Mine).collect();
                    own.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
                    if own.is_empty() {
                        v.push(note("You haven't made any creations of your own yet. The base game's run in every world."));
                    } else {
                        v.push(note("Which of your creations run in this world from the start."));
                        for c in own {
                            v.push(row(&c.manifest.name, &format!("creation:{}", c.id), on(d.creations.enable.contains(&c.id)).into()));
                        }
                    }
                    if !d.creations.disable.is_empty() {
                        v.push(note(format!("Turned off here: {}", d.creations.disable.join(", "))));
                    }
                }
                _ => {
                    v.push(note("Every setting is also a text file, with what each does. Write it, edit it in any editor, read it back, and the world starts with what it says."));
                    v.push(button("Write it and open it", Act::NewWorldFile));
                    if let Some(p) = focus.draft_id.as_deref().and_then(crate::worlds::config_path) {
                        v.push(button("Read it again", Act::NewWorldReload));
                        v.push(note(p.display().to_string()));
                    }
                }
            }
            v.push(button(if host { "Make it and host it" } else { "Make the world" }, Act::MakeWorld(host)));
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::NewWorldCancel(host)));
            ((if host { "A new world to host" } else { "A new world" }).into(), v)
        }
        Screen::PublishWorld(id) => {
            let Some(k) = focus.worlds.iter().find(|k| k.id == *id) else { return ("Gone".into(), vec![button("Back", Act::OpenWorlds(false))]) };
            let mut v = vec![note("Whoever loads it gets this world as it is now, with the creations running in it. Share those first.")];
            v.push(button(format!("Mode: {}", crate::worlds::mode_label(k.mode)), Act::WorldMode(id.clone())));
            if !settings.young {
                let everyone = focus.fields.get("world_everyone").is_none_or(|v| v == "1");
                v.push(button(if everyone { "Who finds it: Everyone on the market" } else { "Who finds it: Only who has its code" }, Act::WorldEveryone));
            }
            v.push(button("Share it as a world", Act::PublishWorld(id.clone(), false)));
            v.push(button("Share it as a game", Act::PublishWorld(id.clone(), true)));
            v.push(note("A game starts fresh every time someone plays it, and keeps its boards."));
            v.push(button("Share it as a story", Act::PublishStory(id.clone())));
            v.push(note("A story shares only the seed and where it starts. Each player gets their own copy, in survival with no cheats."));
            if let Some(code) = &k.shared {
                v.push(note(format!("Shared as {}. Sharing again makes a new version.", pretty_code(code))));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenForget(id.clone())));
            (format!("Share {}", k.name), v)
        }
        Screen::Code => {
            let code = focus.fields.get("code").cloned().unwrap_or_default();
            let mut v = vec![note("Codes are 8 letters and numbers, like N8GT-3WFA.")];
            v.push(Item { label: "Code".into(), kind: Kind::Field { key: "code".into(), value: code.clone() } });
            v.push(button("Load it", Act::LoadCode(code)));
            // the player's own on the market that this device hasn't got
            let cloud = cloud_made(focus, lib).len();
            if cloud > 0 {
                v.push(button(format!("My creations on the market ({cloud})"), Act::OpenLibrary));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::Back));
            ("Load a code".into(), v)
        }
        Screen::Library => {
            let mut v = vec![];
            if let Some(j) = focus.jam.as_ref().filter(|_| !settings.young) {
                v.push(note(format!("This week's jam is \u{201c}{}\u{201d}. Make something for it, share it to Everyone and enter it from Share.", j.theme)));
            }
            let shelf = pages(focus, info).map(|(list, n)| list[n]).unwrap_or("Everything");
            let mut list: Vec<&crate::creations::Creation> = lib
                .list
                .values()
                .filter(|c| match shelf {
                    "In this world" => lib.running.contains(&c.id),
                    "My Creations" => c.origin == Origin::Mine,
                    "From friends" => matches!(c.origin, Origin::Friend(_) | Origin::Code(_)),
                    "Made by Potluck" => c.origin == Origin::Base,
                    _ => true,
                })
                .collect();
            // mine first, then friends', then Potluck's, what's here before the rest
            let rank = |c: &crate::creations::Creation| match c.origin {
                Origin::Mine => 0,
                Origin::Base => 2,
                _ => 1,
            };
            list.sort_by_key(|c| (rank(c), !lib.running.contains(&c.id), c.manifest.name.to_lowercase()));
            for c in &list {
                v.push(Item { label: c.manifest.name.clone(), kind: Kind::Card(Act::Inside(c.id.clone())) });
            }
            // the player's own on the market that this device hasn't got yet
            let cloud = if matches!(shelf, "Everything" | "My Creations") { cloud_made(focus, lib) } else { vec![] };
            for m in &cloud {
                let state = if focus.market_offline { "needs internet" } else { "on the market" };
                v.push(Item { label: format!("{}  ·  {state}", m.name), kind: Kind::Card(Act::OpenMyMade(m.code.clone())) });
            }
            if list.is_empty() && cloud.is_empty() {
                v.push(note(match shelf {
                    "In this world" => "Nothing from here runs in this world yet. Choose one on another shelf and bring it in.",
                    "My Creations" => "Nothing yet. Start with New game, or look inside any creation and Remix it.",
                    "From friends" => "Nothing yet. Browse Friends' creations to add what your friends made, or load a code from Enter a code.",
                    _ => "Nothing here yet.",
                }));
            }
            if matches!(shelf, "Everything" | "My Creations") {
                v.push(button("New game", Act::OpenNewGame));
                v.push(button("Make with an AI helper", Act::OpenHelper));
            }
            if matches!(shelf, "Everything" | "From friends") {
                v.push(button("Friends' creations", Act::OpenFriendsMade));
            }
            ("Workshop".into(), v)
        }
        Screen::Backpack => {
            use crate::items::{HOTBAR, POCKETS};
            // the backpack's rows, then the hotbar, as they're drawn, less what's laid in the grid
            let shown = focus.shown();
            let order = (HOTBAR..POCKETS).chain(0..HOTBAR);
            // in survival the equipment is always beside the crafting grid
            let gear = settings.survival && focus.craft_size == 2;
            let size = focus.craft_size as usize;
            let mut v: Vec<Item> = vec![];
            let matches = if size > 0 { focus.grid_matches() } else { vec![] };
            if gear {
                for (i, t) in focus.worn.iter().enumerate() {
                    let label = if *t == 0 { String::new() } else { crate::items::name(*t).to_string() };
                    v.push(Item { label, kind: Kind::Gear(i) });
                }
            }
            if size > 0 {
                for k in 0..size * size {
                    let (t, n) = focus.cells[focus.cell_of(k)];
                    let label = if n == 0 { String::new() } else { format!("{} \u{00d7}{}", crate::items::name(t), n) };
                    v.push(Item { label, kind: Kind::Cell(k) });
                }
                let label = match matches.get(focus.grid_pick % matches.len().max(1)) {
                    Some(m) => format!("{} \u{00d7}{}", m.row.give, m.row.n),
                    None => String::new(),
                };
                v.push(Item { label, kind: Kind::Result });
            }
            v.extend(order.map(|i| {
                let s = shown.0[i];
                let label = if s.empty() { String::new() } else { format!("{} \u{00d7}{}", crate::items::name(s.thing), s.count) };
                Item { label, kind: Kind::Slot(i) }
            }));
            if matches.len() > 1 {
                v.push(button("Other recipe", Act::ResultNext));
            }
            if size > 0 && focus.cells.iter().any(|c| c.1 > 0) {
                v.push(button("Clear the grid", Act::ClearGrid));
            }
            // armor: what's on (take it off) and what's carried (put it on)
            if info_survival(settings) {
                for (i, t) in focus.worn.iter().enumerate() {
                    if *t != 0 {
                        v.push(button(format!("Take off {}", crate::items::name(*t).to_lowercase()), Act::TakeOff(crate::script::WEAR_SLOTS[i].to_string())));
                    }
                }
                let mut seen: Vec<String> = vec![];
                for sl in shown.0.iter().filter(|s| !s.empty()) {
                    let n = crate::items::name(sl.thing).to_string();
                    if is_armor_name(&n) && !seen.contains(&n) {
                        v.push(button(format!("Put on {}", n.to_lowercase()), Act::PutOn(n.clone())));
                        seen.push(n);
                    }
                }
            }
            v.push(button("Tidy the backpack", Act::Tidy));
            v.push(button("Item guide", Act::OpenGuide));
            v.push(button("Find in chests", Act::OpenFind));
            v.push(field("Search", "pack_search", focus.fields.get("pack_search").cloned().unwrap_or_default()));
            (if size == 3 { "Workbench".into() } else { "Backpack".into() }, v)
        }
        Screen::Chest => {
            use crate::items::{HOTBAR, POCKETS};
            let Some(p) = &focus.panel else { return (String::new(), vec![button("Close", Act::Answer(None))]) };
            let mut v: Vec<Item> = (0..p.slots as usize)
                .map(|i| {
                    let label = match p.things.get(i) {
                        Some((name, n)) => format!("{name} \u{00d7}{n}"),
                        None => String::new(),
                    };
                    Item { label, kind: Kind::Stash(i) }
                })
                .collect();
            v.extend((HOTBAR..POCKETS).chain(0..HOTBAR).map(|i| {
                let s = focus.pockets.0[i];
                let label = if s.empty() { String::new() } else { format!("{} \u{00d7}{}", crate::items::name(s.thing), s.count) };
                Item { label, kind: Kind::Slot(i) }
            }));
            v.push(field("Search", "pack_search", focus.fields.get("pack_search").cloned().unwrap_or_default()));
            v.push(button("Close", Act::Answer(None)));
            (p.title.clone(), v)
        }
        Screen::Find => {
            let Some(p) = &focus.panel else { return ("Find".into(), vec![note("Looking in the containers near you..."), button("Back", Act::Answer(None))]) };
            let typed = focus.fields.get("find").cloned().unwrap_or_default();
            let want = typed.trim().to_lowercase();
            let hit = |name: &str| want.is_empty() || name.to_lowercase().contains(&want);
            let mut v = vec![field("Search", "find", typed)];
            if !p.text.is_empty() {
                v.push(note(p.text.clone()));
            }
            let found: Vec<Item> = p
                .things
                .iter()
                .enumerate()
                .filter(|(_, (name, _))| hit(name))
                .map(|(i, (name, n))| {
                    let at = p.places.get(i).filter(|a| !a.is_empty()).map(|a| format!("   \u{b7}   {a}")).unwrap_or_default();
                    button(format!("{name} \u{00d7}{n}{at}"), Act::FoundTake(i))
                })
                .collect();
            if found.is_empty() {
                v.push(note(if p.things.is_empty() { "No chests, crates or barrels with anything in them are near you." } else { "Nothing like that in the containers near you." }));
            }
            v.extend(found);
            for (j, name) in p.choices.iter().enumerate().filter(|(_, n)| hit(n)) {
                v.push(button(format!("Put away your {name}"), Act::FoundPut(j)));
            }
            v.push(button("Put away everything that has a home", Act::FoundAll));
            v.push(button("Back", Act::Answer(None)));
            (p.title.clone(), v)
        }
        Screen::Guide => {
            let typed = focus.fields.get("guide").cloned().unwrap_or_default();
            let mut v: Vec<Item> = guide_things(&typed).into_iter().map(|t| Item { label: crate::items::name(t).to_string(), kind: Kind::Tile(t) }).collect();
            // what makes or uses the thing: a + for each a table can make
            let all = guide_recipes(focus);
            let first = focus.guide_page * GUIDE_RECIPES;
            if focus.near_table && settings.survival {
                for f in all.iter().skip(first).take(GUIDE_RECIPES).filter(|f| f.station == crate::recipes::TABLE) {
                    v.push(Item { label: format!("Make {}", f.row.give), kind: Kind::Chip(Act::UseRecipe(f.creation.clone(), f.station.clone(), f.index)) });
                }
            }
            if all.len() > GUIDE_RECIPES {
                v.push(button("More recipes", Act::GuideMore));
            }
            // last, so down from the squares reaches it
            v.push(field("Search", "guide", typed));
            ("Item guide".into(), v)
        }
        Screen::Blocks => {
            let page = pages(focus, info).map(|(list, n)| list[n]).unwrap_or("Building");
            // a search looks through every page at once
            let typed = focus.fields.get("blocks_search").cloned().unwrap_or_default();
            let things = if typed.trim().is_empty() { thing_shelf(page) } else { guide_things(&typed) };
            let mut v: Vec<Item> = things.into_iter().map(|t| Item { label: crate::items::name(t).to_string(), kind: Kind::Tile(t) }).collect();
            v.push(button("Item guide", Act::OpenGuide));
            // last, so down from the squares reaches it
            v.push(field("Search", "blocks_search", typed));
            if v.len() == 2 && focus.fields.get("blocks_search").is_none_or(|t| t.trim().is_empty()) {
                v.insert(0, note("No creation here makes blocks or items of its own yet. Brickworks does: bring it in from Creations, or remix it to draw your own."));
            }
            ("Blocks".into(), v)
        }
        Screen::Keys if focus.keys_pad => {
            let mut v = vec![];
            if let Some(id) = &focus.rebinding_pad {
                let name = crate::keymap::action(id).map(|a| a.name).unwrap_or("");
                v.push(Item { label: format!("Press a pad button for {name}"), kind: Kind::Big });
                v.push(note("Whatever else was on it takes this one's button. Menu leaves it as it was."));
                return ("Pad buttons".into(), v);
            }
            v.push(note("Choose a control to give it another pad button. Changes are saved as you make them."));
            for (id, _) in crate::keymap::PAD_ACTIONS {
                let name = crate::keymap::action(id).map(|a| a.name).unwrap_or(id);
                let on = crate::keymap::pad_name(&settings.pad_keys, id);
                v.push(button(format!("{}   {}", name, if on.is_empty() { "none" } else { &on }), Act::RebindPad(id.to_string())));
            }
            if !settings.pad_keys.is_empty() {
                v.push(button("Put them all back", Act::ResetPad));
            }
            v.push(button("Ride and game buttons", Act::OpenControls));
            v.push(button("Keys and mouse", Act::KeysDevice));
            v.push(button("Back", Act::OpenSettings));
            ("Pad buttons".into(), v)
        }
        Screen::Keys => {
            let mut v = vec![];
            if let Some(id) = &focus.rebinding_key {
                let name = crate::keymap::action(id).map(|a| a.name).unwrap_or("");
                v.push(Item { label: format!("Press a key or a mouse button for {name}"), kind: Kind::Big });
                v.push(note("Whatever else was on it takes this one's key. Esc leaves it as it was."));
                return ("Keys and mouse".into(), v);
            }
            v.push(note("Choose a control to give it another key or mouse button. Changes are saved as you make them."));
            for a in crate::keymap::ACTIONS {
                let on = crate::keymap::names(&settings.keys, a.id).join(" / ");
                v.push(button(format!("{}   {}", a.name, on), Act::RebindKey(a.id.to_string())));
            }
            if !settings.keys.is_empty() {
                v.push(button("Put them all back", Act::ResetKeys));
            }
            v.push(button("Ride and game buttons", Act::OpenControls));
            v.push(button("Pad buttons", Act::KeysDevice));
            v.push(button("Back", Act::OpenSettings));
            ("Keys and mouse".into(), v)
        }
        Screen::Controls => {
            let mut v = vec![];
            if let Some((cid, aid)) = &focus.rebinding {
                let name = lib.list.get(cid).and_then(|c| c.manifest.actions.get(aid)).map(|a| a.name.clone()).unwrap_or_default();
                v.push(Item { label: format!("Press a button or a key for {name}"), kind: Kind::Big });
                v.push(note("A pad button moves it on the pad, a key on the keyboard. B or Esc leaves it as it was."));
                return ("Ride and game buttons".into(), v);
            }
            v.push(note("Some creatures and games add buttons of their own while you ride or play them, like a burner or a gallop. Choose one to move it to another pad button or key."));
            // what's in this world first, then the rest
            let mut list: Vec<&crate::creations::Creation> = lib.list.values().filter(|c| !c.manifest.actions.is_empty()).collect();
            list.sort_by_key(|c| (!lib.running.contains(&c.id), c.manifest.name.clone()));
            for c in &list {
                for (aid, a) in &c.manifest.actions {
                    let (pad, key) = settings.binding(&c.id, aid, a);
                    let on: Vec<String> = [crate::input::button_name(&pad), key].into_iter().filter(|b| !b.is_empty()).collect();
                    v.push(button(format!("{}: {}   {}", c.manifest.name, a.name, on.join(" / ")), Act::Rebind(c.id.clone(), aid.clone())));
                }
            }
            if list.is_empty() {
                v.push(note("None of your creations have buttons of their own yet."));
            }
            if !settings.bindings.is_empty() {
                v.push(button("Put them all back", Act::ResetControls));
            }
            v.push(button("Back", Act::OpenKeys));
            ("Ride and game buttons".into(), v)
        }
        // a game's own screen: its buttons, which `hud::draw` puts where the game did
        Screen::Own => (String::new(), focus.own.iter().flat_map(|o| o.buttons()).map(|(l, id)| button(l, Act::HudPress(id))).collect()),
        Screen::Panel => {
            let Some(p) = &focus.panel else { return (String::new(), vec![button("Close", Act::Answer(None))]) };
            // always says whose question it is
            let from = lib.list.get(&p.creation).map(|c| format!("From {} by {}", c.manifest.name, c.manifest.by)).unwrap_or_else(|| "From a creation in this world".into());
            let mut v = vec![note(from)];
            if !p.text.is_empty() {
                v.push(note(p.text.clone()));
            }
            for (i, c) in p.choices.iter().enumerate() {
                v.push(button(c.clone(), Act::Answer(Some(i as u32))));
            }
            v.push(button("Close", Act::Answer(None)));
            (p.title.clone(), v)
        }
        Screen::ShareWorld => {
            let mut v = vec![];
            let who = |w: &str| match w {
                "code" => "Anyone with the code",
                "party" => "Your party",
                _ => "Your friends",
            };
            if !settings.share_worlds {
                v.push(note("A parent turned off sharing worlds. It's under Settings, Family."));
            } else if info.joined {
                v.push(note("This is a friend's world: only its host can share it."));
            } else {
                match &focus.shared {
                    None => {
                        v.push(note("Friends anywhere join with a code, and play straight from your computer: LinuxGroove only introduces you."));
                        if settings.young {
                            v.push(note("Who can join: your friends."));
                        } else {
                            v.push(Item { label: "Who can join".into(), kind: Kind::Choice { act: Act::WorldWho, value: who(&settings.world_who).into(), colour: None } });
                        }
                        v.push(button("Share it", Act::ShareWorld));
                        v.push(button("Play", Act::Resume));
                    }
                    Some(w) => {
                        // the QR code first, so the sheet puts it beside what it's for
                        if !w.url.is_empty() {
                            v.push(Item { label: w.url.clone(), kind: Kind::Qr });
                            v.push(note("Point a phone at this to see the code and how to join, to pass on to a friend."));
                        }
                        v.push(Item { label: pretty_world_code(&w.code), kind: Kind::Big });
                        v.push(note("Friends type it under Join a world."));
                        v.push(button("Play", Act::Resume));
                        if settings.young {
                            v.push(note("Who can join: your friends."));
                        } else {
                            v.push(Item { label: "Who can join".into(), kind: Kind::Choice { act: Act::WorldWho, value: who(&w.who).into(), colour: None } });
                        }
                        v.push(button("Invite a friend", Act::OpenInvite));
                        for (name, relayed) in &w.players {
                            v.push(note(format!("{name}  ·  {}", if *relayed { "through LinuxGroove" } else { "direct" })));
                        }
                        v.push(button("New code", Act::NewWorldCode));
                        v.push(note("The old code stops working, and anyone here stays."));
                        v.push(button("Stop sharing", Act::StopSharing));
                    }
                }
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            // Play takes Back's place (Esc and B still go back to the pause menu)
            if !v.iter().any(|i| i.label == "Play") {
                v.push(button("Back", Act::Back));
            }
            ("Share this world".into(), v)
        }
        Screen::Invite => {
            let mut v = vec![];
            match &focus.friends {
                None => v.push(note("Asking the market...")),
                Some(f) if f.friends.is_empty() => v.push(note("Your friends show here. Add them under Social first.")),
                Some(f) => {
                    v.push(note("They'll see it at the top of Join a world."));
                    for p in &f.friends {
                        v.push(button(p.name.clone(), Act::InviteFriend(p.handle.clone())));
                    }
                }
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenShareWorld));
            ("Invite a friend".into(), v)
        }
        Screen::Friends => {
            let mut v = vec![];
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            if SOCIAL_PAGES[focus.social.min(SOCIAL_PAGES.len() - 1)] == "Party" {
                v.extend(crate::party::page(focus, settings, info));
                v.push(button("Back", Act::Back));
                return ("Social".into(), v);
            }
            let Some(f) = &focus.friends else {
                if focus.status.is_empty() {
                    v.push(note("Asking the market..."));
                }
                v.push(button("Back", Act::Back));
                return ("Social".into(), v);
            };
            match SOCIAL_PAGES[focus.social.min(SOCIAL_PAGES.len() - 1)] {
                "Friends" => {
                    if !f.asking.is_empty() {
                        v.push(note(if f.asking.len() == 1 { "Someone wants to be friends: see Requests.".to_string() } else { format!("{} people want to be friends: see Requests.", f.asking.len()) }));
                    }
                    if f.friends.is_empty() {
                        v.push(note("No friends here yet. Add one by their username or their friend code."));
                    }
                    // whoever's playing comes first
                    let open = |p: &crate::share::Friend| focus.open_worlds.iter().find(|w| w.handle == p.handle);
                    let mut list: Vec<&crate::share::Friend> = f.friends.iter().collect();
                    let live = |p: &crate::share::Friend| focus.live.friend(&p.handle);
                    list.sort_by_key(|p| (open(p).is_none() && live(p).is_none_or(|l| l.playing.is_none()), live(p).is_none_or(|l| !l.on)));
                    for p in list {
                        v.push(go(p.name.clone(), Act::OpenFriend(p.handle.clone()), live(p).map(crate::party::doing).filter(|d| !d.is_empty()).or(open(p).map(|w| format!("in {}", w.name))).unwrap_or_default()));
                    }
                    if !f.friends.is_empty() {
                        v.push(button("What your friends made", Act::OpenFriendsMade));
                    }
                }
                "Requests" => {
                    let more = f.asking.iter().filter(|a| a.more).count();
                    for a in f.asking.iter().filter(|a| !a.more || focus.more_asking) {
                        v.push(note(format!("{} wants to be friends", a.name)));
                        v.push(Item { label: "Accept".into(), kind: Kind::Chip(Act::AnswerFriend(a.id, true)) });
                        v.push(Item { label: "Decline".into(), kind: Kind::Chip(Act::AnswerFriend(a.id, false)) });
                    }
                    if more > 0 && !focus.more_asking {
                        v.push(button(format!("More requests: {more}"), Act::MoreAsking));
                        v.push(button("No to all of those", Act::NoToMore));
                    }
                    if f.asking.is_empty() {
                        v.push(note("Nobody's waiting for an answer."));
                    }
                    for p in &f.asked {
                        v.push(note(format!("Waiting for {} to say yes", p.name)));
                    }
                }
                "Add friend" => {
                    let typed = focus.fields.get("friendcode").cloned().unwrap_or_default();
                    v.push(Item { label: if settings.young { "A friend's code" } else { "Their username or friend code" }.into(), kind: Kind::Field { key: "friendcode".into(), value: typed.clone() } });
                    v.push(button("Send a friend request", Act::AddFriend(typed)));
                    v.push(Item { label: pretty_code(&f.code), kind: Kind::Big });
                    v.push(note(if settings.young {
                        "Your friend code. Give it to friends you know, in person. A parent says OK."
                    } else {
                        "Your friend code. Friends can type it, or your username, and you're friends once you say yes."
                    }));
                    v.push(button("New friend code", Act::NewFriendCode));
                }
                "Following" => {
                    match &focus.makers {
                        None => v.push(note("Asking the market...")),
                        Some(l) if l.is_empty() => v.push(note("You don't follow anyone yet. Follow a maker from the page of something they made, and what they make next shows up in Play.")),
                        Some(l) => {
                            for m in l {
                                let new = if m.newest.is_empty() { String::new() } else { format!("{}, {}", m.newest, crate::worlds::ago(m.newest_at.max(0) as u64)) };
                                v.push(go(m.name.clone(), Act::OpenFollowing(m.handle.clone()), new));
                            }
                        }
                    }
                    if focus.followers > 0 && !settings.young {
                        v.push(note(if focus.followers == 1 { "1 player follows you. Only you see this.".to_string() } else { format!("{} players follow you. Only you see this.", focus.followers) }));
                    }
                }
                _ => {
                    v.extend(crate::party::privacy_page(focus, settings));
                    for p in &f.blocked {
                        v.push(button(format!("Unblock {}", p.name), Act::Unblock(p.handle.clone())));
                    }
                    if f.blocked.is_empty() {
                        v.push(note("You haven't blocked anyone. You can from a friend's page."));
                    }
                }
            }
            v.push(button("Back", Act::Back));
            ("Social".into(), v)
        }
        Screen::FriendsMade => {
            let mut v = vec![];
            match &focus.friends_made {
                None => v.push(note(if focus.status.is_empty() { "Asking the market...".to_string() } else { focus.status.clone() })),
                Some(all) if all.is_empty() => {
                    v.push(note("Nothing yet. What your friends share shows up here, so you can add it without leaving the game."));
                    v.push(button("Friends", Act::OpenFriends));
                }
                Some(all) => {
                    let makers = made_makers(all);
                    let who = focus.made_who.min(makers.len());
                    let value = if who == 0 { "All my friends".to_string() } else { makers[who - 1].1.clone() };
                    v.push(Item { label: "From".into(), kind: Kind::Choice { act: Act::MadeWho(1), value, colour: None } });
                    let shown = made_shown(focus);
                    let at = focus.made_at.min(shown.len().saturating_sub(1) / MADE_PER_SCREEN * MADE_PER_SCREEN);
                    for m in shown.iter().skip(at).take(MADE_PER_SCREEN) {
                        v.push(button(format!("{}  ·  by {}  ·  version {}", m.name, m.by, m.version), Act::OpenFriendMade(m.code.clone())));
                    }
                    if shown.is_empty() {
                        v.push(note(if focus.made_more { "None of these yet in what's here." } else { "Nothing of this kind from your friends yet." }));
                    }
                    let (newer, older) = (at > 0, at + MADE_PER_SCREEN < shown.len());
                    if newer {
                        v.push(Item { label: "Newer".into(), kind: Kind::Chip(Act::MadePage(-1)) });
                    }
                    if older {
                        v.push(Item { label: "Older".into(), kind: Kind::Chip(Act::MadePage(1)) });
                    } else if focus.made_more {
                        v.push(Item { label: "Look further back".into(), kind: Kind::Chip(Act::MadeMore) });
                    }
                }
            }
            if !focus.status.is_empty() && focus.friends_made.is_some() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("See the whole market on the web", Act::Market("/".into(), "Make and collect".into())));
            v.push(button("Back", Act::Back));
            ("Friends' creations".into(), v)
        }
        Screen::FriendMade(code) => {
            let Some(m) = focus.friends_made.as_ref().and_then(|l| l.iter().find(|m| m.code == *code)) else {
                return ("Gone".into(), vec![button("Back", Act::OpenFriendsMade)]);
            };
            let mut v = vec![note(format!("{} by {}", kind_name(&m.kind), m.by))];
            if !m.about.is_empty() {
                v.push(note(m.about.clone()));
            }
            v.push(note(format!("Version {}  ·  {} {}", m.version, m.remixes, if m.remixes == 1 { "remix" } else { "remixes" })));
            let had = lib.list.values().find(|c| c.code.as_deref() == Some(m.code.as_str()));
            match had {
                Some(c) => {
                    v.push(button("Look inside", Act::Inside(c.id.clone())));
                    if info.in_world && !c.manifest.on_screen_only() && !lib.running.contains(&c.id) {
                        v.push(button("Bring into this world", Act::Run(c.id.clone())));
                    }
                    v.push(note("It's in your creations."));
                }
                None => {
                    v.push(button("Add to my creations", Act::AddMade(m.code.clone())));
                    if info.in_world {
                        v.push(button("Add and bring into this world", Act::LoadCode(m.code.clone())));
                    }
                }
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenFriendsMade));
            (m.name.clone(), v)
        }
        Screen::Unpublish(id) => {
            let Some(c) = lib.list.get(id) else { return ("Gone".into(), vec![button("Back", Act::Back)]) };
            let mark = lib.marks.get(id);
            let mut asks = vec![note(format!(
                "{} stays on this computer. Take it off the market and nobody new can find it. What already uses it keeps working, and anyone with its code can still load it.",
                c.manifest.name
            ))];
            let mut choices = vec![];
            match (&focus.uses, mark) {
                (Some((code, worlds, remixes)), Some(m)) if *code == m.code => {
                    if worlds + remixes > 0 {
                        asks.push(note(format!(
                            "{} {} and {} {} by other players use it. They keep loading the versions they use.",
                            worlds, if *worlds == 1 { "world or game" } else { "worlds and games" }, remixes, if *remixes == 1 { "remix" } else { "remixes" }
                        )));
                    } else {
                        asks.push(note("Nobody else's worlds or remixes use it."));
                    }
                    if m.everyone {
                        choices.push(button("Only share it by code", Act::UnpublishDo(id.clone(), "code".into())));
                    }
                    choices.push(button("Take it off the market", Act::UnpublishDo(id.clone(), "withdraw".into())));
                }
                _ if focus.market_offline => asks.push(note("Needs internet. Nothing changes until you're online.")),
                _ => asks.push(note("Asking the market what uses it...")),
            }
            dialog("Take it off the market", asks, button("Back", Act::Inside(id.clone())), choices, &focus.status)
        }
        Screen::TestDraft(id) => {
            let mut v = vec![];
            match lib.drafts.get(id) {
                Some(d) => {
                    v.push(Item { label: pretty_code(&d.code), kind: Kind::Big });
                    v.push(note(format!("Friends type it in Enter a code. {}", draft_left(focus, d, now_unix()))));
                    v.push(button("Send them the version I have now", Act::DraftOut(id.clone())));
                    v.push(button("End the draft", Act::DraftEnd(id.clone())));
                }
                None => {
                    v.push(note("Your friends get to try it before anyone else. A draft has a code of its own that only they can load, for a week, and it's never listed."));
                    v.push(button("Make a draft", Act::DraftOut(id.clone())));
                }
            }
            v.push(note(focus.status.clone()));
            v.push(button("Back", Act::Share(id.clone())));
            ("Test with friends".into(), v)
        }
        Screen::Undo(id) => (
            "On the market".into(),
            vec![
                button("Go back a version", Act::OpenGoBack(id.clone())),
                note("The one before goes out again, when the newest is broken."),
                button("Take it off the market", Act::OpenUnpublish(id.clone())),
                note("Nobody new finds it. What uses it keeps working."),
                button("Back", Act::Share(id.clone())),
            ],
        ),
        Screen::GoBack(id) => {
            let Some(c) = lib.list.get(id) else { return ("Gone".into(), vec![button("Back", Act::Back)]) };
            let asks = vec![
                note(format!("If the newest version of {} is broken, this puts the one before it back out as a new version. Players get it the next time they play.", c.manifest.name)),
                note("Your copy on this computer doesn't change, so you can fix it and share again."),
            ];
            let choices = if focus.market_offline { vec![] } else { vec![button("Go back a version", Act::GoBackDo(id.clone()))] };
            dialog("Go back a version?", asks, button("Not now", Act::OpenUndo(id.clone())), choices, if focus.market_offline { "Needs internet." } else { &focus.status })
        }
        Screen::MyMade(code) => {
            let Some(m) = focus.my_made.as_ref().and_then(|l| l.iter().find(|m| m.code == *code)) else {
                return ("Gone".into(), vec![button("Back", Act::OpenLibrary)]);
            };
            let mut v = vec![note(format!("{} of yours, on the market", kind_name(&m.kind)))];
            if !m.about.is_empty() {
                v.push(note(m.about.clone()));
            }
            let who = match (m.visibility.as_str(), m.listing.as_str()) {
                (_, "withdrawn") => "Off the market, by code only.",
                ("draft", _) if m.expires <= now_unix() => "A draft that has run out.",
                ("draft", _) => "A draft your friends can test.",
                ("everyone", "listed") => "Shared to Everyone.",
                ("everyone", _) => "Shared to Everyone, waiting for a moderator.",
                _ => "Shared by code only.",
            };
            v.push(note(format!("Version {}  ·  {}", m.version, who)));
            if m.state == "held" {
                v.push(note("A moderator is looking at this version. You can still get it and change it."));
            }
            let had = lib.list.values().find(|c| c.code.as_deref() == Some(m.code.as_str()));
            match had {
                Some(c) => {
                    v.push(button("Look inside", Act::Inside(c.id.clone())));
                    v.push(note("It's on this computer now."));
                }
                None if focus.market_offline => {
                    v.push(note("Needs internet to get it. Everything on this computer works as it always does."));
                    v.push(button("Try again", Act::GetMine(m.code.clone(), false)));
                }
                None => {
                    v.push(button("Get it", Act::GetMine(m.code.clone(), false)));
                    if info.in_world {
                        v.push(button("Get it and bring into this world", Act::GetMine(m.code.clone(), true)));
                    }
                }
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenLibrary));
            (m.name.clone(), v)
        }
        Screen::Friend(handle) => {
            let name = focus.friends.as_ref().and_then(|f| f.friends.iter().find(|p| p.handle == *handle)).map(|p| p.name.clone()).unwrap_or_else(|| handle.clone());
            let mut v = vec![note(format!("{name} (@{handle})"))];
            if let Some(w) = focus.open_worlds.iter().find(|w| w.handle == *handle).filter(|_| settings.join_worlds) {
                v.push(button(format!("Join {}", w.name), Act::JoinCode(w.code.clone())));
            }
            v.extend(crate::party::friend_items(focus, handle));
            v.push(button("Remove friend", Act::RemoveFriend(handle.clone())));
            v.push(button("Block", Act::BlockFriend(handle.clone())));
            v.push(note("Blocking ends the friendship. They can't send you a request or join your worlds."));
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenFriends));
            (name, v)
        }
        Screen::Following(handle) => {
            let m = focus.makers.iter().flatten().find(|m| m.handle == *handle);
            let mut v = vec![];
            if let Some(m) = m {
                v.push(note(match m.things {
                    0 => format!("@{handle} has nothing on the market just now."),
                    1 => format!("@{handle} has 1 thing on the market."),
                    n => format!("@{handle} has {n} things on the market."),
                }));
                if m.things > 0 {
                    v.push(go(m.newest.clone(), Act::GamePage(m.newest_key.clone()), "the newest"));
                    v.push(button("Games and worlds they made", Act::DiscoverMaker(false, handle.clone())));
                    v.push(button("Everything else they made", Act::DiscoverMaker(true, handle.clone())));
                }
            }
            v.push(button("Stop following", Act::Follow(handle.clone(), false)));
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::OpenFriends));
            (m.map(|m| m.name.clone()).unwrap_or_else(|| handle.clone()), v)
        }
        Screen::Seat => crate::arcade::seat_page(focus, settings),
        Screen::Offer(code) => crate::arcade::offer_page(focus, code),
        Screen::Numbers(code) => crate::numbers::page(focus, code),
        Screen::Film => crate::film::page(focus, settings, info),
        Screen::CommandLog | Screen::LogEntry(_) | Screen::LogUndo => crate::logpage::items(focus),
        Screen::Crew => crate::film::crew_page(focus, info),
        Screen::Get => crate::shop::page(focus, settings),
        Screen::Shooting => (String::new(), vec![]),
        Screen::PartyInvite => crate::party::invite_page(focus),
        Screen::PartyMember(h) => crate::party::member_page(focus, h),
        Screen::Trip => crate::party::trip_page(focus),
        Screen::Video => ("Video creator".into(), crate::video::page(focus, settings)),
        Screen::OwnName(address) => crate::video::own_name_page(address, settings),
        Screen::Helper => {
            let mut v = vec![note("An AI helper can write a creation with you: you say what you want, it writes the code, tries it here and shows you. Use any helper that speaks MCP, on this computer. It can't share anything unless you say yes.")];
            if settings.dev_bridge {
                v.push(Item { label: match &focus.helper { Some(h) => format!("{h} is connected"), None => "Waiting for a helper".into() }, kind: Kind::Big });
                let address = focus.bridge_address.clone().unwrap_or_else(|| "http://127.0.0.1:47130/mcp".into());
                if focus.helper.is_none() {
                    v.push(note("Copy the line for your helper and run it in a terminal, then start the helper."));
                    for (name, line) in HELPERS {
                        v.push(button(format!("Copy the line for {name}"), Act::CopyText(line.replace("{}", &address))));
                    }
                    v.push(button("Copy the address, for any other helper", Act::CopyText(address)));
                }
                v.push(note("Something to ask it first:"));
                for ask in ASKS {
                    v.push(button(format!("\u{201c}{ask}\u{201d}"), Act::CopyText(ask.to_string())));
                }
                v.push(button("Turn it off", Act::HelperOn(false)));
            } else {
                v.push(button("Turn it on", Act::HelperOn(true)));
                v.push(note(if settings.young { "A parent types their PIN to turn it on." } else { "Only programs on this computer can reach it, and only while it's on." }));
            }
            if !focus.status.is_empty() {
                v.push(note(focus.status.clone()));
            }
            v.push(button("Back", Act::Back));
            ("Make with an AI helper".into(), v)
        }
        Screen::Arrange => crate::arrange::page(focus, lib),
        Screen::NewGame => crate::shapes::list_page(),
        Screen::NameGame(id) => crate::shapes::name_page(focus, id, info.in_world),
        Screen::ParentOk(next) => {
            let pin = focus.fields.get("okpin").cloned().unwrap_or_default();
            dialog(
                "A parent's OK",
                vec![
                    note(match **next {
                        Act::HelperOn(_) => "An AI helper is another program on this computer that can write creations here. A parent types the PIN to turn it on.",
                        Act::Shop(_) => "Something to have in a game needs a parent's OK for a player under 13. It's free. A parent types the PIN here.",
                        _ => "New friends for a player under 13 need a parent's OK. A parent types the PIN here.",
                    }),
                    Item { label: "PIN".into(), kind: Kind::Field { key: "okpin".into(), value: pin.clone() } },
                ],
                button("Back", Act::Back),
                vec![button("OK", Act::ParentOk(pin))],
                &focus.status,
            )
        }
        Screen::Look => {
            let wearing = settings.look().key;
            let first = focus.first_look;
            let mut v = vec![note(if first { "Choose how everyone sees you in the world. You can change it any time in Settings." } else { "How everyone sees you in the world." })];
            // the four, and the one you made
            let own = settings.made.as_deref().and_then(crate::skins::by_key).filter(|l| l.name == crate::skins::OWN);
            for l in crate::skins::LOOKS.iter().chain(own.iter()) {
                let label = if l.key == wearing { format!("{}  \u{b7}  wearing", l.name) } else { l.name.to_string() };
                v.push(button(label, Act::Wear(l.key.to_string())));
            }
            v.push(button("Make your own", Act::OpenMaker));
            if !first {
                v.push(button("Back", Act::OpenSettings));
            }
            ((if first { "Choose your look" } else { "Your look" }).into(), v)
        }
        Screen::Maker => {
            use crate::skins::{FIELDS, MAKER_PAGES, SLOTS};
            let page = focus.maker_page.min(MAKER_PAGES.len() - 1);
            let made = focus.maker;
            if let Some(draft) = focus.painting_piece() {
                let [h, sa, va] = focus.brush;
                let rgb = crate::skins::hsv_to_rgb(h, sa, va);
                let worn = settings.pieces.contains(&draft.id());
                if focus.shaping {
                    let n = focus.box_sel.min(draft.boxes.len() - 1);
                    let b = &draft.boxes[n];
                    let row = |label: &str, act: Act, value: String| Item { label: label.into(), kind: Kind::Choice { act, value, colour: None } };
                    let v = vec![
                        note("Each box is one block of the piece. Add one for a bill or a brim, then move it and make it longer or shorter. Left and right change a row."),
                        row("Box", Act::BoxNext(1), format!("{} of {}", n + 1, draft.boxes.len())),
                        button("Add a box", Act::BoxAdd),
                        button("Fill this box with the color", Act::BoxFill),
                        button("Take this box away", Act::BoxRemove),
                        row("Move sideways", Act::BoxMove(0, 1), format!("{}", b.min[0])),
                        row("Move up", Act::BoxMove(1, 1), format!("{}", b.min[1])),
                        row("Move back", Act::BoxMove(2, 1), format!("{}", b.min[2])),
                        row("Width", Act::BoxSize(0, 1), format!("{}", b.size[0])),
                        row("Height", Act::BoxSize(1, 1), format!("{}", b.size[1])),
                        row("Depth", Act::BoxSize(2, 1), format!("{}", b.size[2])),
                        button("Back to painting", Act::Shape),
                    ];
                    return ("Shape the piece".into(), v);
                }
                let v = vec![
                    note(format!("Aim at the {} and click to paint (right click rubs out). On a pad: right stick to aim, RT paints, LT rubs out, X turns.", draft.slot.label().to_lowercase())),
                    Item { label: "Name".into(), kind: Kind::Field { key: "piece_name".into(), value: focus.fields.get("piece_name").cloned().unwrap_or_else(|| draft.name.clone()) } },
                    Item { label: "Color".into(), kind: Kind::Choice { act: Act::PickBrush, value: format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]), colour: Some(rgb.map(|b| b as f32 / 255.0)) } },
                    Item { label: "Piece colors".into(), kind: Kind::Choice { act: Act::BrushNext, value: "Next one".into(), colour: None } },
                    button("Shape the piece", Act::Shape),
                    Item { label: "Paint".into(), kind: Kind::Choice { act: Act::PaintLayer, value: if focus.over { "On a layer over" } else { "On the piece" }.into(), colour: None } },
                    Item { label: "Tool".into(), kind: Kind::Choice { act: Act::PaintTool, value: if focus.erase { "Rub out" } else { "Paint" }.into(), colour: None } },
                    button("Save", Act::SavePiece),
                    button(if worn { "Take it off" } else { "Wear it" }, Act::WearPiece),
                    button("Done", Act::PaintDone),
                ];
                return ("Make a piece".into(), v);
            }
            let mut v: Vec<Item> = if MAKER_PAGES[page] == "My pieces" {
                let mut v = vec![];
                if focus.drafts.is_empty() {
                    v.push(note("Pieces you paint are kept here."));
                }
                for (i, (id, d)) in focus.drafts.iter().enumerate().take(3) {
                    let on = if settings.pieces.contains(id) { "  \u{b7}  wearing" } else { "" };
                    v.push(button(format!("{} ({}){on}", d.name, d.slot.label().to_lowercase()), Act::EditPiece(i as u8)));
                    v.push(button(format!("Share {}", d.name), Act::ShareDraft(i as u8)));
                }
                if focus.drafts.len() > 3 {
                    v.push(note("The three newest are shown."));
                }
                v
            } else if MAKER_PAGES[page] == "Library" {
                let slot = if focus.lib_slot == 0 { "Any place".to_string() } else { crate::pieces::SLOTS[(focus.lib_slot - 1) % crate::pieces::SLOTS.len()].label().to_string() };
                let mut v = vec![Item { label: "Look in".into(), kind: Kind::Choice { act: Act::LibrarySlot(1), value: slot, colour: None } }, button("Look again", Act::LibraryFetch)];
                if focus.library.is_empty() {
                    v.push(note("Pieces players share show here."));
                }
                for (i, p) in focus.library.iter().enumerate().take(3) {
                    let on = if settings.pieces.contains(&p.id) { "  \u{b7}  wearing" } else { "" };
                    v.push(button(format!("{} by {} ({}){on}", p.name, if p.by.is_empty() { "you" } else { &p.by }, p.stars), Act::WearLibrary(i as u8)));
                }
                if focus.library.len() > 3 {
                    v.push(note("The first three are shown."));
                }
                if focus.lib_pick.is_some() {
                    v.push(button("Star the last one", Act::StarLibrary));
                    v.push(button("Report the last one", Act::ReportLibrary));
                }
                v
            } else if MAKER_PAGES[page] == "Look code" {
                let typed = focus.fields.get("lookcode").cloned().unwrap_or_else(|| made.code());
                vec![
                    note("The code for the look in the mirror, without its pieces. Give it to a friend, or type theirs."),
                    Item { label: "Look code".into(), kind: Kind::Field { key: "lookcode".into(), value: typed.clone() } },
                    button("Use this code", Act::UseLookCode(typed)),
                ]
            } else if MAKER_PAGES[page] == "Pieces" {
                let mut v = vec![note("What you wear in each place. Pieces players make will join these.")];
                for slot in SLOTS.iter().filter(|s| s.field.is_some()) {
                    let n = slot.field.unwrap_or(0);
                    v.push(Item { label: slot.label.into(), kind: Kind::Choice { act: Act::Make(n as u8, 1), value: made.choice_name(n).into(), colour: None } });
                }
                let slot = crate::pieces::SLOTS[focus.new_slot % crate::pieces::SLOTS.len()];
                v.push(Item { label: "Make a piece for".into(), kind: Kind::Choice { act: Act::PieceSlot(1), value: slot.label().into(), colour: None } });
                v.push(button("Start painting", Act::NewPiece));
                v
            } else {
                FIELDS
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.page == page)
                    .map(|(n, f)| {
                        let i = made.get(n);
                        let colour = if made.is_custom(n) { Some(made.colour(n)) } else { f.options.colour(i) };
                        Item { label: made.label(n).into(), kind: Kind::Choice { act: Act::Make(n as u8, 1), value: made.choice_name(n).into(), colour } }
                    })
                    .collect()
            };
            if MAKER_PAGES[page] == "Body and face" {
                // each touch of the face on its own
                let at = v.iter().position(|i| i.label == "Eyes").map_or(v.len(), |p| p + 1);
                for (b, name) in crate::skins::FACE_ROWS.iter().enumerate().rev() {
                    let on = if made.face_on(b) { "On" } else { "Off" };
                    v.insert(at, Item { label: (*name).into(), kind: Kind::Choice { act: Act::Make((FIELDS.len() + b) as u8, 1), value: on.into(), colour: None } });
                }
            }
            if MAKER_PAGES[page] == "Clothes" {
                let allowed = crate::tagpass::choices(&settings.tag_pass);
                if !allowed.is_empty() {
                    let now = if allowed.contains(&settings.tag_choice) { crate::tagpass::choice_name(&settings.tag_choice) } else { "None".into() };
                    v.push(Item { label: "Tag on your back".into(), kind: Kind::Choice { act: Act::TagChoice(1), value: now, colour: None } });
                }
            }
            v.push(button("Wear this", Act::WearMade));
            v.push(button("Back", Act::OpenLook));
            ("Make your own".into(), v)
        }
        Screen::Settings => {
            let field_of = |key: &str, now: &str| focus.fields.get(key).cloned().unwrap_or_else(|| now.to_string());
            let mut v = match SETTINGS_PAGES[focus.settings_page.min(SETTINGS_PAGES.len() - 1)] {
                "You" => vec![
                    Item { label: "Your name".into(), kind: Kind::Field { key: "name".into(), value: field_of("name", &settings.name) } },
                    button(format!("Your look: {}", settings.look().name), Act::OpenLook),
                    Item { label: "Game mode".into(), kind: Kind::Choice { act: Act::CycleMode, value: crate::commands::mode_name(&settings).into(), colour: None } },
                    note("Survival has health and blocks that run out. Creative builds with everything. Spectator floats and watches."),
                    Item { label: "Games may change the screen".into(), kind: Kind::Toggle { key: "game_huds".into(), value: settings.game_huds } },
                    Item { label: "Health and hunger".into(), kind: Kind::Choice { act: Act::Vitals, value: crate::vitals::style_name(&settings.vitals).into(), colour: None } },
                    button("Your profile on the market", Act::Market("/me/profile".into(), "Your profile".into())),
                    button("Link a device", Act::OpenDevices),
                    button("About Potluck", Act::OpenAbout),
                ],
                "Controls" => vec![
                    if settings_pad {
                        Item { label: "Look sensitivity".into(), kind: Kind::Slider { key: "stick".into(), value: settings.stick_sensitivity as f64, min: 0.2, max: 3.0 } }
                    } else {
                        Item { label: "Look sensitivity".into(), kind: Kind::Slider { key: "mouse".into(), value: settings.mouse_sensitivity as f64, min: 0.2, max: 3.0 } }
                    },
                    Item { label: "Inverted Y-Axis".into(), kind: Kind::Toggle { key: "invert".into(), value: settings.invert_y } },
                    Item { label: "Toggle sprint (off: hold)".into(), kind: Kind::Toggle { key: "sprint_toggle".into(), value: !settings.sprint_hold } },
                    Item { label: "Main arm on the left".into(), kind: Kind::Toggle { key: "left_handed".into(), value: settings.left_handed } },
                    if crate::touch::on() && !settings_pad {
                        Item { label: "Buttons on the screen".into(), kind: Kind::Choice { act: Act::TouchGlass, value: cap(&settings.touch_glass), colour: None } }
                    } else {
                        button(if settings_pad { "Pad buttons" } else { "Keys and mouse" }, Act::OpenKeys)
                    },
                    Item { label: "Hearts shake when low".into(), kind: Kind::Toggle { key: "vitals_shake".into(), value: settings.vitals_shake } },
                    Item { label: "Red edges when hurt".into(), kind: Kind::Toggle { key: "hurt_flash".into(), value: settings.hurt_flash } },
                    Item { label: "Pushed back when hurt".into(), kind: Kind::Toggle { key: "knockback".into(), value: settings.knockback } },
                    Item { label: "Names over players and animals".into(), kind: Kind::Toggle { key: "name_tags".into(), value: settings.name_tags } },
                    Item { label: "Next goal at the top left".into(), kind: Kind::Toggle { key: "next_goal".into(), value: settings.next_goal } },
                ],
                "Picture and sound" => vec![
                    Item { label: "Lighting".into(), kind: Kind::Choice { act: Act::Lighting, value: cap(&settings.lighting), colour: None } },
                    if !settings.lighting_running.is_empty() && settings.lighting_running != settings.lighting {
                        note(format!("Now {}. {} starts the next time you open the game.", cap(&settings.lighting_running), cap(&settings.lighting)))
                    } else {
                        note(if crate::touch::on() { "Medium sees further, with longer shadows and fuller grass. Takes effect after a restart." } else { "Low for handhelds and laptops, High and Ultra for graphics cards. Takes effect after a restart." })
                    },
                    Item { label: "Field of view".into(), kind: Kind::Slider { key: "fov".into(), value: settings.fov as f64, min: 70.0, max: 110.0 } },
                    Item { label: "Full screen (F11)".into(), kind: Kind::Toggle { key: "fullscreen".into(), value: settings.fullscreen } },
                    Item { label: "Sound volume".into(), kind: Kind::Slider { key: "volume".into(), value: settings.volume as f64, min: 0.0, max: 1.0 } },
                    Item { label: "Music volume".into(), kind: Kind::Slider { key: "music".into(), value: settings.music as f64, min: 0.0, max: 1.0 } },
                    Item { label: "Subtitles for sounds".into(), kind: Kind::Toggle { key: "subtitles".into(), value: settings.subtitles } },
                    Item { label: "Reduce flashing".into(), kind: Kind::Toggle { key: "reduce_flashing".into(), value: settings.reduce_flashing } },
                    note("Fire and other moving blocks keep still."),
                    button("Save", Act::SaveSettings),
                ],
                "Online" => vec![
                    Item { label: "Game server".into(), kind: Kind::Field { key: "server".into(), value: field_of("server", &settings.server) } },
                    Item { label: "Market".into(), kind: Kind::Field { key: "market".into(), value: field_of("market", &settings.market) } },
                    toggle("Streamer mode", "streamer", settings.streamer),
                    note("Players show as numbers, chat is hidden and codes are covered."),
                    if settings.young {
                        note("Worlds shared from home always connect through LinuxGroove. A parent decides this, in Family.")
                    } else {
                        toggle("Hide my address (use LinuxGroove)", "through_relay", settings.through_relay)
                    },
                    if settings.young { note("World maps show you as a dot with no name.") } else { toggle("Name me on maps", "on_map", settings.on_map) },
                    if settings.young { button("Make with an AI helper", Act::OpenHelper) } else { toggle("Dev bridge for coding helpers on this computer", "bridge", settings.dev_bridge) },
                    Item { label: "Helpers publish without the game asking again".into(), kind: Kind::Toggle { key: "bridge_publish".into(), value: settings.dev_bridge_publish } },
                    note("The helper must ask you itself before every publish. Off: the game asks, and you answer here."),
                ],
                _ => {
                    let on = |b: bool| if b { "on" } else { "off" };
                    vec![
                        note(format!(
                            "{}. Sharing creations is {}, servers from the market's list are {} and chat is {}. Sharing worlds is {} and joining friends' worlds is {}.",
                            if settings.young { "Set for a player under 13" } else { "Set for a player 13 or older" },
                            on(settings.sharing),
                            on(settings.servers),
                            on(settings.chat),
                            on(settings.share_worlds),
                            on(settings.join_worlds)
                        )),
                        if settings.young { note("Bad language, phone numbers and addresses are always hidden in chat.") } else { toggle("Hide bad language in chat", "chat_filter", settings.chat_filter) },
                        if settings.young { note("Only your friends can send you private messages.") } else { crate::party::inbox(settings) },
                        button("Family", Act::OpenParents),
                        note(if settings.parent_pin.is_empty() { "A parent can set a PIN there, so only they can change these." } else { "Locked with a parent's PIN." }),
                    ]
                }
            };
            // where a coding helper finds the bridge, under its switch
            if let Some(n) = focus.bridge.clone().filter(|_| settings.dev_bridge) {
                if let Some(at) = v.iter().position(|i| matches!(&i.kind, Kind::Toggle { key, .. } if key == "bridge")) {
                    v.insert(at + 1, note(n));
                }
            }
            v.push(button("Back", Act::Back));
            ("Settings".into(), v)
        }
    }
}

/// What a creation's kind is called on the screen.
pub fn kind_name(kind: &str) -> String {
    match kind {
        "game" => "Game".into(),
        "world" => "Creation that changes the world".into(),
        k => cap(k),
    }
}

pub(crate) fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// An address without its https://, as people say it.
pub(crate) fn host(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')
}

/// A QR code as a picture: black on white with the quiet edge readers need.
pub fn qr_image(text: &str) -> Option<Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let w = code.width();
    let colors = code.to_colors();
    let (quiet, scale) = (4, 6);
    let size = (w + quiet * 2) * scale;
    let mut data = vec![255u8; size * size * 4];
    for y in 0..w {
        for x in 0..w {
            if colors[y * w + x] != qrcode::Color::Dark {
                continue;
            }
            for dy in 0..scale {
                let row = ((y + quiet) * scale + dy) * size;
                for dx in 0..scale {
                    let i = (row + (x + quiet) * scale + dx) * 4;
                    data[i..i + 3].copy_from_slice(&[20, 24, 30]);
                }
            }
        }
    }
    let mut image = Image::new(Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::nearest();
    Some(image)
}

/// Why something is reported: the market's word, and what the player reads.
const REPORTS: &[(&str, &str)] = &[("unkind", "It's unkind or rude"), ("unsafe", "It isn't safe"), ("broken", "It's broken"), ("copied", "It's copied from someone"), ("other", "Something else")];

/// Social's pages.
pub const SOCIAL_PAGES: &[&str] = &["Party", "Friends", "Requests", "Add friend", "Following", "Privacy"];

pub fn pretty_code(code: &str) -> String {
    if code.len() == 8 { format!("{}-{}", &code[..4], &code[4..]) } else { code.to_string() }
}

/// A world's code as it's shown and read out: `K7F-Q2M`.
pub fn pretty_world_code(code: &str) -> String {
    if code.len() == 6 { format!("{}-{}", &code[..3], &code[3..]) } else { code.to_string() }
}

// ---------- menu input ----------

pub fn menu_input(
    c: Res<Controls>,
    mut focus: ResMut<Focus>,
    lib: Res<Library>,
    scripts: Res<Scripts>,
    mut settings: ResMut<Settings>,
    info: Res<WorldInfo>,
    mut acts: ResMut<Acts>,
    mut lib_mut: ResMut<crate::KnobEdits>,
    buttons: Query<(&Interaction, &MenuButton), Changed<Interaction>>,
    (choice_boxes, tracks): (Query<(&ComputedNode, &UiGlobalTransform), With<ChoiceBox>>, Query<(&ComputedNode, &UiGlobalTransform, &SliderTrack)>),
    clicks: Query<(&Interaction, Option<&MenuTab>, Option<&MenuPrompt>), (Changed<Interaction>, Or<(With<MenuTab>, With<MenuPrompt>)>)>,
    time: Res<Time>,
    (windows, fingers): (Query<&Window, With<bevy::window::PrimaryWindow>>, Option<Res<crate::touch::Fingers>>),
    mut last_cursor: Local<Option<Vec2>>,
    mut heard: ResMut<crate::sound::Heard>,
) {
    // a button drawn again under a resting pointer counts as hovered; only a
    // pointer that moved should take the selection from the keys or the pad
    let cursor = windows.single().ok().and_then(|w| w.cursor_position());
    let moved = cursor.is_some() && cursor != *last_cursor;
    *last_cursor = cursor;
    // the controls page follows whatever was used last
    if focus.screen != Screen::Keys {
        focus.keys_pad = c.pad;
    }
    // the color picker has the keys while it's open (`ui::draw::picker::input`)
    if focus.playing() || focus.screen == Screen::Shooting || focus.keyboard.is_some() || (focus.screen == Screen::Maker && focus.picking.is_some()) {
        return;
    }
    // a part of the HUD is being carried (`arrange::carry`): only putting it down is chosen here
    if focus.screen == Screen::Arrange && focus.arrange.moving.is_some() {
        let click = c.break_pressed || c.raw.iter().any(|k| k == "Mouse left");
        if c.accept || click || c.back {
            acts.0.push(Act::ArrangePut(!c.back));
        }
        return;
    }
    // the next key or mouse button for one of the game's own controls
    if let Some(id) = focus.rebinding_key.clone() {
        if focus.key_wait > 0 {
            focus.key_wait -= 1;
        } else if c.back || c.raw.iter().any(|k| k == "Esc") {
            focus.rebinding_key = None;
        } else if let Some(k) = c.raw.first() {
            crate::keymap::assign(&mut settings.keys, &id, k);
            crate::keymap::install(&settings.keys);
            settings.save();
            focus.rebinding_key = None;
        }
        return;
    }
    // the next pad button for one of the game's own controls (Menu leaves it)
    if let Some(id) = focus.rebinding_pad.clone() {
        if focus.key_wait > 0 {
            focus.key_wait -= 1;
        } else if c.pause || c.raw.iter().any(|k| k == "Esc") {
            focus.rebinding_pad = None;
        } else if let Some(b) = c.raw_pad.first() {
            crate::keymap::assign_pad(&mut settings.pad_keys, &id, b);
            crate::keymap::install_pad(&settings.pad_keys);
            settings.save();
            focus.rebinding_pad = None;
        }
        return;
    }
    // the next button or key for a creation's action
    if let Some((creation, action)) = focus.rebinding.clone() {
        if c.back {
            focus.rebinding = None;
        } else if let Some(b) = c.just.first() {
            let def = lib.list.get(&creation).and_then(|c| c.manifest.actions.get(&action)).cloned().unwrap_or_default();
            let (pad, keys) = settings.binding(&creation, &action, &def);
            let mut chosen = crate::settings::Binding { pad, keys };
            match b.split_once(':') {
                Some(("pad", p)) => chosen.pad = p.to_string(),
                Some((_, k)) => chosen.keys = k.to_string(),
                None => {}
            }
            let key = format!("{creation}/{action}");
            if chosen.pad == def.pad && chosen.keys == def.keys {
                settings.bindings.remove(&key);
            } else {
                settings.bindings.insert(key, chosen);
            }
            settings.save();
            focus.rebinding = None;
        }
        return;
    }
    // a page's tab or a prompt at the bottom, clicked
    let mut tab = None;
    let mut prompt = None;
    for (int, t, p) in &clicks {
        if *int == Interaction::Pressed {
            tab = t.map(|t| t.0).or(tab);
            prompt = p.copied().or(prompt);
        }
    }
    // pages: RB and LB, Tab, or a click on one
    if let Some((list, now)) = pages(&focus, &info) {
        let step = c.page + (prompt == Some(MenuPrompt::Page)) as i32;
        let mut to = (now as i32 + step).rem_euclid(list.len() as i32) as usize;
        if let Some(t) = tab {
            to = t.min(list.len() - 1);
        }
        if to != now {
            heard.click();
            if let Some(p) = focus.page_mut() {
                *p = to;
            }
            focus.made_at = 0;
            focus.sel = 0;
            focus.first = 0;
            // the first thing you can choose on it, not a note
            let (_, items) = menu_items(&focus, &lib, &scripts, &settings, &info);
            focus.sel = items.iter().position(|i| i.selectable()).unwrap_or(0);
            (focus.goals_at, focus.goals_pan) = (focus.sel, Vec2::ZERO);
            return;
        }
    }
    let (_, items) = menu_items(&focus, &lib, &scripts, &settings, &info);
    // typing anywhere on an item screen goes to its search, as it's typed
    // (not the key that closes the screen, nor digits, which pick slots)
    if types_into_search(&focus.screen, c.blocks, c.interact, &c.typed) {
        if let Some(n) = items.iter().position(|i| matches!(i.kind, Kind::Field { .. })) {
            focus.sel = n;
        }
    }
    if let Some(was) = focus.hold.take() {
        let same = |i: &Item| match (&i.kind, &was.kind) {
            (Kind::Place(a, x), Kind::Place(b, y)) => a == b && x.row == y.row,
            (Kind::Go(a, _), Kind::Go(b, _)) => a == b,
            _ => *i == was,
        };
        let now = focus.sel;
        if !items.get(now).is_some_and(same) {
            focus.sel = items.iter().position(same).unwrap_or(now);
        }
    }
    if std::mem::take(&mut focus.to_field) {
        focus.sel = items.iter().position(|i| matches!(i.kind, Kind::Field { .. })).unwrap_or(focus.sel);
    }
    let find = Search::new(focus.fields.get("pack_search").map(String::as_str).unwrap_or(""));
    let selectable: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.selectable() && !hidden_by_search(&find, &focus, &i.kind)).map(|(n, _)| n).collect();
    if selectable.is_empty() {
        // an empty shelf still goes back
        if matches!(focus.screen, Screen::Blocks | Screen::Guide) && (c.back || c.blocks || prompt == Some(MenuPrompt::Back)) {
            acts.0.push(Act::Resume);
        } else if focus.screen == Screen::Own && (c.back || c.pause) {
            acts.0.push(Act::HudClose);
        } else if c.back || prompt == Some(MenuPrompt::Back) {
            acts.0.push(Act::Back);
        }
        return;
    }
    let mut pos = selectable.iter().position(|&i| i == focus.sel).unwrap_or(0);
    // a field being typed in keeps the keys while the pointer rests over
    // other buttons; clicking one, or the keys and pad, still moves on
    let typing = matches!(items.get(focus.sel).map(|i| &i.kind), Some(Kind::Field { .. }));
    // mouse
    let mut clicked = false;
    let mut click_back = false;
    for (int, b) in &buttons {
        match int {
            Interaction::Pressed => {
                if let Some(p) = selectable.iter().position(|&i| i == b.0) {
                    pos = p;
                    clicked = true;
                    click_back = cursor.is_some_and(|cur| {
                        let scale = windows.single().map(|w| w.scale_factor()).unwrap_or(1.0);
                        let at = cur * scale;
                        // anywhere left of the value's middle (the label side too) steps back
                        choice_boxes.iter().any(|(n, t)| {
                            let r = Rect::from_center_size(t.translation, n.size());
                            at.x < t.translation.x && (at.y >= r.min.y - 6.0 && at.y <= r.max.y + 6.0)
                        })
                    });
                }
            }
            Interaction::Hovered if moved && !typing => {
                if let Some(p) = selectable.iter().position(|&i| i == b.0) {
                    pos = p;
                }
            }
            Interaction::Hovered => {}
            Interaction::None => {}
        }
    }
    // by touch: the slider a finger is on goes to it, and a tap on a choice
    // steps back only from its left arrow
    let mut slid = None;
    if let Some(f) = &fingers {
        let scale = windows.single().map(|w| w.scale_factor()).unwrap_or(1.0);
        let on = |n: &ComputedNode, t: &UiGlobalTransform| {
            let r = Rect::from_center_size(t.translation / scale, n.size() / scale);
            (r, r.inflate(24.0))
        };
        if let Some((from, at)) = f.across().or(f.tapped.map(|p| (p, p))) {
            for (n, t, track) in &tracks {
                let (r, near) = on(n, t);
                if near.contains(from)
                    && let Some(p) = selectable.iter().position(|&i| i == track.0)
                {
                    pos = p;
                    slid = Some(((at.x - r.min.x) / r.width().max(1.0)).clamp(0.0, 1.0) as f64);
                }
            }
        }
        if let Some(at) = f.tapped {
            click_back = clicked && choice_boxes.iter().any(|(n, t)| {
                let (r, _) = on(n, t);
                at.x >= r.min.x - 12.0 && at.x <= r.min.x + r.height() + 6.0 && at.y >= r.min.y - 12.0 && at.y <= r.max.y + 12.0
            });
        }
    }
    // the wheel in the item guide scrolls the squares a row at a time and
    // stops at the first and last, never moving onto the search or the
    // recipes' buttons below them
    if matches!(focus.screen, Screen::Guide | Screen::Blocks) && c.wheel != 0 {
        let tiles = items.iter().take_while(|i| matches!(i.kind, Kind::Tile(_))).count();
        if tiles > 0 {
            pos = guide_wheel(pos, focus.first, tiles, focus.cols.max(1), c.wheel);
        }
    }
    // small buttons side by side: left and right go along them too
    let chip = matches!(items.get(focus.sel).map(|i| &i.kind), Some(Kind::Chip(_)));
    if focus.screen == Screen::Own {
        let way = IVec2::new(c.right as i32 - c.left as i32, c.down as i32 - c.up as i32 + c.wheel);
        if way != IVec2::ZERO {
            let to = crate::hud::draw::step(&focus.own_spots, selectable[pos], way.signum());
            pos = selectable.iter().position(|&i| i == to).unwrap_or(pos);
        }
    } else if focus.screen == Screen::Goals {
        let way = IVec2::new(c.right as i32 - c.left as i32, c.down as i32 - c.up as i32);
        if way != IVec2::ZERO {
            let to = goalweb::step(&items, selectable[pos], way);
            pos = selectable.iter().position(|&i| i == to).unwrap_or(pos);
            (focus.goals_at, focus.goals_pan) = (to, Vec2::ZERO);
        }
        // the right stick looks about; a drag takes the web along
        let mut looked = c.look * if c.pad { 450.0 } else if c.break_held { -1.0 / (0.0022 * settings.mouse_sensitivity.max(0.1)) } else { 0.0 };
        if !c.pad && settings.invert_y {
            looked.y = -looked.y;
        }
        focus.goals_pan += looked + Vec2::new(0.0, c.wheel as f32 * PITCH_Y);
    } else if focus.screen == Screen::Backpack && focus.craft_size > 0 {
        // the crafting grid, its result and the pockets: on to the nearest in the way pressed
        let coords = craft_coords(&items, focus.craft_size as usize);
        let to = craft_step(&coords, &selectable, selectable[pos], c.down as i32 - c.up as i32, c.right as i32 - c.left as i32);
        pos = selectable.iter().position(|&i| i == to).unwrap_or(pos);
    } else if tiled(&focus.screen) {
        // rows of tiles: along a row and between them, back to where each was left
        let can = |i: usize| items[i].selectable();
        let (dx, dy) = (c.right as i32 - c.left as i32, c.down as i32 - c.up as i32 + c.wheel);
        let now = selectable[pos];
        let mut to = crate::discover::step(&items, now, focus.cols.max(1), &focus.discover.at, dx, dy, can);
        if focus.screen == Screen::Title && to == now {
            // the title goes round, and right from its list is the strip
            let place = |i: &usize| matches!(items[*i].kind, Kind::Place(..));
            if dx > 0 && !place(&now) {
                to = selectable.iter().copied().find(place).unwrap_or(now);
            } else if dy > 0 {
                to = selectable[0];
            } else if dy < 0 && now == selectable[0] {
                to = selectable.iter().rev().copied().find(|i| !place(i)).unwrap_or(now);
            }
        }
        pos = selectable.iter().position(|&i| i == to).unwrap_or(pos);
        // a sliding row stays where it was left
        if let Some(sp) = crate::discover::lines(&items, focus.cols.max(1)).into_iter().find(|s| s.slides && to >= s.start && to < s.end) {
            focus.discover.at.insert(crate::discover::row_name(&items, sp.start), to - sp.start);
        }
    } else if focus.screen == Screen::Library {
        // cards in rows, and the buttons in a column beside them
        let cards = selectable.iter().filter(|&&i| matches!(items[i].kind, Kind::Card(_))).count() as i32;
        let cols = focus.cols.max(1) as i32;
        let last = selectable.len() as i32 - 1;
        let p = pos as i32;
        let (dx, dy) = (c.right as i32 - c.left as i32, c.down as i32 - c.up as i32 + c.wheel);
        pos = if p >= cards {
            if dx < 0 && cards > 0 { (focus.first as i32 + cols - 1).min(cards - 1) } else { (p + dy).clamp(cards, last) }
        } else if dx > 0 && ((p + 1) % cols == 0 || p + 1 == cards) {
            if last >= cards { cards } else { p }
        } else if dy > 0 && p + cols >= cards {
            if p / cols < (cards - 1) / cols { cards - 1 } else { p }
        } else {
            (p + dx + dy * cols).clamp(0, cards - 1)
        } as usize;
    } else if matches!(items.get(selectable[pos]).map(|i| &i.kind), Some(Kind::Card(_) | Kind::Tile(_) | Kind::Slot(_) | Kind::Stash(_))) {
        // cards in rows: left and right along a row, up and down a row at a time
        let cols = focus.cols.max(1) as i32;
        let last = selectable.len() as i32 - 1;
        let mut p = pos as i32;
        let wheel = if matches!(focus.screen, Screen::Guide | Screen::Blocks) { 0 } else { c.wheel };
        p += c.right as i32 - c.left as i32 + (c.down as i32 - c.up as i32 + wheel) * cols;
        pos = if c.down && p > last && (pos as i32) / cols < last / cols { last } else { p.clamp(0, last) } as usize;
    } else {
        // over the picture of yourself the wheel zooms, not the list
        let on_body = focus.screen.mirror() && cursor.zip(windows.single().ok()).is_some_and(|(p, w)| crate::skins::over_body(p, w.size()));
        if c.wheel != 0 && !on_body && !matches!(focus.screen, Screen::Inside(_) | Screen::Guide) {
            // the wheel scrolls a list without wrapping round
            pos = (pos as i32 + c.wheel).clamp(0, selectable.len() as i32 - 1) as usize;
        }
        if c.down || chip && c.right {
            pos = (pos + 1) % selectable.len();
        }
        if c.up || chip && c.left {
            pos = (pos + selectable.len() - 1) % selectable.len();
        }
    }
    focus.sel = selectable[pos];
    // scrolling the code in Look inside
    if matches!(focus.screen, Screen::Inside(_)) {
        focus.scroll = (focus.scroll + c.hotbar_step * 3).max(0);
    }
    let item = items[focus.sel].clone();
    let step = (c.right as i32 - c.left as i32) as f64;
    // a click on a choice's left half steps back
    let step = if click_back && step == 0.0 { -1.0 } else { step };
    let accept = c.accept || clicked || prompt == Some(MenuPrompt::Accept);
    // in the item guide a right click on a thing asks what uses it
    let interact = c.interact || prompt == Some(MenuPrompt::Interact) || (c.place_pressed && matches!(focus.screen, Screen::Guide | Screen::Chest | Screen::Backpack));
    // a drag across squares goes on while its button is held, wherever the
    // pointer is, and a left one shares out what's held when it lets go
    if let Some(d) = focus.drag.clone() {
        let held = if d.right { c.place_held || c.interact_held } else { c.break_held || c.accept_held };
        let over = match &item.kind {
            Kind::Slot(i) => Some(Spot::Slot(*i)),
            Kind::Cell(k) => Some(Spot::Cell(*k)),
            _ => None,
        };
        if held && focus.cursor.is_some() {
            if let Some(s) = over.filter(|s| !d.spots.contains(s)) {
                if d.right {
                    acts.0.push(match s {
                        Spot::Slot(i) => Act::Slot(i, true),
                        Spot::Cell(k) => Act::Cell(k, true),
                    });
                }
                if let Some(d) = focus.drag.as_mut() {
                    d.spots.push(s);
                }
            }
        } else {
            match d.spots.as_slice() {
                _ if d.right => {}
                [one] => acts.0.push(match one {
                    Spot::Slot(i) => Act::Slot(*i, false),
                    Spot::Cell(k) => Act::Cell(*k, false),
                }),
                many => acts.0.push(Act::Spread(many.to_vec())),
            }
            focus.drag = None;
        }
    }
    match &item.kind {
        Kind::Button(act) | Kind::Chip(act) | Kind::Go(act, _) => {
            if accept {
                heard.click();
                acts.0.push(act.clone());
            } else if let (Act::PlayWorld(id, false), true, Screen::Worlds(_)) = (act, interact, &focus.screen) {
                // X or F opens it to friends too
                heard.click();
                acts.0.push(Act::PlayWorld(id.clone(), true));
            }
        }
        Kind::Place(act, tile) => {
            if accept {
                heard.click();
                crate::discover::opened(&mut focus, &tile.row, &tile.key);
                acts.0.push(act.clone());
            }
        }
        Kind::Card(act) => {
            if accept {
                heard.click();
                acts.0.push(act.clone());
            }
            // X or F brings it into this world, or takes it out
            if let (Act::Inside(id), true) = (act, interact) {
                let screen = lib.list.get(id).is_some_and(|c| c.manifest.on_screen_only());
                if screen || info.in_world {
                    heard.click();
                    let on = if screen { lib.screens.contains(id) } else { lib.running.contains(id) };
                    acts.0.push(if on { Act::Stop(id.clone()) } else { Act::Run(id.clone()) });
                }
            }
        }
        Kind::Tile(id) if focus.screen == Screen::Guide => {
            // what makes it, or (X, F or a right click) what uses it
            if accept || interact {
                heard.click();
                acts.0.push(Act::Guide(*id, interact && !accept));
            }
        }
        Kind::Tile(id) => {
            if accept {
                heard.click();
                acts.0.push(Act::Hold(*id));
            }
        }
        // squares of the pockets, the grid and a container: pick things up on
        // the cursor, and put them down singly or dragged across several
        Kind::Slot(_) | Kind::Cell(_) | Kind::Stash(_) => {
            let spot = match &item.kind {
                Kind::Slot(i) => Some(Spot::Slot(*i)),
                Kind::Cell(k) => Some(Spot::Cell(*k)),
                _ => None,
            };
            let act_at = |one: bool| match spot {
                Some(Spot::Slot(i)) => Act::Slot(i, one),
                Some(Spot::Cell(k)) => Act::Cell(k, one),
                None => Act::StashDrop(one),
            };
            let holding = focus.cursor.is_some();
            if focus.drag.is_some() {
                // handled above
            } else if (accept || interact) && holding {
                heard.click();
                let one = interact && !accept;
                match spot {
                    // a container takes it as one thing, whole or one of it
                    None => acts.0.push(Act::StashDrop(one)),
                    Some(s) => {
                        if one {
                            acts.0.push(act_at(true));
                        }
                        focus.drag = Some(Drag { right: one, spots: vec![s] });
                    }
                }
            } else if accept || interact {
                heard.click();
                let half = interact && !accept;
                acts.0.push(match &item.kind {
                    // shift moves a whole stack at once: to the grid, or to the container
                    Kind::Slot(i) if c.crouch && focus.screen == Screen::Chest => Act::StashPut(*i, half),
                    Kind::Slot(i) if c.crouch && focus.craft_size > 0 && accept => Act::ToGrid(*i),
                    Kind::Cell(k) if c.crouch && accept => Act::FromGrid(*k),
                    Kind::Stash(i) if c.crouch => Act::StashQuick(*i, half),
                    Kind::Stash(i) => Act::StashTake(*i, half),
                    _ => act_at(half),
                });
            }
        }
        Kind::Gear(i) => {
            if accept || interact {
                heard.click();
                let slot = crate::script::WEAR_SLOTS[*i];
                if focus.worn[*i] != 0 {
                    acts.0.push(Act::TakeOff(slot.to_string()));
                } else if let Some(n) = focus.shown().0.iter().filter(|s| !s.empty()).map(|s| crate::items::name(s.thing).to_string()).find(|n| crate::gear::slot_of(n) == Some(*i)) {
                    acts.0.push(Act::PutOn(n));
                }
            }
        }
        Kind::Result => {
            // A makes one and holds it; shift, or X, makes all it can into the pockets
            if accept || interact {
                heard.click();
                acts.0.push(Act::Result(c.crouch || (interact && !accept)));
            }
        }
        Kind::Choice { act, .. } => {
            if accept || step != 0.0 {
                heard.click();
                // the maker's rows go back as well as on
                acts.0.push(match act {
                    Act::Make(f, _) => Act::Make(*f, if step < 0.0 { -1 } else { 1 }),
                    Act::TagChoice(_) => Act::TagChoice(if step < 0.0 { -1 } else { 1 }),
                    Act::PieceSlot(_) => Act::PieceSlot(if step < 0.0 { -1 } else { 1 }),
                    Act::BoxNext(_) => Act::BoxNext(if step < 0.0 { -1 } else { 1 }),
                    Act::BoxMove(a, _) => Act::BoxMove(*a, if step < 0.0 { -1 } else { 1 }),
                    Act::BoxSize(a, _) => Act::BoxSize(*a, if step < 0.0 { -1 } else { 1 }),
                    Act::Birth(f, _) => Act::Birth(*f, if step < 0.0 { -1 } else { 1 }),
                    Act::NewOpt(k, _) => Act::NewOpt(k.clone(), if step < 0.0 { -1 } else { 1 }),
                    Act::ArrangeTurn(k, _) => Act::ArrangeTurn(k, if step < 0.0 { -1 } else { 1 }),
                    Act::MadeWho(_) => Act::MadeWho(if step < 0.0 { -1 } else { 1 }),
                    a => a.clone(),
                });
            }
        }
        Kind::Toggle { key, value } => {
            if accept || step != 0.0 {
                set_value(&focus, key, KnobValue::Toggle(!value), &mut settings, &mut lib_mut);
            }
        }
        Kind::Slider { key, value, min, max } => {
            let range = max - min;
            let mut v = *value + step * range / 20.0 + c.slide as f64 * range * time.delta_secs() as f64 * 0.6;
            if let Some(at) = slid {
                // the same steps as the arrows take
                v = min + (at * 20.0).round() / 20.0 * range;
            } else if clicked && fingers.as_ref().is_none_or(|f| f.tapped.is_none()) {
                v = *value + range / 10.0;
                if v > *max + 1e-6 {
                    v = *min;
                }
            }
            let v = v.clamp(*min, *max);
            if key.starts_with("pick_") && (v - value).abs() > 1e-9 {
                let i = ["pick_h", "pick_s", "pick_v"].iter().position(|k| k == key).unwrap_or(0);
                focus.pick[i] = if i == 0 { v.round() } else { (v * 100.0).round() / 100.0 };
                crate::game::picked(&mut focus);
            } else if key.starts_with("brush_") && (v - value).abs() > 1e-9 {
                let i = ["brush_h", "brush_s", "brush_v"].iter().position(|k| k == key).unwrap_or(0);
                focus.brush[i] = if i == 0 { v.round() } else { (v * 100.0).round() / 100.0 };
            } else if (v - value).abs() > 1e-9 {
                let v = if range >= 5.0 { (v * 10.0).round() / 10.0 } else { (v * 100.0).round() / 100.0 };
                set_value(&focus, key, KnobValue::Number(v), &mut settings, &mut lib_mut);
            }
        }
        Kind::Swatch { key, value } => {
            if step != 0.0 || accept {
                let i = SWATCHES.iter().position(|s| s.eq_ignore_ascii_case(value)).map(|i| i as i32).unwrap_or(-1);
                let d = if step == 0.0 { 1 } else { step as i32 };
                let n = (i + d).rem_euclid(SWATCHES.len() as i32) as usize;
                set_value(&focus, key, KnobValue::Color(SWATCHES[n].into()), &mut settings, &mut lib_mut);
            }
        }
        Kind::Field { key, value } => {
            let mut v = value.clone();
            let mut changed = false;
            if !c.typed.is_empty() {
                v.push_str(&c.typed);
                changed = true;
            }
            if c.backspace {
                v.pop();
                changed = true;
            }
            // Tab (or RB) finishes a command in chat
            if focus.screen == Screen::Chat && key == "say" {
                // on a pad the D-pad's right, pressed twice quickly, is Tab
                let now = time.elapsed_secs_f64();
                let last = focus.fields.get("tabbed").and_then(|t| t.parse::<f64>().ok()).unwrap_or(-10.0);
                let twice = c.right && now - last < 0.45;
                if c.right {
                    focus.fields.insert("tabbed".into(), if twice { "-10".into() } else { now.to_string() });
                }
                if c.page != 0 || twice {
                    acts.0.push(Act::Complete);
                }
            }
            if changed {
                let v: String = v.chars().take(crate::keyboard::max_len(key, &v)).collect();
                set_field(&mut focus, &mut settings, key, &v);
                // a search that narrows the squares above it moves the field
                // along the list as it changes (Backspace brings squares
                // back), so the field stays chosen wherever it lands
                let (_, now) = menu_items(&focus, &lib, &scripts, &settings, &info);
                if let Some(n) = field_at(&now, key) {
                    focus.sel = n;
                }
            }
            if clicked {
                info!("field {key} pressed: touch {}, pad last {}, handheld {}", c.touched, c.pad, c.handheld);
            }
            if (c.accept && c.pad && !clicked) || (clicked && (c.touched || c.handheld)) {
                // a pad, or a tap on a touch screen, types on the keyboard on the screen
                crate::keyboard::open(&mut focus, key, &item.label);
                heard.click();
            } else if c.accept {
                // Enter in a field does the button after it
                let v = focus.fields.get(key).cloned().unwrap_or_else(|| value.clone());
                if let Some(a) = crate::keyboard::after(&items, key, &v) {
                    acts.0.push(a);
                }
            }
        }
        _ => {}
    }
    // on Discover, X or F goes to the search
    if let (Screen::Discover(make), true, false) = (&focus.screen, interact, matches!(item.kind, Kind::Field { .. })) {
        heard.click();
        acts.0.push(Act::DiscoverSearch(*make));
    }
    // the key that opened Blocks closes it
    let shut = matches!(focus.screen, Screen::Blocks | Screen::Backpack | Screen::Guide | Screen::Chest) && c.blocks && !matches!(item.kind, Kind::Field { .. });
    if (c.back || shut || prompt == Some(MenuPrompt::Back)) && !matches!(item.kind, Kind::Field { .. } if c.backspace) {
        let back = match &focus.screen {
            Screen::Title => None,
            Screen::Pause => Some(Act::Resume),
            Screen::Tweak(_) if lib.game_world() => Some(Act::Resume),
            Screen::Tweak(id) | Screen::Share(id) | Screen::Suggest(id) | Screen::Suggestions(id) | Screen::Report(id) => Some(Act::Inside(id.clone())),
            // the first time, a look is chosen before anything else
            Screen::Look if focus.first_look => None,
            // birthday, then linking, then a look: no skipping ahead or back
            Screen::Age(_) | Screen::FirstLink | Screen::FirstName if focus.first_run => None,
            Screen::Devices if focus.first_run => Some(Act::AskLink),
            Screen::Controls | Screen::Devices | Screen::Parents | Screen::Keys | Screen::Look => Some(Act::Back),
            Screen::Maker if focus.picking.is_some() => Some(Act::PickCancel),
            Screen::Maker if focus.painting_piece().is_some() && focus.shaping => Some(Act::Shape),
            Screen::Maker if focus.painting_piece().is_some() => Some(Act::PaintDone),
            Screen::Maker => Some(Act::OpenLook),
            Screen::Invite => Some(Act::Back),
            Screen::NewWorld(host) => Some(Act::NewWorldCancel(*host)),
            Screen::Trip => Some(Act::Social(crate::party::Ask::Stay)),
            Screen::Seat | Screen::Offer(_) | Screen::Numbers(_) | Screen::Film | Screen::Crew => Some(Act::Back),
            Screen::Get => Some(Act::Shop(crate::shop::Ask::No)),
            Screen::Friend(_) | Screen::ParentOk(_) | Screen::FriendMade(_) | Screen::MyMade(_) | Screen::PartyInvite | Screen::PartyMember(_) | Screen::Video | Screen::OwnName(_) => Some(Act::Back),
            Screen::Unpublish(id) => Some(Act::Inside(id.clone())),
            Screen::GoBack(id) => Some(Act::OpenUndo(id.clone())),
            Screen::TestDraft(id) | Screen::Undo(id) => Some(Act::Share(id.clone())),
            Screen::Panel => Some(Act::Answer(None)),
            Screen::Own => Some(Act::HudClose),
            Screen::AgentShare(..) => Some(Act::AgentShare(false)),
            // putting back what's on the cursor, then away
            Screen::Chest | Screen::Backpack if focus.cursor.is_some() && !shut => Some(Act::PutAway),
            Screen::Chest | Screen::Find => Some(Act::Answer(None)),
            Screen::Map | Screen::Chat | Screen::Blocks | Screen::Sign(_) => Some(Act::Resume),
            Screen::Guide if shut => Some(Act::Resume),
            Screen::Guide => Some(Act::OpenBlocks),
            Screen::Backpack => Some(Act::Resume),
            Screen::Waypoint(_) | Screen::Shared(_) => Some(Act::Back),
            _ => Some(Act::Back),
        };
        if let Some(a) = back {
            acts.0.push(a);
        }
    }
}

/// Whether a screen is made of rows of tiles (`discover::lines`).
pub fn tiled(s: &Screen) -> bool {
    matches!(s, Screen::Title | Screen::Discover(_) | Screen::GamePage(_))
}

/// Where each item sits on a backpack with a crafting grid, as (row, column),
/// as it's drawn: the backpack's three rows and the hotbar on the left, the
/// grid's squares and what it makes in the panel to their right, then the
/// buttons below.
pub fn craft_coords(items: &[Item], size: usize) -> Vec<Option<(i32, i32)>> {
    let mut slot = 0;
    let mut button = 0;
    items
        .iter()
        .map(|it| match it.kind {
            Kind::Cell(k) => Some(((k / size) as i32, 10 + (k % size) as i32)),
            Kind::Result => Some(((size as i32 - 1) / 2, 10 + size as i32 + 1)),
            Kind::Gear(i) => Some((i as i32, -2)),
            Kind::Slot(_) => {
                slot += 1;
                let j = slot - 1;
                Some(if j < 27 { (j / 9, j % 9) } else { (3, j - 27) })
            }
            Kind::Button(_) | Kind::Field { .. } => {
                button += 1;
                Some((4, button - 1))
            }
            _ => None,
        })
        .collect()
}

/// The item to go to from `cur` when pressing up or down (`dr`) or left or
/// right (`dc`): the nearest one that way, the same row or column first.
pub fn craft_step(coords: &[Option<(i32, i32)>], selectable: &[usize], cur: usize, dr: i32, dc: i32) -> usize {
    let Some(Some((r, c))) = coords.get(cur).copied() else { return cur };
    let mut best: Option<((i32, i32), usize)> = None;
    for &n in selectable {
        let Some(Some((r2, c2))) = coords.get(n).copied() else { continue };
        let ahead = if dr != 0 { (r2 - r) * dr > 0 } else if dc != 0 { (c2 - c) * dc > 0 } else { false };
        if !ahead {
            continue;
        }
        let score = if dr != 0 { ((r2 - r).abs(), (c2 - c).abs()) } else { ((c2 - c).abs(), (r2 - r).abs()) };
        if best.is_none_or(|(b, _)| score < b) {
            best = Some((score, n));
        }
    }
    best.map(|(_, n)| n).unwrap_or(cur)
}

/// Where the wheel puts the item guide's selection: a row of `cols` squares
/// per notch from where it is (or, from the search or a button, from the
/// first square drawn), kept among the `tiles` squares.
pub fn guide_wheel(pos: usize, first: usize, tiles: usize, cols: usize, wheel: i32) -> usize {
    let from = if pos < tiles { pos } else { first.min(tiles - 1) };
    (from as i32 + wheel * cols as i32).clamp(0, tiles as i32 - 1) as usize
}

/// What a text field says now, and the setting it is, if it's one.
pub fn set_field(focus: &mut Focus, settings: &mut Settings, key: &str, v: &str) {
    focus.fields.insert(key.to_string(), v.to_string());
    match key {
        "name" => {
            // the name in the game follows at once, here and next time
            let name: String = v.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == ' ').take(20).collect();
            if name != settings.name {
                settings.name = name;
                settings.save();
            }
        }
        "birthyear" => {
            // digits only; a whole year in range sets the birthday's year
            let digits: String = v.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
            if let (4, Ok(y)) = (digits.len(), digits.parse::<i32>()) {
                let (this_year, _) = crate::game::today();
                focus.birth[1] = y.clamp(this_year - 100, this_year);
            }
            focus.fields.insert(key.to_string(), digits);
        }
        "server" => settings.server = v.to_string(),
        "market" => settings.market = v.to_string(),
        "piece_name" => {
            let name: String = v.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '\'' || *c == '-').take(24).collect();
            if let Some(d) = focus.draft.as_mut() {
                d.name = name;
            }
        }
        "pick_hex" => {
            let hex = v.trim().trim_start_matches('#');
            if hex.len() == 6 && hex.is_ascii() {
                if let Ok(n) = u32::from_str_radix(hex, 16) {
                    let rgb = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
                    focus.pick = crate::skins::rgb_to_hsv(rgb.map(|b| b as f32 / 255.0));
                    focus.pick_set(rgb);
                }
            }
        }
        _ => {}
    }
}

/// A field's button with what the field says in it (Enter in a field).
pub fn with_value(mut a: Act, v: &str) -> Act {
    match &mut a {
        Act::JoinAddress(s) | Act::LoadCode(s) | Act::LinkDevice(s) | Act::UnlockParents(s) | Act::SetPin(s) | Act::Say(s) | Act::RenameWaypoint(_, s) | Act::JoinCode(s) | Act::AddFriend(s) | Act::ParentOk(s) | Act::UseLookCode(s) => *s = v.to_string(),
        Act::Social(crate::party::Ask::Do(crate::party::Do::Say { text })) => *text = v.to_string(),
        _ => {}
    }
    a
}

/// The play keys a menu saw this frame don't act in the world too, when
/// the menu closes (Esc that leaves the pause menu doesn't open it again).
pub fn menu_owns(focus: Res<Focus>, mut c: ResMut<Controls>) {
    if focus.playing() {
        return;
    }
    c.pause = false;
    c.jump_pressed = false;
    c.interact = false;
    c.look_inside = false;
    c.blocks = false;
    c.share = false;
    c.place_pressed = false;
    c.break_pressed = false;
    c.map = false;
    c.goals = false;
    c.mark = false;
    c.minimap = false;
    c.chat = false;
    c.slash = false;
}

fn set_value(focus: &Focus, key: &str, v: KnobValue, settings: &mut Settings, edits: &mut crate::KnobEdits) {
    if let Screen::Tweak(id) = &focus.screen {
        edits.0.push((id.clone(), key.to_string(), v));
        return;
    }
    match (key, v) {
        ("mouse", KnobValue::Number(n)) => settings.mouse_sensitivity = n as f32,
        ("stick", KnobValue::Number(n)) => settings.stick_sensitivity = n as f32,
        ("fov", KnobValue::Number(n)) => settings.fov = n.round() as f32,
        ("invert", KnobValue::Toggle(b)) => settings.invert_y = b,
        ("sprint_toggle", KnobValue::Toggle(b)) => settings.sprint_hold = !b,
        ("survival", KnobValue::Toggle(b)) => settings.survival = b,
        ("volume", KnobValue::Number(n)) => settings.volume = n.clamp(0.0, 1.0) as f32,
        ("music", KnobValue::Number(n)) => settings.music = n.clamp(0.0, 1.0) as f32,
        ("subtitles", KnobValue::Toggle(b)) => settings.subtitles = b,
        ("name_tags", KnobValue::Toggle(b)) => settings.name_tags = b,
        ("next_goal", KnobValue::Toggle(b)) => settings.next_goal = b,
        ("game_huds", KnobValue::Toggle(b)) => settings.game_huds = b,
        ("reduce_flashing", KnobValue::Toggle(b)) => settings.reduce_flashing = b,
        ("hurt_flash", KnobValue::Toggle(b)) => settings.hurt_flash = b,
        ("left_handed", KnobValue::Toggle(b)) => settings.left_handed = b,
        ("knockback", KnobValue::Toggle(b)) => settings.knockback = b,
        ("vitals_shake", KnobValue::Toggle(b)) => settings.vitals_shake = b,
        ("fullscreen", KnobValue::Toggle(b)) => settings.fullscreen = b,
        ("bridge", KnobValue::Toggle(b)) if !settings.young => settings.dev_bridge = b,
        ("bridge_publish", KnobValue::Toggle(b)) => settings.dev_bridge_publish = b,
        ("minimap_turns", KnobValue::Toggle(b)) => settings.minimap_turns = b,
        ("waypoint_labels", KnobValue::Toggle(b)) => settings.waypoint_labels = b,
        ("streamer", KnobValue::Toggle(b)) => settings.streamer = b,
        // younger players' chat is always filtered
        ("chat_filter", KnobValue::Toggle(b)) if !settings.young => settings.chat_filter = b,
        ("chat", KnobValue::Toggle(b)) if focus.parents_open => settings.chat = b,
        ("young_typing", KnobValue::Toggle(b)) if focus.parents_open => settings.young_quick_lines = !b,
        // a parent's, once unlocked
        ("young", KnobValue::Toggle(b)) if focus.parents_open => {
            settings.young = b;
            // younger players' friends never see their address
            if b {
                settings.through_relay = true;
                // and a helper waits for a parent's PIN
                settings.dev_bridge = false;
            }
        }
        ("sharing", KnobValue::Toggle(b)) if focus.parents_open => settings.sharing = b,
        ("servers", KnobValue::Toggle(b)) if focus.parents_open => settings.servers = b,
        ("share_worlds", KnobValue::Toggle(b)) if focus.parents_open => settings.share_worlds = b,
        ("join_worlds", KnobValue::Toggle(b)) if focus.parents_open => settings.join_worlds = b,
        ("friends_ok", KnobValue::Toggle(b)) if focus.parents_open => settings.friends_ok = b,
        ("unchecked", KnobValue::Toggle(b)) if focus.parents_open => settings.unchecked = b,
        // a younger player's is a parent's to change
        ("through_relay", KnobValue::Toggle(b)) if focus.parents_open || !settings.young => settings.through_relay = b,
        ("on_map", KnobValue::Toggle(b)) if !settings.young => settings.on_map = b,
        _ => {}
    }
    settings.save();
}

// ---------- drawing the menus ----------

#[derive(Component)]
pub struct MenuRoot;

#[derive(Component)]
pub struct MenuButton(pub usize);

/// The value part of a choice row (its arrows and what it's set to): a click
/// on its left half steps back, on its right half steps on.
#[derive(Component)]
pub struct ChoiceBox;

/// A slider to drag by touch, of the item with this number.
#[derive(Component)]
pub struct SliderTrack(pub usize);

/// A list by touch, all of it, scrolled in its view; and the bar beside it.
#[derive(Component)]
pub struct TouchView;
#[derive(Component)]
pub struct TouchBar;

/// Where a list a finger scrolls has got to.
#[derive(Default)]
pub struct TouchList {
    /// Laid out for fingers whatever the device (the tests).
    pub always: bool,
    /// How far down it is.
    pub y: f32,
    /// Whose it is: another screen's or page's starts afresh.
    pub key: String,
    /// Just opened: the choice is brought into view.
    pub find: bool,
}

/// One of a screen's pages, to click.
#[derive(Component)]
pub struct MenuTab(pub usize);

/// The sheet menus sit on: a click inside it is never outside the menu.
#[derive(Component)]
pub struct Panel;

/// A click on nothing, while a stack is held in the backpack or a chest,
/// throws it away.
pub fn drop_outside(
    mouse: Res<ButtonInput<MouseButton>>,
    focus: Res<Focus>,
    buttons: Query<&Interaction>,
    panels: Query<&bevy::ui::RelativeCursorPosition, With<Panel>>,
    mut acts: ResMut<Acts>,
) {
    // the gaps between squares are inside the sheet, so they don't throw it
    let inside = panels.iter().any(|p| p.cursor_over());
    if matches!(focus.screen, Screen::Backpack | Screen::Chest) && focus.cursor.is_some() && focus.drag.is_none() && mouse.just_pressed(MouseButton::Left) && !inside && buttons.iter().all(|i| *i == Interaction::None) {
        acts.0.push(Act::DropCursor);
    }
}

/// A prompt at the bottom of a menu, which does what it says when clicked.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum MenuPrompt {
    Accept,
    Back,
    Page,
    Interact,
    /// Turns the body in the mirror (`skins::mirror`).
    Turn,
}

// ---------- the HUD ----------

#[derive(Component)]
pub struct Hud;
#[derive(Component)]
pub struct HotbarSlot(usize);
/// The row the hotbar's slots sit in.
#[derive(Component)]
pub struct HotbarRow;

/// The picture inside a hotbar slot: a block's little cube or an item's
/// flat tile. The chosen slot's lifts a little, as one step with no ease, so
/// nothing sways.
#[derive(Component)]
pub struct HotbarIcon(usize);
#[derive(Component)]
pub struct HotbarCount(usize);

/// The wear bar along the bottom of a tool's hotbar slot (the Tools
/// creation's `wear:` meters, one for each tool it carries).
#[derive(Component)]
pub struct HotbarWear(usize);
#[derive(Component)]
pub struct Prompt;
/// The prompt near the top: what you're looking at (the one above the
/// hotbar says what you hold).
#[derive(Component)]
pub struct LookText;
#[derive(Component)]
pub struct ToastText;
#[derive(Component)]
pub struct ToastBox;
#[derive(Component)]
pub struct InfoText;
#[derive(Component)]
pub struct HealthBar;
/// The health bar's share of the row above the hotbar.
#[derive(Component)]
pub struct HealthTrack;
/// A creation's meter beside the health bar, and its fill.
#[derive(Component)]
pub struct MeterTrack(usize);
#[derive(Component)]
pub struct MeterFill(usize);
/// The breath bar in the health row, and its fill (under water in survival).
#[derive(Component)]
pub struct AirTrack;
#[derive(Component)]
pub struct AirFill;
/// One effect at the bottom left (`ui.effect`): its box, picture and words.
#[derive(Component)]
pub struct EffectChip(usize);
#[derive(Component)]
pub struct EffectIcon(usize);
#[derive(Component)]
pub struct EffectText(usize);
/// The breath bar's colour.
const AIR_BLUE: Color = Color::srgb(0.45, 0.75, 1.0);
/// The XP bar under the health row, its fill and the level beside it.
#[derive(Component)]
pub struct XpTrack;
#[derive(Component)]
pub struct XpFill;
#[derive(Component)]
pub struct XpText;
/// The next goal to do, at the top left (`Settings::next_goal`).
#[derive(Component)]
pub struct NextGoalText;
/// The XP bar's colour.
const XP_GREEN: Color = Color::srgb(0.46, 0.86, 0.36);
#[derive(Component)]
pub struct Crosshair;
#[derive(Component)]
pub struct LabelText(usize);
/// Where creations' lines go (`ui.show`): an index into `script::PLACES`.
#[derive(Component)]
pub struct PieceText(pub usize);
/// Subtitles for sounds, bottom right.
#[derive(Component)]
pub struct CaptionText;

pub fn spawn_hud(mut commands: Commands, fonts: Res<Fonts>) {
    let ui = fonts.ui.clone();
    let (touch, up) = (crate::touch::on(), crate::touch::up());
    // by touch, Menu and Chat are in the top left corner
    let corner = if touch { 160.0 } else { 18.0 };
    commands
        .spawn((Hud, Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() }, Pickable::IGNORE))
        .with_children(|h| {
            h.spawn((
                Crosshair,
                Text::new("+"),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(28.0), ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                Node { position_type: PositionType::Absolute, left: percent(50), top: percent(50), margin: UiRect { left: px(-8), top: px(-18), ..default() }, ..default() },
            ));
            h.spawn((
                InfoText,
                Text::new(""),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(15.0), ..default() },
                TextColor(DIM),
                Node { position_type: PositionType::Absolute, left: px(corner), top: px(14), ..default() },
            ));
            h.spawn((
                NextGoalText,
                Text::new(""),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(15.0), ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
                Node { position_type: PositionType::Absolute, left: px(corner), top: px(36), max_width: px(420), ..default() },
                Visibility::Hidden,
            ));
            // over menus too (shown when the rest of the HUD hides), so a
            // share code shows while Look inside is open
            h.spawn((
                ToastBox,
                // under the name of what you look at (top 74), so neither covers the other
                Node { position_type: PositionType::Absolute, top: px(116), width: percent(100), padding: UiRect::horizontal(percent(15)), justify_content: JustifyContent::Center, ..default() },
                GlobalZIndex(30),
                Pickable::IGNORE,
                Visibility::Visible,
            ))
            .with_child((
                ToastText,
                Text::new(""),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(18.0), ..default() },
                TextColor(INK),
                TextLayout::justify(Justify::Center),
                Node { padding: UiRect::axes(px(16), px(8)), border_radius: BorderRadius::all(px(12)), ..default() },
                BackgroundColor(Color::srgba(0.07, 0.08, 0.1, 0.8)),
                Visibility::Hidden,
            ));
            // what you hold, above the hotbar, and what you look at, near the top
            for (look, top, bottom) in [(false, None, Some(px(96.0 + up))), (true, Some(px(74)), None)] {
                let mut row = Node { position_type: PositionType::Absolute, width: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, column_gap: px(12), ..default() };
                if let Some(t) = top {
                    row.top = t;
                }
                if let Some(b) = bottom {
                    row.bottom = b;
                }
                let text = (
                    Prompt,
                    Text::new(""),
                    TextFont { font: ui.clone().into(), font_size: FontSize::Px(17.0), ..default() },
                    TextColor(INK),
                    TextLayout::justify(Justify::Center),
                    Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(8)), ..default() },
                    BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.55)),
                    Visibility::Hidden,
                );
                h.spawn((row, Pickable::IGNORE)).with_children(|r| {
                    if look {
                        r.spawn((text, LookText));
                        if touch {
                            r.spawn(crate::touch::name_button());
                        }
                    } else {
                        r.spawn(text);
                    }
                });
            }
            // health, and creations' meters beside it (`ui.meter`), sharing the row above the hotbar
            let track = || (Node { flex_grow: 1.0, flex_basis: px(0), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.3)));
            h.spawn(Node { position_type: PositionType::Absolute, bottom: px(84.0 + up), left: percent(50), margin: UiRect::left(px(-240)), width: px(480), height: px(6), column_gap: px(10), ..default() }).with_children(|row| {
                row.spawn((HealthTrack, track())).with_children(|b| {
                    b.spawn((HealthBar, Node { width: percent(100), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(RED)));
                });
                for i in 0..crate::script::MAX_METERS {
                    let (mut node, bg) = track();
                    node.display = Display::None;
                    row.spawn((MeterTrack(i), node, bg)).with_children(|b| {
                        b.spawn((MeterFill(i), Node { width: percent(0), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::WHITE)));
                    });
                }
                // breath, while there's less than a full lungful
                let (mut node, bg) = track();
                node.display = Display::None;
                row.spawn((AirTrack, node, bg)).with_children(|b| {
                    b.spawn((AirFill, Node { width: percent(100), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(AIR_BLUE)));
                });
            });
            // XP: a thin bar under the health row, and the level at its left
            h.spawn((
                XpTrack,
                Node { position_type: PositionType::Absolute, bottom: px(77.0 + up), left: percent(50), margin: UiRect::left(px(-240)), width: px(480), height: px(3), border_radius: BorderRadius::all(px(2)), display: Display::None, ..default() },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.3)),
            ))
            .with_children(|b| {
                b.spawn((XpFill, Node { width: percent(0), height: percent(100), border_radius: BorderRadius::all(px(2)), ..default() }, BackgroundColor(XP_GREEN)));
            });
            h.spawn((
                XpText,
                Text::new(""),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(13.0), ..default() },
                TextColor(XP_GREEN),
                TextLayout::justify(Justify::Right),
                Node { position_type: PositionType::Absolute, bottom: px(70.0 + up), left: percent(50), margin: UiRect::left(px(-296)), width: px(48), ..default() },
                Visibility::Hidden,
            ));
            // for fingers its slots are bigger, and the bag is a tenth after them
            let (bottom, size, round, line, icon) = if touch { (crate::touch::SLOTS_UP, crate::touch::SLOT, 18.0, 2.4, 59.0) } else { (16.0, 56.0, 10.0, 3.0, 44.0) };
            let bag = if touch { crate::touch::PITCH } else { 0.0 };
            h.spawn((HotbarRow, Node { position_type: PositionType::Absolute, bottom: px(bottom), padding: UiRect::right(px(bag)), width: percent(100), justify_content: JustifyContent::Center, column_gap: px(6), ..default() })).with_children(|bar| {
                for i in 0..9 {
                    bar.spawn((
                        HotbarSlot(i),
                        Outline::default(),
                        Node { width: px(size), height: px(size), border: UiRect::all(px(line)), border_radius: BorderRadius::all(px(round)), padding: UiRect::all(px(6)), justify_content: JustifyContent::FlexEnd, align_items: AlignItems::FlexEnd, ..default() },
                        BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
                    ))
                    .with_children(|s| {
                        s.spawn((HotbarIcon(i), ImageNode::default(), UiTransform::IDENTITY, Node { position_type: PositionType::Absolute, left: px((size - icon) / 2.0 - line), top: px((size - icon) / 2.0 - line), width: px(icon), height: px(icon), ..default() }));
                        s.spawn((HotbarCount(i), Text::new(""), TextFont { font: ui.clone().into(), font_size: FontSize::Px(14.0), ..default() }, TextColor(INK)));
                        s.spawn((
                            HotbarWear(i),
                            Node { position_type: PositionType::Absolute, left: px(6), bottom: px(3), width: px(0), height: px(4), border_radius: BorderRadius::all(px(2)), display: Display::None, ..default() },
                            BackgroundColor(Color::WHITE),
                        ));
                    });
                }
            });
            // creations' lines: top right, top left (under the world's line), above the hotbar
            let places = [
                Node { position_type: PositionType::Absolute, right: px(18), top: px(14), max_width: percent(40), ..default() },
                Node { position_type: PositionType::Absolute, left: px(corner), top: px(40), max_width: percent(40), ..default() },
                Node { position_type: PositionType::Absolute, bottom: px(130.0 + up), width: percent(100), justify_content: JustifyContent::Center, ..default() },
                Node { position_type: PositionType::Absolute, top: percent(18), width: percent(100), justify_content: JustifyContent::Center, ..default() },
            ];
            for (i, node) in places.into_iter().enumerate() {
                h.spawn((
                    PieceText(i),
                    Text::new(""),
                    TextFont { font: ui.clone().into(), font_size: FontSize::Px(if i == 3 { 72.0 } else { 17.0 }), ..default() },
                    TextColor(if i == 3 { Color::srgb(1.0, 0.86, 0.35) } else { INK }),
                    TextLayout::justify(if i == 0 { Justify::Right } else if i >= 2 { Justify::Center } else { Justify::Left }),
                    crate::map::shadow(),
                    node,
                    Visibility::Hidden,
                ));
            }
            h.spawn((
                CaptionText,
                Text::new(""),
                TextFont { font: ui.clone().into(), font_size: FontSize::Px(16.0), ..default() },
                TextColor(INK),
                TextLayout::justify(Justify::Right),
                Node { position_type: PositionType::Absolute, right: px(18), bottom: px(if touch { 370.0 } else { 96.0 }), padding: UiRect::axes(px(10), px(6)), border_radius: BorderRadius::all(px(8)), ..default() },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
                Visibility::Hidden,
            ));
            for i in 0..24 {
                h.spawn((
                    LabelText(i),
                    Text::new(""),
                    TextFont { font: ui.clone().into(), font_size: FontSize::Px(15.0), ..default() },
                    TextColor(INK),
                    TextLayout::justify(Justify::Center),
                    Node { position_type: PositionType::Absolute, padding: UiRect::axes(px(8), px(3)), border_radius: BorderRadius::all(px(8)), ..default() },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                    Visibility::Hidden,
                ));
            }
        });
}

/// The column of effects at the bottom left, one chip a `ui.effect`.
pub fn spawn_effects(mut commands: Commands, fonts: Res<Fonts>) {
    let ui = fonts.ui.clone();
    commands
        .spawn((Hud, Node { position_type: PositionType::Absolute, left: px(18), bottom: px(if crate::touch::on() { 370 } else { 18 }), flex_direction: FlexDirection::ColumnReverse, row_gap: px(6), ..default() }, Pickable::IGNORE))
        .with_children(|col| {
            for i in 0..crate::script::MAX_EFFECTS {
                col.spawn((
                    EffectChip(i),
                    Node { display: Display::None, align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(8), px(4)), border_radius: BorderRadius::all(px(10)), ..default() },
                    BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.55)),
                    Pickable::IGNORE,
                ))
                .with_children(|chip| {
                    chip.spawn((EffectIcon(i), ImageNode::default(), Node { width: px(30), height: px(30), ..default() }));
                    chip.spawn((EffectText(i), Text::new(""), TextFont { font: ui.clone().into(), font_size: FontSize::Px(13.0), ..default() }, TextColor(INK)));
                });
            }
        });
}

/// What `ui.effect` shows (an icon and a line or two each, in the order of
/// their creation and id), and the breath bar.
#[allow(clippy::type_complexity)]
pub fn update_effects(
    me: Res<Me>,
    settings: Res<Settings>,
    info: Res<WorldInfo>,
    mut cross: Query<&mut Visibility, With<Crosshair>>,
    atlas: Res<BlockAtlas>,
    mut nodes: ParamSet<(Query<(&EffectChip, &mut Node)>, Query<&mut Node, With<AirTrack>>, Query<&mut Node, With<AirFill>>)>,
    mut icons: Query<(&EffectIcon, &mut ImageNode)>,
    mut texts: Query<(&EffectText, &mut Text)>,
) {
    let effects: Vec<(&str, Option<&str>)> = me.pieces.values().filter(|p| p.at == crate::script::EFFECT && !info.hides("effects")).map(|p| (p.text.as_str(), p.icon.as_deref())).take(crate::script::MAX_EFFECTS).collect();
    for (chip, mut n) in &mut nodes.p0() {
        n.display = if chip.0 < effects.len() { Display::Flex } else { Display::None };
    }
    for (i, mut img) in &mut icons {
        let thing = effects.get(i.0).and_then(|e| e.1).and_then(crate::items::by_name);
        img.image = thing.and_then(|t| atlas.thing_icon(t)).unwrap_or_default();
    }
    for (t, mut text) in &mut texts {
        let line = effects.get(t.0).map(|e| e.0).unwrap_or("");
        if text.0 != line {
            text.0 = line.to_string();
        }
    }
    // breath: only in survival, and only once some of it has gone
    for mut v in &mut cross {
        let want = if info.hides("crosshair") { Visibility::Hidden } else { Visibility::Inherited };
        if *v != want {
            *v = want;
        }
    }
    let thirsty = settings.survival && !info.hides("air") && me.air < crate::player::BREATH - 0.01;
    for mut n in &mut nodes.p1() {
        n.display = if thirsty { Display::Flex } else { Display::None };
    }
    for mut n in &mut nodes.p2() {
        n.width = percent((me.air / crate::player::BREATH * 100.0).clamp(0.0, 100.0));
    }
}

/// Things in the world with a label above them: (where, text).
#[derive(Resource, Default)]
pub struct Labels(pub Vec<(Vec3, String, Option<[u8; 3]>)>);

#[allow(clippy::too_many_arguments)]
/// The next goal at the top left: the first open goal not done yet, Getting
/// started first and then the island's story (`goalweb::next`). Shown while
/// playing, with the setting on and some goal still to do.
pub fn next_goal(me: Res<Me>, focus: Res<Focus>, settings: Res<Settings>, info: Res<WorldInfo>, lib: Res<Library>, mut text: Query<(&mut Text, &mut Visibility), With<NextGoalText>>, mut seen: Local<(u64, Vec<String>, Option<std::collections::BTreeSet<String>>, String)>) {
    let Ok((mut t, mut v)) = text.single_mut() else { return };
    let show = settings.next_goal && settings.survival && !me.no_hotbar() && info.in_world && !info.hides("goal") && focus.screen == Screen::Playing;
    // worked out again only when the book or what's done changes
    let generation = crate::goals::generation();
    if seen.0 != generation || seen.1 != lib.running || seen.2 != me.done {
        let done = me.done.clone().unwrap_or_default();
        seen.3 = goalweb::next(&done, &lib).map(|l| format!("Next: {}. {}", l.goal.title, l.goal.text)).unwrap_or_default();
        (seen.0, seen.1, seen.2) = (generation, lib.running.clone(), me.done.clone());
    }
    if t.0 != seen.3 {
        t.0 = seen.3.clone();
    }
    let want = if show && !t.0.is_empty() { Visibility::Inherited } else { Visibility::Hidden };
    if *v != want {
        *v = want;
    }
}

pub fn update_hud(
    me: Res<Me>,
    focus: Res<Focus>,
    c: Res<Controls>,
    settings: Res<Settings>,
    herd: Res<Herd>,
    lib: Res<Library>,
    atlas: Res<BlockAtlas>,
    info: Res<WorldInfo>,
    labels: Res<Labels>,
    time: Res<Time>,
    mut toasts: ResMut<Toasts>,
    mut hud: Query<&mut Visibility, (With<Hud>, Without<LabelText>, Without<Prompt>)>,
    mut slots: ParamSet<(Query<(&HotbarSlot, &mut BorderColor, &mut BackgroundColor, &mut UiTransform, &mut Outline), (Without<HealthBar>, Without<MeterFill>, Without<HotbarWear>)>, Query<(&HotbarIcon, &mut ImageNode, &mut UiTransform)>)>,
    mut texts: ParamSet<(
        Query<(&HotbarCount, &mut Text)>,
        Query<(&mut Text, &mut Visibility, Has<LookText>), With<Prompt>>,
        Query<(&mut Text, &mut Visibility), (With<ToastText>, Without<Hud>)>,
        Query<&mut Text, With<InfoText>>,
        Query<(&LabelText, &mut Text, &mut Node, &mut Visibility, &mut TextColor)>,
        Query<(&PieceText, &mut Text, &mut Visibility), Without<Hud>>,
        Query<(&mut Text, &mut Visibility), (With<CaptionText>, Without<Hud>)>,
        Query<(&mut Text, &mut Visibility), (With<XpText>, Without<Hud>)>,
    )>,
    mut bars: ParamSet<(
        Query<(&mut Node, &mut BackgroundColor), (With<HealthBar>, Without<LabelText>)>,
        Query<&mut Node, (With<HealthTrack>, Without<LabelText>)>,
        Query<(&MeterTrack, &mut Node), Without<LabelText>>,
        Query<(&MeterFill, &mut Node, &mut BackgroundColor), Without<LabelText>>,
        Query<&mut Node, (With<XpTrack>, Without<LabelText>)>,
        Query<&mut Node, (With<XpFill>, Without<LabelText>)>,
        Query<(&HotbarWear, &mut Node, &mut BackgroundColor), Without<LabelText>>,
        Query<&mut Node, (With<HotbarRow>, Without<LabelText>)>,
    )>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    // menus that cover the world hide the hotbar and the crosshair too
    // not over the mirror either, where you see yourself
    let show = focus.screen != Screen::Title && !focus.screen.mirror() && info.in_world && !draw::blurs(&focus.screen) && !draw::board_of(&focus);
    for mut v in &mut hud {
        *v = if show { Visibility::Inherited } else { Visibility::Hidden };
    }
    let bare = me.no_hotbar();
    // health, hunger and XP are survival's, and go with the hotbar
    let survival = settings.survival && !bare;
    if let Ok(mut n) = bars.p7().single_mut() {
        n.display = if bare || info.hides("hotbar") { Display::None } else { Display::Flex };
    }
    let touch = crate::touch::on();
    for (s, mut border, mut bg, mut lift, mut outline) in &mut slots.p0() {
        if touch {
            let (line, behind, rim) = crate::touch::slot_look(&settings, s.0 == me.slot);
            border.set_if_neq(BorderColor::all(line));
            bg.set_if_neq(BackgroundColor(behind));
            lift.set_if_neq(if s.0 == me.slot { UiTransform::from_translation(Val2::px(0.0, -6.0)) } else { UiTransform::IDENTITY });
            outline.set_if_neq(rim);
            continue;
        }
        *border = BorderColor::all(if s.0 == me.slot { Color::srgb(1.0, 1.0, 1.0) } else { Color::srgba(0.0, 0.0, 0.0, 0.5) });
    }
    for (s, mut img, mut lift) in &mut slots.p1() {
        let slot = me.pockets.0[s.0];
        let empty = settings.survival && slot.empty() || slot.thing == 0;
        img.image = if empty { Handle::default() } else { atlas.thing_icon(slot.thing).unwrap_or_default() };
        img.color = if empty { Color::NONE } else { Color::WHITE };
        let chosen = s.0 == me.slot && !touch;
        *lift = if chosen { UiTransform { translation: Val2::px(0.0, -2.0), scale: Vec2::splat(1.08), ..UiTransform::IDENTITY } } else { UiTransform::IDENTITY };
    }
    for (s, mut t) in &mut texts.p0() {
        let n = me.pockets.0[s.0].count;
        // one of a thing that only comes one to a slot (a tool) needs no number
        let one = n == 1 && crate::items::stack(me.pockets.0[s.0].thing) == 1;
        t.0 = if settings.survival && n > 0 && !one { n.to_string() } else { String::new() };
    }
    // each tool's wear, along the bottom of its slot
    for (w, mut n, mut bg) in &mut bars.p6() {
        let slot = me.pockets.0[w.0];
        let name = crate::items::name(slot.thing);
        let wear = (!slot.empty() && settings.survival).then(|| me.pieces.get(&("tools".to_string(), format!("wear:{name}")))).flatten().and_then(|p| p.meter);
        match wear {
            Some((v, c)) => {
                n.display = Display::Flex;
                n.width = px(if touch { 56.0 } else { 44.0 } * v.clamp(0.0, 1.0));
                // green, then amber, then red as it runs out
                bg.0 = if v > 0.5 { Color::srgb(0.45, 0.85, 0.4) } else if v > 0.2 { Color::srgb(0.95, 0.75, 0.25) } else { Color::srgb(0.9, 0.3, 0.25) };
                let _ = c;
            }
            None => n.display = Display::None,
        }
    }
    // what pressing would do
    let pad = c.pad;
    let down = if pad {
        "B"
    } else if crate::touch::on() {
        "Sneak"
    } else {
        "Shift"
    };
    let mut prompt = String::new();
    if let Some(id) = me.riding {
        let kind = herd.bodies.get(&id).map(|b| b.kind.clone()).unwrap_or_default();
        prompt = match &me.live_prompt {
            // its own buttons, and B or Shift still gets you off
            Some(live) => format!("Riding {kind}  ·  {live}  ·  {} to get off", down),
            None => format!("Riding {kind}  ·  {} or {} to get off", glyph(pad, "interact"), down),
        };
    } else if let Some(b) = me.aim_body.and_then(|id| herd.bodies.get(&id)) {
        let name = lib.list.get(&b.creation).map(|c| c.credit()).unwrap_or(b.kind.clone());
        let verb = if b.rideable && b.rider.is_none() { "Ride" } else { "Use" };
        prompt = format!("{name}\n{} {verb}   {} Look inside", glyph(pad, "interact"), glyph(pad, "inside"));
        if b.hitch_front.is_some() || b.hitch_back.is_some() {
            let hold = down;
            let what = if b.hitch.is_some() { "Unhitch" } else { "Hitch" };
            prompt = format!("{prompt}\n{hold} + {} {what}", glyph(pad, "interact"));
        }
    } else if let Some(name) = &me.aim_ai {
        prompt = format!("{name}\n{} Talk", glyph(pad, "interact"));
    } else if let Some((_, text)) = &me.aim_arch {
        prompt = text.clone();
    } else if let Some(live) = &me.live_prompt {
        let name = me.focus.as_ref().and_then(|id| lib.list.get(id)).map(|c| c.manifest.name.clone()).unwrap_or_default();
        prompt = format!("{name}\n{live}");
    } else if let Some(hit) = me.target {
        let b = blocks::block(hit.id);
        prompt = b.name.to_string();
        if let Some(verb) = blocks::use_verb(b.name) {
            prompt = if pad { format!("{}\n{} {verb}", b.name, glyph(pad, "interact")) } else { format!("{}\n{} or {} {verb}", b.name, glyph(pad, "interact"), glyph(pad, "place")) };
        }
        if let Some(line) = me.rules.best_tool_line(hit.id).filter(|_| b.hardness > 0.0) {
            prompt = format!("{prompt}\n{line}");
        }
        if let Some((_, p)) = me.breaking {
            // the cracks on the block show how far; the name stays
            let _ = p;
        }
    }
    if !pad && crate::touch::on() {
        // the buttons on the screen already say what they do
        let said = |l: &&str| !matches!(*l, "Use Ride   Look inside Look inside" | "Use Use   Look inside Look inside" | "Use Talk") && !l.starts_with("Use or Place ") && !l.contains(" + Use ");
        prompt = prompt.lines().filter(said).collect::<Vec<_>>().join("\n").replace("Use or Sneak to get off", "Sneak to get off");
    }
    if focus.screen != Screen::Playing || info.hides("prompts") {
        // a menu is open: what pressing would do in the world doesn't apply
        prompt.clear();
    }
    let held = if focus.screen == Screen::Playing && me.riding.is_none() && show && !bare && !settings.spectator && !info.hides("held") {
        match me.held(settings.survival) {
            0 => String::new(),
            t => crate::items::name(t).to_string(),
        }
    } else {
        String::new()
    };
    for (mut t, mut v, look) in &mut texts.p1() {
        t.0 = if look { prompt.clone() } else { held.clone() };
        *v = if t.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    }
    for t in &mut toasts.0 {
        t.1 -= time.delta_secs();
    }
    toasts.0.retain(|t| t.1 > 0.0);
    let covered = |t: &str| if settings.streamer { crate::streamer::cover(t, &info.names) } else { t.to_string() };
    // over Potluck's menus they always show: a code or an error may be there
    let quiet = (info.hides("messages") && matches!(focus.screen, Screen::Playing | Screen::Own)) || draw::board_of(&focus);
    if let Ok((mut t, mut v)) = texts.p2().single_mut() {
        t.0 = if quiet { String::new() } else { toasts.0.iter().map(|t| covered(&t.0)).collect::<Vec<_>>().join("\n") };
        *v = if t.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    }
    if let Ok(mut t) = texts.p3().single_mut() {
        t.0 = if info.quiet || info.hides("world") { String::new() } else { covered(&info.line) };
    }
    // subtitles, newest at the bottom
    if let Ok((mut t, mut v)) = texts.p6().single_mut() {
        t.0 = me.captions.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join("\n");
        *v = if t.0.is_empty() || !show { Visibility::Hidden } else { Visibility::Inherited };
    }
    // creations' lines, each place's in the order of their creation and id
    for (place, mut t, mut v) in &mut texts.p5() {
        let at = crate::script::PLACES[place.0];
        t.0 = me.pieces.iter().filter(|(_, p)| p.at == at).map(|(k, p)| if k.0 == crate::commands::marks::FROM { covered(&p.text) } else { p.text.clone() }).collect::<Vec<_>>().join("\n");
        *v = if t.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    }
    if let Ok((mut n, mut bg)) = bars.p0().single_mut() {
        n.width = percent((me.health / MAX_HEALTH * 100.0).max(0.0));
        let flash = (me.hurt < 0.4) as i32 as f32;
        bg.0 = if survival { RED.mix(&INK, flash) } else { Color::NONE };
    }
    // creations' meters share the row with it (health only in survival)
    let mut meters: Vec<(f32, [u8; 3])> = me.pieces.iter().filter(|(k, p)| p.at == crate::script::METER && !k.1.starts_with("wear:")).filter_map(|(_, p)| p.meter).take(crate::script::MAX_METERS).collect();
    // the plain bars style shows hunger as one of them too
    if info.hides("meters") {
        meters.clear();
    }
    if survival && settings.vitals == "bars" && !info.hides("hunger") {
        if let Some((food, _)) = crate::vitals::food_of(&me) {
            meters.insert(0, (food / 20.0, [224, 160, 64]));
            meters.truncate(crate::script::MAX_METERS);
        }
    }
    if let Ok(mut n) = bars.p1().single_mut() {
        n.display = if survival && settings.vitals == "bars" && !info.hides("health") { Display::Flex } else { Display::None };
    }
    for (t, mut n) in &mut bars.p2() {
        n.display = if t.0 < meters.len() { Display::Flex } else { Display::None };
    }
    for (f, mut n, mut bg) in &mut bars.p3() {
        if let Some((v, c)) = meters.get(f.0) {
            n.width = percent(v * 100.0);
            bg.0 = Color::srgb_u8(c[0], c[1], c[2]);
        }
    }
    // XP, in survival once there's some (`world.reward`)
    let xp = me.xp.filter(|x| *x > 0 && survival && !info.hides("xp")).map(crate::script::xp_level);
    if let Ok(mut n) = bars.p4().single_mut() {
        n.display = if xp.is_some() { Display::Flex } else { Display::None };
    }
    if let (Ok(mut n), Some((_, into))) = (bars.p5().single_mut(), xp) {
        n.width = percent(into * 100.0);
    }
    if let Ok((mut t, mut v)) = texts.p7().single_mut() {
        if let Some((level, _)) = xp {
            t.0 = level.to_string();
            *v = Visibility::Inherited;
        } else {
            *v = Visibility::Hidden;
        }
    }
    // labels over creatures and players
    let Ok((camera, ct)) = cam.single() else { return };
    let mut q = texts.p4();
    let mut list: Vec<(Vec2, &String, Color)> = vec![];
    for (p, text, color) in labels.0.iter().filter(|_| !info.hides("names")) {
        if (ct.translation() - *p).length() > 40.0 {
            continue;
        }
        if let Ok(v) = camera.world_to_viewport(ct, *p) {
            list.push((v, text, color.map_or(INK, |[r, g, b]| Color::srgb_u8(r, g, b))));
        }
    }
    for (l, mut t, mut node, mut vis, mut ink) in &mut q {
        if let Some((v, text, color)) = list.get(l.0).filter(|_| show) {
            t.0 = (*text).clone();
            ink.0 = *color;
            // centred on its longest line, standing on the point
            let wide = text.lines().map(|l| l.chars().count()).max().unwrap_or(0).min(30);
            node.left = px(v.x - 4.0 * wide as f32);
            node.top = px(v.y - 14.0 * text.lines().count().max(1) as f32);
            *vis = Visibility::Inherited;
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Grabs the mouse while playing, and lets it go in menus. It asks again
/// only when play starts, the window gets focus or a click lands in it: some
/// desktops refuse a grab until then, and asking every frame fills the log.
pub fn cursor(
    focus: Res<Focus>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut was: Local<(bool, bool)>,
) {
    // fingers need no cursor held (and phones have none)
    if crate::touch::on() {
        return;
    }
    let Ok((window, mut opts)) = windows.single_mut() else { return };
    let grab = focus.playing() || focus.screen == Screen::Shooting;
    let ask = grab != was.0 || (window.focused && !was.1) || mouse.just_pressed(MouseButton::Left);
    *was = (grab, window.focused);
    let mode = if grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
    if opts.grab_mode != mode && ask {
        opts.grab_mode = mode;
        opts.visible = !grab;
    }
}

/// Tabbing out while playing opens the pause menu, so the mouse is free
/// when the player comes back. Chat and every other screen stay as they are.
pub fn pause_on_blur(mut focus: ResMut<Focus>, windows: Query<&Window, With<PrimaryWindow>>, mut was: Local<bool>) {
    let Ok(window) = windows.single() else { return };
    let lost = *was && !window.focused;
    *was = window.focused;
    if lost && focus.playing() {
        focus.go(Screen::Pause);
    }
}

/// A white outline round the block in the crosshair.
pub fn outline(me: Res<Me>, focus: Res<Focus>, voxels: Res<crate::world::Voxels>, boxes: Res<crate::hitfx::HitBoxes>, mut gizmos: Gizmos) {
    if !focus.playing() || me.aim_body.is_some() || me.aim_player.is_some() {
        return;
    }
    if let Some(hit) = me.target {
        // round what's there, not the whole cell; with hit boxes shown (F4) in their color
        let color = if boxes.0 { Color::srgb(1.0, 0.85, 0.2) } else { Color::srgba(1.0, 1.0, 1.0, 0.6) };
        for (lo, hi) in crate::blocks::select_boxes(hit.id, |d| voxels.at(hit.block + IVec3::from(crate::blocks::SIDES[d]))) {
            let (lo, hi) = (lo - Vec3::splat(0.002), hi + Vec3::splat(0.002));
            gizmos.cube(Transform::from_translation(hit.block.as_vec3() + (lo + hi) / 2.0).with_scale(hi - lo), color);
        }
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::guide_wheel;

    #[test]
    fn the_wheel_stops_at_both_ends_of_the_guides_squares() {
        // 20 squares, 6 to a row
        assert_eq!(guide_wheel(0, 0, 20, 6, 1), 6);
        assert_eq!(guide_wheel(18, 12, 20, 6, 1), 19, "past the last square stays on it");
        assert_eq!(guide_wheel(19, 12, 20, 6, 1), 19);
        assert_eq!(guide_wheel(3, 0, 20, 6, -1), 0);
        // from the search (past the squares) it goes on from the first row drawn
        assert_eq!(guide_wheel(22, 12, 20, 6, 1), 18);
        assert_eq!(guide_wheel(22, 12, 20, 6, -1), 6);
    }
}

#[cfg(test)]
mod search_tests {
    use super::{guide_things, types_into_search, Screen, Search};
    use crate::items;

    #[test]
    fn a_search_matches_words_anywhere_in_a_name() {
        let all = guide_things("");
        assert!(!all.is_empty());
        let oak = guide_things("OAK");
        assert!(!oak.is_empty() && oak.len() < all.len());
        assert!(oak.iter().all(|&t| items::name(t).to_lowercase().contains("oak")));
        assert!(guide_things("zzzqqq").is_empty());
    }

    #[test]
    fn at_a_creation_picks_what_it_made() {
        // the game's own things are Potluck's; nothing the game makes is a stranger's
        let own = guide_things("@potluck");
        // tests share a process, so other tests' made blocks and items may be about: count the game's own
        let game = |t: &&crate::items::Thing| crate::items::block(**t).is_none_or(|b| !crate::blocks::is_made(b)) && **t < crate::items::FIRST_MADE_ITEM;
        let all = guide_things("");
        assert_eq!(own.iter().filter(game).count(), all.iter().filter(game).count(), "everything the game itself makes is Potluck's");
        assert!(guide_things("@nobody-makes-this").is_empty());
        let s = Search::new("@potluck stone");
        assert!(s.on());
        assert!(s.matches_name("Stone") && !s.matches_name("Dirt"));
    }

    #[test]
    fn interact_key_is_not_typed_into_the_item_search() {
        // F ("Put one in", "Make all") acts on the square; it isn't the first letter of a search
        assert!(!types_into_search(&Screen::Backpack, false, true, "f"));
        assert!(!types_into_search(&Screen::Chest, false, true, "f"));
        // other letters still start a search, digits and the closing key don't
        assert!(types_into_search(&Screen::Backpack, false, false, "s"));
        assert!(!types_into_search(&Screen::Backpack, true, false, "e"));
        assert!(!types_into_search(&Screen::Backpack, false, false, "3"));
        assert!(!types_into_search(&Screen::Pause, false, false, "s"));
    }
}
