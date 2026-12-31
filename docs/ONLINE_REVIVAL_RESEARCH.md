# Online play for the GRID games: revival projects and what DRIG could do

Which projects bring back online play for Race Driver: GRID (2008) and the other Codemasters games, how the original's online worked, and which ways are open to DRIG. Research for [row 737](FIDELITY_BACKLOG.md); no engine code. All web pages were read on 27 December 2026.

Marks: **[S]** seen in code, on a running site or in release data; **[C]** a claim by the project, a wiki or a player; **[D]** read in the disassembly or strings of the research copy (GRID 1.3.0.0; the game was not run); **[I]** interpretation.

Nobody was contacted, no account was made, no third-party program was run and no game server was contacted. Only public web pages, GitHub/GitLab metadata and source text were read.

## Summary

- **Online for GRID 2008 is alive.** Three services run replacement servers for the PC version: RaceNet Reloaded, Warehouse and NOBK Online. GameRanger and PS3 Reborn are two further routes. The servers of all five are closed.
- **The original used DemonWare**, with races between the players' own machines (peer to peer). Several open-source DemonWare servers exist; none lists GRID.
- **The original did not run the race in lockstep.** Each machine sends its own car's state, and the others steer and pull their copy of that car towards it. This model does not need equal results on every machine, so it never depended on the difference between our Linux and Windows builds, which is gone since row 885.
- **DRIG already has the two entry points this needs**: one set of controls per car, and a call that places a moving car.
- **Recommendation:** our own race protocol built on the original's correction rule, and an existing community for finding players. Worth contacting: RaceNet Reloaded, AngelWare, Warehouse. The first step needs nobody's permission: a remote car fed with delayed states inside one DRIG process.

## 1. Projects that cover GRID 2008

| Project | Covers | What works | Activity | Licence, language | Contact |
|---|---|---|---|---|---|
| [RaceNet Reloaded](https://racenet.andrewcruz.uk/) (Andrew Cruz) | GRID, GRID 2, GRID Autosport, DiRT Showdown on PC; SEGA's two arcade versions | [S] 795 GRID lap records, laps dated 27 December, one GRID player online when read. [C] Online races, lobbies, bots in empty places, daily events ([PCGamingWiki](https://www.pcgamingwiki.com/wiki/Race_Driver:_Grid)) | Opened 31 October 2026; in daily use | Closed; no source found | E-mail and Discord on the site; [Steam group](https://steamcommunity.com/groups/racenetreloaded) |
| [Warehouse](https://aiwarehouse.xyz/) (Aibot, Halvors) | GRID on PC among many DemonWare games: Transformers, Blur, Guitar Hero, Singularity | [S] GRID is in the redirector's code and build. [C] Works with the Steam version, not with the 8-Ball and Prestige packs ([player guide, June 2025](https://steamcommunity.com/app/12750/discussions/0/595151167064926739/)) | [History](https://aiwarehouse.xyz/history) up to July 2026; redirector commit June 2026 | Server closed. [Redirector](https://github.com/Warehouse-dev/universal-wh-redirector): Rust, no licence (821ac90) | Discord on the site |
| [NOBK Online](https://nobkonline.com/grid/) | GRID on PC, F1 2010, Blur, FIFA, PES and others | [S] Site pages and a closed-test installer. [C] Lobbies, lap boards, ghosts, relay for players behind routers. [C] Touge is left out because it crashes ([how to play](https://nobkonline.com/grid/how-to-play/)) | GRID page added 21 December 2026 ([updates](https://nobkonline.com/updates/)) | Closed; no source found | Address on the site, forum |
| [GameRanger](https://pcgamer.com/grid-pc-servers-saved-by-gameranger) | GRID on PC, hundreds of other games | [C] The most used route: 6-12 players in the evenings, mid-2025 (same player guide) | GRID support since June 2011 | Closed commercial service | Not a partner for integration |
| [PS3 Reborn](https://ps3.world/online) (Halvors) | GRID on PS3 and RPCS3 among about 64 games | [C] Listed; players call it rarely active | 2026 | Closed | Through Warehouse |

Two more pages exist but add nothing: OldServers.com.ar advertises a private network for GRID (its page refused the automated request, so it is unread), and Radmin VPN is a general LAN tunnel.

What these services change on the player's side:

- [S] The Warehouse redirector is a small DLL beside the game. It answers the game's look-ups of `*.demonware.net` names with Warehouse's own hosts. The game itself then speaks its original protocol.
- [C] RaceNet Reloaded installs its own launcher and patch. Its [terms](https://racenet.andrewcruz.uk/legal) describe an anti-cheat that looks for debuggers and changed game code, and say that the launcher adds files from another release of the same game.
- [C] RaceNet Reloaded and NOBK install the DLC packs with their setup. DRIG never ships or links such files, so any cooperation has to stay clear of those downloads.

## 2. Projects for other Codemasters games

GRID 2008 and DiRT (2007) used DemonWare. Later games moved to Games for Windows LIVE, then to Steam plus Codemasters' own web service (RaceNet, called EgoNet inside the games). That service holds events, challenges and leaderboards; it does not carry the race. **Nothing of it is shared with GRID 2008** [I].

| Project | Covers | State | Licence |
|---|---|---|---|
| [EgoNet Revival](https://github.com/Berleis/egonet-revival) (9d2c7d6, 2 November 2026) | DiRT Showdown, DiRT 4, GRID 2, F1 2018 | [S] C# server with installers; 35-77 downloads per current installer. GRID 2: Global Challenge and Rivals | None |
| [grid-autosport-racenet](https://github.com/riukkuu/grid-autosport-racenet) (5ac2a90, 18 December 2026) and [the Showdown version](https://github.com/riukkuu/dirt-showdown-racenet-local) | GRID Autosport, DiRT Showdown | [S] Local server built on EgoNet Revival | GPL-3.0 |
| [egonet-server](https://github.com/ssor0/egonet-server) (2928d04, 9 September 2026) | GRID 2, GRID Autosport, DiRT | [S] Protocol notes and recorded messages, no finished server | None |
| [racenet](https://github.com/heatray/racenet) (fb4297c, November 2025) | GRID 2, Showdown web pages | [S] Research and page copies | None |
| [DirtForever](https://github.com/winrid/dirtforever) (db5c947), [DR3](https://github.com/Agersi/DR3) (65cf41b) | DiRT Rally 2.0 clubs and stage results | [S] Active in December 2026 | None; MIT |
| [XLiveLessNess](https://gitlab.com/GlitchyScripts/xlivelessness) | Games for Windows LIVE titles, DiRT 2 and 3 among them | [C] LAN play through the replaced library | LGPL-2.1 |
| [Dirt-2-Recomp](https://github.com/XITRIX/Dirt-2-Recomp) (c7ff1ac) | DiRT 2 port | [S] Its LIVE part is an offline stub: no online | None |

No project was found for GRID (2019) or GRID Legends. GRID (2019)'s service closed on 19 December 2025 according to [PCGamingWiki](https://www.pcgamingwiki.com/wiki/GRID_(2019)). For GRID Legends, [the press](https://traxion.gg/grid-legends-online-servers-to-shut-down-on-playstation-and-xbox-in-september/) reported a console shutdown in September 2026; the state of the PC version is unclear.

## 3. Open DemonWare servers

None of them names GRID [S: searched in the source], but GRID speaks an early version of the same protocol.

| Project | What it has | Licence, language |
|---|---|---|
| [AngelWare](https://github.com/dead-game-entrepreneurs/angelware) (e9bf2f5, 15 December 2026) | Sign-in, sessions, friends, leaderboards, NAT discovery **with a relay**, for PlayStation 2 games of 2005-2008; written so that further games of any platform can be added; protocol notes per game, including the encrypted channel between players | GPL-3.0, Go |
| [Open BitDemon Emulator](https://github.com/Laupetin/open-bitdemon-emulator) (b5fd699, 25 December 2026) | Library and basic server, mainly for later Call of Duty games | AGPL-3.0, Rust |
| [demonware-protocol](https://github.com/anarqz/demonware-protocol) (fdff05c, 25 December 2026) | Lobby, NAT and relay library; tried with Diablo III only | AGPL-3.0, Rust |
| [OpenPak Demonware](https://github.com/openpak/demonware) (976616e, 22 December 2026) | Diablo III, Crash Team Racing; protocol document | AGPL-3.0, Go |
| [DemonwareEmulator](https://github.com/ahmad009/DemonwareEmulator) (2be9bb1, 2 December 2026) | Call of Duty | None, C# |

AngelWare is the closest match in age, purpose and licence [I].

**May DRIG (GPL-3.0-or-later) use the code?** GPL-3.0, MIT and LGPL-2.1 code: yes, with notices; a build that contains GPL-3.0-only code is itself GPL-3.0-only. AGPL-3.0: may be combined under section 13 of the GPL, and the AGPL part keeps its duty to offer source to network users; running such a server as a separate program avoids the question for DRIG itself. Projects without a licence: the owner's rule of 24 December 2026 allows use with credit, date and commit; asking the author first is the better start for a cooperation. Closed services offer only their network interface, and only with the author's consent.

## 4. How the original's online worked

### 4.1 Service and transport

- [D] `racedriver-pc.live.auth.mmp3.demonware.net` (sign-in) and `racedriver-pc.live.lsg.mmp3.demonware.net` (lobby) are passed with port 3074 in 0x6EC330. PCGamingWiki also gives TCP and UDP 3074.
- [D] Four `stun.*.demonware.net` hosts serve NAT discovery, started from `NeNetworkdw::platformInitStart` (0x8E08E0). The library also holds NAT traversal, UPnP port mapping and a discovery server for LAN games.
- [D] The channel between players is DemonWare's own `bdDTLS` with 3DES, Tiger and HMAC-SHA1 classes. It is not standard DTLS.
- [C] Codemasters closed the PC and PS3 service in June 2011 because "a third party provider" [did not extend the contract](https://pcgamer.com/grid-pc-servers-closed-down-xbox-360-servers-still-going). The Xbox 360 version did not depend on it.

### 4.2 What is shared between players

- [D] The game keeps a tree of replicated `Net...` objects. For the session: state machine (`NetStatePreLobby`, `NetStateWaitLobby`, `NetStateLoading`, `NetStateRacing`, `NetStateResults` and others), race clock, race details, votes, points. For each player (built in 0x7068F0): vehicle and livery, ready state, lap times, progress, damage, nationality, experience, headset, voice. A chat message announces a migrated host.
- [D] `NetPlayerExeChecksum`: every player sends a checksum of the program, and 0x6FF420 reads its own and each player's. **What follows from a difference was not found.**

### 4.3 How a remote car moves

This decides what DRIG can do, so it was read in full. Rates, bits and tables are in [NET_CAR_STATE.md](NET_CAR_STATE.md).

- [D] **Sampling, 0x6EA080.** The sender fills one state from its own car: position (absolute, or relative to a node of the route), orientation as a quaternion clamped to ±1, linear velocity, angular velocity, steering, two flags (brake, and throttle above 0.1), the progress round the route (0 to 1) and the node's index.
- [D] **Applying, 0x6E2A90.** The receiver keeps a real car in its own physics world. It sets the received steering, then corrects the velocities by feedback: with `dt` the step,
  - `v += ((v_received - v) * 15 + position_error * 22.5) * dt`;
  - `w += ((w_received - w) * 15 + rotation_error * 60) * dt`.
  - Vertical position error is treated separately (factor 6). When the car is more than 3.5 m away (12.25 m² in the code), it is put at the received state instead.
- [D] **Prediction, 0x6E8780.** The receiver keeps the last 8 states with their times in milliseconds (0x6E9060). For the present moment it continues the last two: velocity with their acceleration, cut to 36 m/s²; position as the mean of the line through both and the path from the last velocity. It refuses when there are fewer than two states or a gap reaches 500 ms.
- [D] **Packing, 0x6E92B0.** One message carries one time and an entry per player (0x7084D0). Each entry has a detail level: 0 nothing, 1 and 2 only the motion block, 3 and 4 also steering, the two flags and progress, 5 the raw 0x60 bytes. What an entry leaves out keeps its predicted value. 0x7044F0 sets the level for each pair of players by distance: 0 beyond 900 m, 1 beyond 800 m, 2 beyond 700 m, nearer 3 or 4. Near cars are sent 10 times per second, those further than 700 m less often.
- [D] **Damage, 0x70D0E0 and 0x710C50.** The owner of the car packs its deformation (up to 0x32C bytes) and part states (up to 0x20 bytes) and sends them now and then. The receiver holds the update back until its copy of the car is far enough from a reference point [I: the camera], so the player does not see the shape jump.
- [I] So every machine decides about its own car. There is no lockstep and no server that computes the race. Two players can see slightly different contacts.
- [D] **Time and gaps, 0x703490.** The prediction is made for slightly before the present: 10 ms for a moving car, up to 100 ms for one that stands. After a gap of 500 ms the driver object of the car is switched [I: the local AI drives it until states arrive again].
- **Not found:** whether track objects are shared.

## 5. What DRIG has and what is missing

Present [S]:

- `MultiRuntime::tick(&[Controls])` steps all cars in one shared world with one set of controls per car (throttle, brake, steering, handbrake), in fixed 16 ms ticks.
- `MultiRuntime::set_moving_state(car, pose, linear, angular)` puts a car into a moving state. It exists as a diagnostic.
- The physics that corrects a remote car is the original's own, so the constants above should fit [I].

Missing: a transport and message format; a common race clock and a start all agree on; cars without an AI driver that follow received states; damage and lost parts over the network; rules for a player who leaves; lobby screens; protection against bad input from the network. Pausing, flashbacks and restarts need an online rule. The interactive app also slows down when the machine cannot keep up (at most 4 ticks per frame, F544); online it has to catch up with the clock instead.

Different hashes on Linux and Windows (F1382, libm) ruled out lockstep across platforms until row 885 made them equal. **They did not matter for state exchange**: each machine is right about its own car and is corrected for the others.

## 6. The three ways

| | (a) Speak the original's protocol | (b) An existing community's lobby, our race protocol | (c) Everything our own |
|---|---|---|---|
| Result | DRIG and original players in one race | DRIG players find each other where GRID players already are | DRIG players race each other by invitation |
| Missing | DemonWare client with its own encryption; every shared object bit for bit; the session's states; the program checksum | The race protocol of (c), plus a small client for the partner's service | Section 5, plus a rendezvous and relay server |
| Main risks | Our 16 ms physics and the partners' changed game versions differ from the original; needs recordings of real sessions; a mistake disturbs other people's races; anti-cheat | Depends on one author each; closed servers; the service may stop | Few players at the start; the owner pays for and runs a server |
| Size | **Large**; the packing is still unread | **Medium**, after (c)'s race part: the partner side alone is small | **Medium** for a race of two over a direct connection; **large** with lobby, relay and all rules |

(b) and (c) share the same race part, so work on it is not lost whichever partner answers. (a) stays possible later, and the finding in 4.3 helps all three.

## 7. Recommendation

1. **RaceNet Reloaded** first. It is the only service seen with GRID players on the day of this research, and it already has events, clubs, lobbies and lap boards. Possible first exchange: a separate DRIG lap board or lobby list. To settle: its source is closed, its setup carries DLC files, and its anti-cheat belongs to the original program.
2. **AngelWare**, the open one. Its rendezvous and relay fit what (c) needs, its licence fits ours, and GRID support there would give the community a server that anyone can run.
3. **Warehouse**, for knowledge: its authors have run DemonWare games since 2021 and have GRID working.

NOBK Online is a possible fourth, once its GRID test is open. The EgoNet projects do not help GRID 2008.

**First small step, without a partner:** one DRIG process with two worlds. World A drives a car; its states go through a simulated line (for example 20 states a second, 100 ms delay, 5% loss) into world B, which applies the rule of 4.3. Measure the position error and the number of snaps on a lap, alone and in contact. If the car looks right, two processes over UDP on one PC are next, then two players through a rendezvous server.

The owner decides whether the authors are contacted, with which text, and when online work starts. No release waits for it.

## 8. Not verified

- No online race was watched. For RaceNet Reloaded, Warehouse and NOBK, "online races work" rests on their own statements, the wiki and one player guide.
- Player numbers are single readings of public pages.
- The features of RaceNet Reloaded's launcher, lobbies and guides are behind a Steam sign-in and were not read.
- The effect of a different program checksum (section 4), and any comparison of the reading with recorded traffic.
- That GRID's channel between players equals the one AngelWare documents for another game of that time.
