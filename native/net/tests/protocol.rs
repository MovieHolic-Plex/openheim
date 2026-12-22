//! Notices when a message changed shape but `PROTOCOL` did not: older games would misread the new server.
use glam::{Vec2, Vec3};
use openheim_core::{content::Content, creatures::{Arrow, Creature, Missile, Mood, Ring}, inventory::Stack, sim::*, terrain::Prop};
use openheim_net::{Built, Change, Frame, Info, No, Other, Own, PROTOCOL, Step, ToClient, ToServer, Word, World};
use std::{path::Path, sync::Arc};

#[test]
fn a_new_shape_needs_a_new_number() {
    let v = Vec3::new(1.0, 2.0, 3.0);
    let s = String::from("x");
    let slots = vec![None, Some(Stack { item: s.clone(), n: 300 })];
    let mut player = Sim::new(1, Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap())).player;
    player.pos = v;
    player.meals.push(Meal { item: s.clone(), left: 1.0 });
    let input = Input { walk: Vec2::ONE, cam_yaw: 1.0, sprint: true, jump: false, dodge: true, attack: false, block: true, interact: false, aim: Some((v, v)), place: true, dismantle: false, free: true };
    let requests = [Request::Use(1), Request::Craft(s.clone()), Request::Throw(2), Request::Shift(3, 4), Request::Stow(5), Request::CloseChest, Request::Trade(6)];
    let to_server: Vec<ToServer> = [ToServer::Ask, ToServer::Join { key: s.clone(), name: s.clone(), password: s.clone(), content: 300 }, ToServer::Steps(vec![Step { seq: 300, dt: 1.0, input, glide: true, selected: 3 }]), ToServer::Build { kind: s.clone(), yaw: 1.0 }, ToServer::Say(s.clone())].into_iter().chain(requests.into_iter().map(ToServer::Do)).collect();

    let built = Built { id: 300, kind: s.clone(), pos: v, yaw: 1.0, hp: 2.0, support: 3.0, open: true, owner: 300, born: 1.0 };
    let id = (-1, 300, 7);
    let refusals = [Refusal::NoStation(s.clone()), Refusal::NoMaterials, Refusal::TooFar, Refusal::Unsupported, Refusal::Occupied, Refusal::NotYours, Refusal::Sacred];
    let mut events = vec![Event::Chop { at: v }, Event::WrongTool { tool: s.clone() }, Event::TreeLanded { from: v, to: v }, Event::Hurt(1.0), Event::Picked { item: s.clone(), n: 300 }, Event::Gathered { at: v }, Event::Crafted { item: s.clone() }, Event::Ate, Event::Full, Event::NoRoom, Event::Built { at: v }, Event::Dismantled { at: v }, Event::Collapsed { at: v, n: 300 }, Event::OpenChest, Event::OpenCraft, Event::SpawnSet, Event::Slept, Event::LieDown, Event::NeedsRoof, Event::Died, Event::HitCreature { at: v, amount: 1.0 }, Event::Killed { kind: s.clone(), at: v }, Event::Swung, Event::Shot, Event::Blocked { perfect: true }, Event::Bell { at: v }, Event::Stomp { at: v }, Event::Arrived(s.clone()), Event::Left(s.clone()), Event::Dug { at: v, up: true }, Event::Blast { at: v, r: 1.0 }, Event::Split { at: v }, Event::Smashed { at: v }, Event::Spat { at: v }, Event::OpenTalk, Event::Traded { item: s.clone() }, Event::Marked, Event::Cold];
    events.extend(refusals.into_iter().map(Event::Refused));
    let frame = Frame {
        tick: 300, time: 1.0, own: Own { ack: 300, player: player.clone(), asleep: true, chest: Some((1, slots.clone())), bag: Some(slots), rights: Some(vec![300]), events: events.clone(), talk: Some(300), mark: Some(v) },
        others: vec![Other { id: 1, name: s.clone(), player, held: Some(s.clone()), shield: None }],
        changes: vec![Change::Piece(built.clone()), Change::Lost(1), Change::Gone(id), Change::Regrown(id), Change::Stump(id), Change::Cleared(id), Change::Ground(vec![((-300, 7), -300)])], drops: None, logs: None,
        creatures: [Mood::Idle, Mood::Flee, Mood::Chase].map(|mood| Creature { id: 300, kind: s.clone(), pos: v, mood, attack: Some(1), ..Creature::default() }).into(),
        rings: vec![Ring { pos: v, r: 1.0, damage: 2.0, hit: vec![1] }], arrows: [Missile::Arrow, Missile::FireArrow, Missile::Spit, Missile::Ember, Missile::Firepot].map(|kind| Arrow { kind, by: String::new(), pos: v, vel: v, damage: 1.0, stuck: true, life: 2.0 }).into(),
        falling: vec![], events,
    };
    let prop = Prop { id, kind: s.clone(), pos: v, yaw: 1.0, scale: 2.0 };
    let words = [Word::Said { id: 300, name: s.clone(), text: s.clone() }, Word::Here(vec![(300, s.clone())]), Word::Mark(s.clone()), Word::Kicked(s.clone()), Word::Banned(s.clone()), Word::Unbanned(s.clone()), Word::Bans(vec![s.clone()]), Word::Trusted(vec![s.clone()]), Word::TrustedBy(s.clone()), Word::Builder(Some(s.clone())), Word::Nobody(s.clone()), Word::NotAdmin, Word::Unknown, Word::TooFast];
    let mut to_client = vec![ToClient::Info(Info { name: s.clone(), players: 300, most: 4, locked: true }), ToClient::Refused(No::Full), ToClient::Refused(No::WrongPassword), ToClient::Refused(No::Kicked), ToClient::Refused(No::Banned), ToClient::Content(vec![1, 2]), ToClient::World(World { you: 1, name: s, seed: -300, pieces: vec![built], gone: vec![id], stumps: vec![id], ground: vec![((1, -300), 300)] }), ToClient::Frame(Box::new(frame)), ToClient::Restarting];
    to_client.extend(words.map(ToClient::Word));

    let bytes = postcard::to_stdvec(&(to_server, to_client, prop)).unwrap();
    let print = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    assert_eq!((PROTOCOL, format!("{print:016x}").as_str()), (4, "7eb28dbc79ba2d07"), "messages changed shape: raise PROTOCOL in net/src/lib.rs, then write the new pair here");
}
