//! The conversation floor (ADR 2.12.26k): AC1–AC9.

use serde_json::{Number, Value};

use crate::floor::{
    Bid, Floor, FloorError, ParticipantId, Role, Seat, SeatView, Utterance, arbitrate, bid, join, leave, record, view_for,
};
use crate::limits::MAX_SEATS;
use crate::{Disposition, NpcProfile};

fn id(s: &str) -> ParticipantId {
    ParticipantId::new(s)
}

fn npc(name: &str, initiative: u8) -> Seat {
    Seat { id: id(name), role: Role::Npc, initiative, last_spoke: None, joined: 0 }
}

fn table(seats: Vec<Seat>) -> Floor {
    seats.into_iter().fold(Floor::default(), |f, s| join(&f, s).unwrap())
}

fn view(role: Role, initiative: u8, addressed_me: bool, spoke_last: bool, turns_since_spoke: u32) -> SeatView {
    SeatView { role, initiative, addressed_me, spoke_last, turns_since_spoke, others: 2 }
}

/// Every seat's table bid, in seat order.
fn bids(floor: &Floor) -> Vec<(ParticipantId, Bid)> {
    floor.seats.iter().map(|s| (s.id.clone(), bid(&view_for(floor, &s.id).unwrap()))).collect()
}

fn say(floor: &Floor, speaker: &str, addressed: Option<&str>) -> Floor {
    record(floor, &Utterance { speaker: id(speaker), addressed: addressed.map(id) }).unwrap()
}

// 2.12.26k AC1
#[test]
fn bid_follows_its_table() {
    let urge = |v: SeatView| bid(&v).urge;
    assert_eq!(urge(view(Role::Player, 100, true, false, 9)), 0, "a player seat");
    assert_eq!(urge(view(Role::Npc, 100, true, true, 0)), 0, "spoke last, addressed, others present");
    assert_eq!(urge(SeatView { others: 0, ..view(Role::Npc, 40, false, true, 0) }), 21, "spoke last, alone");
    assert_eq!(urge(view(Role::Npc, 0, true, false, 50)), 99, "addressed");
    assert_eq!(urge(view(Role::Npc, 0, false, false, 0)), 1, "always at least 1");
    assert_eq!(urge(view(Role::Npc, 51, false, false, 0)), 26);
    assert_eq!(urge(view(Role::Npc, 51, false, false, 3)), 56);
    assert_eq!(urge(view(Role::Npc, 100, false, false, 5)), 95, "capped");
    assert_eq!(urge(view(Role::Npc, 100, false, false, u32::MAX)), 95, "no overflow");
    assert_eq!(Bid::claim().urge, 100);
}

// 2.12.26k AC2
#[test]
fn arbitrate_tie_breaks_in_order() {
    let mut f = table(vec![npc("a", 0), npc("b", 0), npc("c", 0)]);
    let tie = |ids: &[&str]| ids.iter().map(|s| (id(s), Bid { urge: 10 })).collect::<Vec<_>>();
    // Same silence, same join: the lower id.
    assert_eq!(arbitrate(&f, &tie(&["c", "b", "a"])), Some(id("a")));
    // a spoke at 0, b at 1: c is silent longest (2), then a (1), then b (0).
    f = say(&say(&f, "a", None), "b", None);
    assert_eq!(arbitrate(&f, &tie(&["a", "b", "c"])), Some(id("c")));
    assert_eq!(arbitrate(&f, &tie(&["a", "b"])), Some(id("a")));
    // Same silence, different join: the earlier joiner, though its id is higher.
    // z joined at 0 and spoke at 0; x joined at 1 and never spoke: both silent 2 at turn 3.
    let seats = vec![Seat { last_spoke: Some(0), ..npc("z", 0) }, Seat { joined: 1, ..npc("x", 0) }];
    let g = Floor { turn: 3, seats, ..Floor::default() };
    assert_eq!(view_for(&g, &id("z")).unwrap().turns_since_spoke, 2);
    assert_eq!(view_for(&g, &id("x")).unwrap().turns_since_spoke, 2);
    assert_eq!(arbitrate(&g, &tie(&["x", "z"])), Some(id("z")), "joined earlier wins over the lower id");
    // The higher urge beats every tie-break.
    assert_eq!(arbitrate(&f, &[(id("b"), Bid { urge: 11 }), (id("c"), Bid { urge: 10 })]), Some(id("b")));
    // Every urge 0: nobody.
    assert_eq!(arbitrate(&f, &[(id("a"), Bid { urge: 0 }), (id("c"), Bid { urge: 0 })]), None);
    assert_eq!(arbitrate(&f, &[]), None);
}

/// 200 unaddressed lines over four NPCs: nobody twice running, everyone in every 8.
fn assert_shares(initiatives: [u8; 4]) {
    let names = ["n0", "n1", "n2", "n3"];
    let mut f = table(names.iter().zip(initiatives).map(|(n, i)| npc(n, i)).collect());
    let mut last_line: [Option<u32>; 4] = [None; 4];
    let mut previous: Option<ParticipantId> = None;
    for line in 0..200u32 {
        let speaker = arbitrate(&f, &bids(&f)).expect("four NPCs always have a speaker");
        assert_ne!(Some(&speaker), previous.as_ref(), "{initiatives:?}: twice running at {line}");
        let who = names.iter().position(|n| *n == speaker.as_str()).unwrap();
        last_line[who] = Some(line);
        if line >= 7 {
            for (n, at) in last_line.iter().enumerate() {
                assert!(at.is_some_and(|at| at + 7 >= line), "{initiatives:?}: {} silent for 8 lines at {line}", names[n]);
            }
        }
        f = say(&f, speaker.as_str(), None);
        previous = Some(speaker);
    }
}

// 2.12.26k AC3
#[test]
fn four_members_share_the_floor() {
    assert_shares([100, 100, 100, 0]);
    let levels = [0u8, 50, 100];
    for a in levels {
        for b in levels {
            for c in levels {
                for d in levels {
                    assert_shares([a, b, c, d]);
                }
            }
        }
    }
}

// 2.12.26k AC4
#[test]
fn addressee_answers_and_claim_wins() {
    let claimed = |f: &Floor| {
        let mut all = bids(f);
        all[0].1 = Bid::claim(); // seat 0 is the player's
        all
    };
    let f = table(vec![Seat::player(), npc("a", 100), npc("b", 0), npc("c", 100)]);
    // a addresses c: c answers when nobody claims, the player's claim wins otherwise.
    let f = say(&f, "a", Some("c"));
    assert_eq!(arbitrate(&f, &bids(&f)), Some(id("c")), "the addressee answers");
    assert_eq!(arbitrate(&f, &claimed(&f)), Some(id("player")), "the claim beats the addressee");
    // The player spoke recently; b, addressed, has been silent longer.
    let g = say(&say(&f, "player", None), "a", Some("b"));
    assert!(view_for(&g, &id("b")).unwrap().turns_since_spoke > view_for(&g, &id("player")).unwrap().turns_since_spoke);
    assert_eq!(arbitrate(&g, &bids(&g)), Some(id("b")));
    assert_eq!(arbitrate(&g, &claimed(&g)), Some(id("player")), "the claim wins though the addressee is more silent");
}

// 2.12.26k AC5
#[test]
fn record_advances_and_drops_strangers() {
    let f = table(vec![Seat::player(), npc("a", 50), npc("b", 50)]);
    let g = say(&f, "a", Some("b"));
    assert_eq!((g.turn, g.last.clone(), g.addressed.clone()), (1, Some(id("a")), Some(id("b"))));
    assert_eq!(g.seat(&id("a")).unwrap().last_spoke, Some(0));
    let h = say(&g, "b", None);
    assert_eq!((h.turn, h.addressed.clone()), (2, None), "None clears the address");
    assert_eq!(h.seat(&id("b")).unwrap().last_spoke, Some(1));
    assert_eq!(say(&h, "a", Some("ghost")).addressed, None, "an unseated addressee is dropped");
    assert_eq!(say(&h, "a", Some("a")).addressed, None, "a self addressee is dropped");
    let before = h.clone();
    let refused = record(&h, &Utterance { speaker: id("ghost"), addressed: None });
    assert_eq!(refused, Err(FloorError::UnseatedSpeaker(id("ghost"))));
    assert_eq!(h, before, "the caller's floor is unchanged");
}

// 2.12.26k AC6
#[test]
fn join_and_leave_guard_the_table() {
    let f = table(vec![Seat::player(), npc("a", 50)]);
    assert_eq!(join(&f, npc("a", 10)), Err(FloorError::DuplicateSeat(id("a"))));
    assert_eq!(join(&f, npc("player", 10)), Err(FloorError::ReservedId));
    let wrong = Seat { id: id("me"), ..Seat::player() };
    assert_eq!(join(&f, wrong), Err(FloorError::PlayerIdRequired(id("me"))));
    let full = (0..MAX_SEATS - 2).fold(f.clone(), |f, n| join(&f, npc(&format!("n{n}"), 0)).unwrap());
    assert_eq!(full.seats.len(), MAX_SEATS);
    assert_eq!(join(&full, npc("ninth", 0)), Err(FloorError::TableFull));
    // `join` sets `joined` and clears `last_spoke`.
    let g = say(&say(&f, "a", None), "player", None);
    let g = join(&g, Seat { last_spoke: Some(7), joined: 99, ..npc("b", 0) }).unwrap();
    let b = g.seat(&id("b")).unwrap();
    assert_eq!((b.joined, b.last_spoke), (2, None));
    // `leave`: absent id is a no-op; a leaver is cleared from `last` and `addressed`.
    assert_eq!(leave(&g, &id("ghost")), g);
    let h = say(&g, "a", Some("b"));
    let after_b = leave(&h, &id("b"));
    assert_eq!((after_b.addressed.clone(), after_b.last.clone(), after_b.seats.len()), (None, Some(id("a")), 2));
    assert_eq!(leave(&h, &id("a")).last, None);
}

fn profile(initiative: Option<f64>) -> NpcProfile {
    NpcProfile {
        id: "ma_ren".into(),
        name: "Ma Ren".into(),
        persona: None,
        languages: None,
        disposition: initiative
            .map(|i| Disposition { suggestibility: Number::from_f64(0.5).unwrap(), initiative: Number::from_f64(i).unwrap() }),
    }
}

// 2.12.26k AC7
#[test]
fn seat_maps_initiative_once() {
    for (x, want) in [(Some(0.0), 0), (Some(0.29), 29), (Some(0.505), 51), (Some(1.0), 100), (None, 50)] {
        let seat = Seat::npc(&profile(x));
        assert_eq!((seat.initiative, seat.role, seat.id.as_str()), (want, Role::Npc, "ma_ren"), "{x:?}");
    }
    assert_eq!(Seat::player().initiative, 0);
}

// 2.12.26k AC8
#[test]
fn stranger_bids_are_ignored() {
    let f = table(vec![npc("a", 0), npc("b", 0)]);
    assert_eq!(view_for(&f, &id("ghost")), None);
    let with_stranger = [(id("ghost"), Bid::claim()), (id("a"), Bid { urge: 1 })];
    assert_eq!(arbitrate(&f, &with_stranger), Some(id("a")));
    assert_eq!(arbitrate(&f, &[(id("ghost"), Bid::claim())]), None);
    // A second bid from the same id is ignored: the first counts.
    let twice = [(id("a"), Bid { urge: 1 }), (id("b"), Bid { urge: 2 }), (id("a"), Bid { urge: 90 })];
    assert_eq!(arbitrate(&f, &twice), Some(id("b")));
}

/// One `turn` step of the vector: the bids, the arbitration and the record.
fn replay_turn(floor: &Floor, step: &Value, n: usize) -> Floor {
    let mut table_bids = bids(floor);
    let got: serde_json::Map<String, Value> =
        table_bids.iter().map(|(who, b)| (who.as_str().to_string(), Value::from(b.urge))).collect();
    assert_eq!(Value::Object(got), step["bids"], "step {n}: bids");
    let claims: Vec<ParticipantId> = serde_json::from_value(step["claims"].clone()).unwrap();
    for (_, b) in table_bids.iter_mut().filter(|(who, _)| claims.contains(who)) {
        *b = Bid::claim();
    }
    let speaker: Option<ParticipantId> = serde_json::from_value(step["speaker"].clone()).unwrap();
    assert_eq!(arbitrate(floor, &table_bids), speaker, "step {n}: speaker");
    match speaker {
        Some(speaker) => {
            let addressed = serde_json::from_value(step["addressed"].clone()).unwrap();
            record(floor, &Utterance { speaker, addressed }).unwrap()
        }
        None => floor.clone(),
    }
}

// 2.12.26k AC9
#[test]
fn floor_vector_replays() {
    let all: Value = serde_json::from_str(&super::builder_tests::vector("floor-turns.json")).unwrap();
    let mut floor = Floor::default();
    let mut turns = 0;
    for (n, step) in all["steps"].as_array().unwrap().iter().enumerate() {
        floor = match step["op"].as_str().unwrap() {
            "join" => join(&floor, serde_json::from_value(step["seat"].clone()).unwrap()).unwrap(),
            "leave" => leave(&floor, &serde_json::from_value(step["id"].clone()).unwrap()),
            "turn" => {
                turns += 1;
                replay_turn(&floor, step, n)
            }
            other => panic!("step {n}: unknown op {other}"),
        };
        if let Some(want) = step.get("floor") {
            assert_eq!(floor, serde_json::from_value::<Floor>(want.clone()).unwrap(), "step {n}: floor");
            assert_eq!(serde_json::to_value(&floor).unwrap(), *want, "step {n}: floor round-trips");
        }
    }
    assert_eq!(turns, 7);
}
