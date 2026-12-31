# A race of two over a direct connection: plan

Backlog row 871, written 28 December 2026. Steps 1 to 4 are built and work without a window (F2149): `net_message.rs`, `net_link.rs`, `net_session.rs` and the probe `grid-net-race`. The first stage of step 5, the race in the game itself, is built too (F2148, section 8), with damage, gears and names since 29 December (F2145). The plan continues the remote car of row 870 (`crates/grid-tools/src/remote_car.rs`) and follows the original's principle ([NET_CAR_STATE.md](NET_CAR_STATE.md)): **every program decides about its own car and shows the others where they should be now.** Finding players (row 872) comes later and uses the same race part.

## 1. What the first version does

Two players, two programs, one address typed in or given on the command line. Same route, same field of two cars, one race of a few laps, a common start, results. No lobby, no relay, no AI cars, no spectators, no reconnect.

## 2. Transport and messages

- **UDP** from the standard library (`std::net::UdpSocket`, non-blocking, read once per tick). No new dependency.
- One player hosts, the other joins. The host only hands out numbers and the start time; it does not compute the race.
- The other side of a home router is out of scope: the first version works in one network or with a forwarded port.

Fixed sizes, little-endian, a 4-byte mark and a version in front:

| Message | Content | Sent |
|---|---|---|
| Hello / Welcome | protocol version, program version, hash of the content rules (below), name, car, livery | repeated until answered |
| Ready / Start | loaded; common start time | repeated until answered |
| Ping / Pong | own time, returned time | 2 per second, 10 in the first second |
| Car | up to four states: tick, position, orientation, velocities, controls, flags | 20 per second (30 is a little better, 10 clearly worse) |
| Condition | what is broken on the sender's car (section 5) | 4 per second, and at once when a part, wheel or tyre changes |
| Event | numbered: finish time, retired, leave | repeated until confirmed |

- A state needs 41 bytes: tick 4, position 3 × 4, orientation 4 × 2, velocities 6 × 2, steering 2, throttle, brake and one byte for flags and gear, 1 each. With the headers of UDP and IP and three states per message about 3.3 kB/s to each player. The original packs harder (17 bytes); a race of two does not need it.
- Every Car message repeats the two states sent before it: 134 bytes. It helps only a little (about 0.25 instead of 0.28 m at 95 % with 15 % loss), because a repeated state is old by then.
- **Nothing from the network is trusted.** Every length, number and range is checked; a value that is not finite or lies outside the route's box drops the message. Unknown messages are ignored. The reader gets its own tests with cut and random bytes.

**Content rules:** the two programs need the same physics for a car, or the copy pulls against its owner. Compared at Hello: route, car model and its data files, simulation version, damage option. A difference is shown in plain words and ends the attempt. Equal results on every system are **not** needed.

## 3. One clock

- Race time is the host's. A client measures the offset with Ping and Pong and trusts the answers with the shortest round trip; it moves its own offset slowly, never in jumps during the race.
- Start: the host names a moment about 3 s ahead when both are ready. The lights run from it. Each program ticks its race so that tick 0 falls on that moment.
- **A program that falls behind must catch up.** Today the race slows down when a frame needs more than 4 ticks (`catch_up.rs`, F544). Online the game's clock runs up to four times as fast until the race is on time again, in steps of at most 8 ticks a frame: a frame a whole second on took the renderer 1 to 2 s, and the race fell further behind. A program that stays more than 2 s behind for 3 s leaves the race (`net_link::Pace`); a stop that it makes up is forgiven.
- No pause, no flashback, no restart. The pause menu opens over the running race.

## 4. The remote car in the game

In `drive_tick` (`crates/grid-app/src/drive_tick.rs`) every car after the player's gets its controls from its AI driver. For a remote car the receiver supplies them instead, and `remote_car::follow` runs before the world's tick. The rest (sound, lamps, smoke, contacts, name tag) works because it is an ordinary car.

- **Controls:** the copy gets the owner's real pedals, gear direction and steering class, not the original's token pedals. This halves the error (F2147).
- **Silence:** after 0.5 s without states the AI driver takes the car, as the original seems to do. It must follow the race all the time without driving, else it starts blind and the copy ends up 100 m away. After 10 s, or after Leave, the player counts as retired and the AI brings the car round or it is taken off the track.
- **After a jump** the car passes through others until it is clear (`set_ghost`, `overlaps_other_car`).
- **Resets:** the owner's reset arrives as a jump; the ghost rule covers it.
- **Laps and places:** a finish time comes from the car's owner as an Event. Places during the race come from the local world, so they can differ for a moment. The results use only the owners' times.

**Its front wheels** are drawn at the steering as received, 24 ms behind the newest state, held after it (`Remote::show_steering`, F2146). Carried on like the place, they overshot every quick movement: up to 61 degrees between two pictures, now at most 9, as in the owner's game; 99 % of a quick catch is left. The simulated wheels are unchanged.

## 5. Damage

**What is broken on a car, its owner alone decides** (F2145, `source_vehicle/condition.rs`). The owner sends the whole condition again and again, so a lost message needs no answer and the newest one is always enough: the 18 damage levels, the handling status, flat tyres, lost wheels and the state of every part (attached, hanging, gone).

- **The copy takes no loss of its own.** Contacts in the receiver's world still dent it, but its levels, parts, wheels and tyres change only by the owner's message. The one exception is a joint that breaks in the receiver's world: its hanging part falls off there and hangs again with the next message.
- **The shape of dents can differ** between the two screens, because every program computes them from its own contacts. The original sends the owner's shape as well (0x70D0E0); that is a later step.
- **Both sides need the same damage option.** It is compared at Hello. With damage, both cars get gain 2.0, and hits on the body count 0.75, as the original sets it for a network session (0x6572D0, [MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md) section 3).

## 6. Steps

| Step | Result | Test |
|---|---|---|
| 1 (done) | `net_message.rs`: writing and reading the messages | round trip, cut and random bytes |
| 2 (done) | `net_link.rs`: meeting, clock from Ping and Pong, common start, events that must arrive | simulated delay, one-sided delay, drift |
| 3 (done) | the probe of row 870 over two real sockets on one PC | same errors as with the simulated line |
| 4 (done) | two headless programs race a lap with AI drivers | both report the same finish times and order |
| 5 (first stage done) | grid-app with `--online-host` and `--online-join`, off by default | two windows on one PC (done); Windows and Linux over a real line (done, F2143) |
| 6 | two people | the owner's opinion: does the other car look and feel right |

Steps 1 to 4 need no change to the game itself. Section 8 says what step 5 changed.

## 7. Open questions

- **Contact.** After a contact the copy's place and speed wait for states from after it, while its turning follows the old ones (`AfterContact::Turning`). A push from behind is then as strong as in one world (0.98 to 1.02 at 20 to 100 ms; 1.3 to 1.7 with the original's plain rule, F2143). `GRID_ONLINE_CONTACT=plain|fresh|soft` picks another rule; people still have to judge the feel in step 6.
- **Delay.** The figures of row 870 suggest up to 100 ms one way for a race with contacts. At 200 ms cars in a contact are up to 1.5 m apart at 95 %, so the first version shows the delay before the start and warns above 100 ms.
- Drafting: the slipstream works from the copy's place, so an error along the road changes it a little.

## 8. The race in the game (step 5, first stage)

Two copies of the game, started from the command line with the same route, car and number of laps:

```
grid-app --drive --time-trial-laps 1 --body-contacts derive --body-events derive --online-host 127.0.0.1:45000
grid-app --drive --time-trial-laps 1 --body-contacts derive --body-events derive --online-join 127.0.0.1:45000
```

- **Any address of one computer** can be called; `127.0.0.1` stays on this machine. The second copy on one machine needs its own `--data-dir`.
- **One switch:** `Opponents::online` is `None` in every other race. Everything else is in `crates/grid-app/src/online.rs`; `drive_tick.rs` asks for it at a few places.
- **Each player is car 0 of the own game,** so camera, instruments, sound and results need nothing new. The other player is car 1. The host starts from the first grid slot.
- **Start:** both meet, load, and the race waits before its first tick until the common moment. The lights follow from the ticks.
- **Clock:** a system that exists only online steers the speed of the game's clock, so that the ticks stay on the common race time.
- **The other car** gets its owner's pedals and is pulled towards its owner's place. Its owner's driving aids are used; with a manual gearbox it is also always in its owner's gear. An automatic gearbox shifts by itself.
- **Results:** a finish or retirement of the other car comes from its owner alone, never from the local world or as an estimate.
- **The menu** opens over the running race with the pedals released. A restart is refused, and neither the key hint nor the results or the wreck screen offers it; flashbacks are off.
- **Name:** both sides send `[game] player_name`; without one the car is called "Other player". Invisible characters are removed.
- **Damage** is on with `--deformation derive` on both sides (section 5).
- **Paint and number:** the other car wears its owner's livery, hero livery or team livery ([TEAM_LIVERY.md](TEAM_LIVERY.md)) and the number it has in its owner's game, even if both cars then have the same one (F2144). They are sent as a short text; a mod's livery stays at home and shows as 00. Because the paint is part of the loaded scene, both programs meet before they load and are silent while loading; the clock is measured anew afterwards.
- **Out of the race:** the reason (wrecked, retired, stopped, disqualified) travels too, so both sides record the same one. The results table shows DNF for each.
- **Off for now:** different cars, AI cars.
- **Test:** `tools/online_game_race.py` starts both games with the AI at the wheel and compares them. `GRID_ONLINE_LINE=DELAY,JITTER,LOSS[;burst=...][;jump=...][;twice=...]` makes a line worse (`net_line.rs`, F2143), `GRID_ONLINE_CONTACT=plain|fresh|soft` picks another rule after a contact, `GRID_ONLINE_TRACE=local/...` writes the places of both cars.

## 9. The menu (F2150)

Owner, 2026-12-30: the first version joins by address, stands in Race Day, the host chooses track and laps, and both drive the same car. Short codes and an own car for each player come later (rows 1044 and 1036).

- **Two entries of Race Day's Discipline row** (`crates/grid-app/src/race_for_two.rs`), not on phones yet, where nothing types an address:
  - *Host a Race for Two*: car, livery, track and laps as in any race. Continue opens Race Options with this computer's address, the other player, Driver Assists and Go To Race. The game listens (UDP, port 45000) only while this page is open.
  - *Join a Race for Two*: the player types the host's address, `A.B.C.D` or `A.B.C.D:PORT`, and presses Continue. The page then shows the host's car, track and laps; the livery is the player's own choice.
- **The race starts when both have pressed Go To Race.** Back takes the word back.
- **The room before the race** (`grid_tools::net_lobby`) has two messages: Ask (name, ready) ten times a second, and Offer (the race, name, ready) as its answer. The first player in stays; nobody else gets an answer then. Three seconds of silence end the visit. Then both leave the room, and the race's own connection of section 2 meets again on the same port and compares the files.
- **If that fails** (other files, or nobody within a minute), the game returns to the page and says why.
- **Hostile packets.** Anybody can write to an open port, so:
  - The socket exists only while a player hosts or joins (a test walks through every other page).
  - A caller first gets a number that only the owner of its address can send back (`Message::Check`). Until then one question gets at most one answer, and never a longer one: Hello and Ask are always filled up to 640 bytes. With a player in the room, others get no answer, and in the race only that player's computer may join.
  - Every length and range is checked before use; the largest list a message can ask for has 64 entries. Tests feed random, cut and changed messages for seconds into rooms and connections in every state.
  - The peer never names a file or a command. Car and track must be in this game's own lists, a livery is a number below 100, a team pattern a plain file name of the game's pattern folder, and names lose invisible characters.
- **Another version or other files** end with the reason on the page: another version of the messages, another version of DRIG, or other files of the car or the route.
- **For players:** [ONLINE_RACE.md](ONLINE_RACE.md).
- **Damage** is on or off as the host's `[assists] damage` says.
- **Reach:** the same network, a VPN, or a router that passes the port on. The page shows the address in the own network; it is looked up without sending anything.
- **Checks on one machine:** `GRID_ONLINE_HERE=127.0.0.1:PORT` keeps the host on this machine; `tools/online_game_race.py ... --menu SECONDS` drives both menus and the race.

## 10. A touch that only one game saw (F2142)

Each game works out a contact between its own car, where it is, and a copy of the other one, where it probably is. The copy stands 0.1 to 0.3 m off its owner's car, about as much as the gap that decides whether two cars touch at all. So a light touch can happen in one game only.

### How often, and how hard

Staged touches in the two-world probe (`grid-remote-car`, about 100 of each kind), without those where a car also hit a wall:

| Touch | 34 ms round trip | 100 ms | 200 ms |
|---|---|---|---|
| grazing, sideways at 0.6 m/s | 7 of 96 in one game only | 15 of 95 | 9 of 98 |
| side, 2 m/s | 1 of 78 | 5 of 84 | 12 of 91 |
| turned in at 5 m/s | 2 of 82 | 4 of 81 | 2 of 89 |
| from behind, 5 m/s faster | 0 of 81 | 0 of 81 | 4 of 81 |

- **They are light:** the contact itself changes the speed of the car that feels it by 0.02 to 2 m/s up to 100 ms (3 m/s at 200 ms). More than half of them would not have happened in one common world.
- **No strong hit was missed.** The missed ones of the car that turns in at 5 m/s were glancing, with a push of at most 1.1 m/s up to 100 ms. Where both games see a contact, the two pushes differ about as much as in one common world.
- An older note said 1 to 6.6 m/s. That was the speed half a second later: the push turns the car a little, and tyres, driver and sometimes a wall do the rest.

### What open games do

Read on 2026-12-31; ideas only, no code taken.

| Game (licence, commit) | Contact between two players |
|---|---|
| SuperTuxKart (GPL-3.0-or-later, `edc2278e`): `rewind_manager.cpp`, `kart_rewinder.cpp`, `physics.cpp` | The server's world decides. Its states arrive late, so each game goes back to that moment, takes the state and works out all ticks since then again; the difference is drawn as a slide. A contact of two karts is a sideways push of limited size for both, and what is left of it is part of the state. |
| Stunt Rally 3 (GPL-3.0, `8d5b2fa9`): `car.cpp`, `UpdateCarState` | Like DRIG so far: every player owns a car, the copy takes the velocities that arrive and 5 % of the error in place, and is put there beyond 3 m. Nothing is said about contacts, so they can be one-sided. |
| Speed Dreams (GPL-2.0-or-later, branch `main`): `racenetwork.cpp` | The same: the copy is put at the state that arrives and driven on from there to the present. Only the damage is told. |

### Ways for DRIG

| Way | What the player gets | Price |
|---|---|---|
| A. Each game tells the other how hard its contact pushed the copy; a game that saw no contact gives its own car that push | The own contact is felt at once, as now. A touch that only the other game saw comes one line delay late (17 to 100 ms) | One small message during a contact, no work in the simulation. A touch that one common world would not have had now counts for both |
| B. The **host's** contact counts | Both always feel the same | The guest feels every contact late, or feels it and then has it taken back; unfair to the guest |
| C. Go **back in time**: when the other car's states arrive, take the world of that moment and work out the ticks since then again | The nearest to one common world; still not equal, because both games go on guessing the newest ticks | The whole world has to be saved every tick, and 3 to 8 ticks worked out again 20 times a second, on every computer; every sound, spark and broken part of those ticks must be undone |

A is built: `contact_share.rs`, message `Contact`. It is on in every race for two since the owner saw the films (31 December 2026). It is part of the terms both games compare when they meet; `GRID_ONLINE_SHARE=0` turns it off for comparisons, in both games, otherwise they refuse each other.

- A game adds up what the solved contact impulses do to the copy (without the friction between the cars) and tells the total of the contact so far, every other tick and for 0.2 s after it. A lost message costs nothing, the next one has everything.
- The receiver waits 5 ticks (0.08 s) after the contact began over there. If its own world has seen a contact within 0.3 s of it, nothing happens; its own car has its push already. If not, the car gets the told push.
- **A light touch stays light.** The push is never more than the speed at which the two cars met in the receiver's own world allows (0.75 of it, 1 m/s per rad/s of turning, and 0.3 m/s), and never more than 3 m/s and 1 rad/s. It counts only while the two cars are within 8 m of each other and up to 0.5 s after the contact.
- **Result** in the same staged touches: the car that felt nothing now changes its speed by 0.1 to 0.9 m/s (median per kind, up to 100 ms; most 1.3), 0.26 s after the touch. The grazing touches at 100 ms become more even (90 % of the differences within 2.2 m/s instead of 2.7). Touches that both games saw keep their strength, and no light touch got stronger than it could already be without the rule.
- **It is heard and seen.** The message also carries the point of the touch. For the one tick in which the push is given, `MultiRuntime::show_touch` lists it as a contact of both cars, so the collision sound, sparks, the force of the wheel and the spectators answer to it as to any other.
- **Not covered:** such a touch does no damage (row 1039).

Two things were tried and dropped. Giving the difference of both pushes also when both games saw the contact made hard hits worse (0.4 instead of 0.2 m/s off one common world). Trimming the own contact to what the speeds allow, for a copy that stands too deep in the own car, changed almost nothing: 0.3 s after a touch the figures were the same.
