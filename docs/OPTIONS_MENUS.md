# The original's Options menus, for the PC Settings hub

How the original builds its Options menus (screens, item types, entry points, where it saves), so the port's
"PC Settings" hub (FIDELITY_BACKLOG row 423) can follow it (row 434, F1475; owner-endorsed PC Settings
guidance of 2026-12-15, OWNER_QUEUE Q54). Static research only: the decoded front-end state and
flow data, the shipped options XML and existing docs. The original executable was not run. 15 December 2026, Claude Code.

Labels: **[D]** read from shipped data; **[V]** verified in the executable or an earlier doc with
an address; **[I]** interpretation; **AUTHORED** a choice of this port.

## Evidence

| Source | What it gives |
|---|---|
| main checkout `local/screens-re/states.txt` (decoded `system/states.bin`) | screen classes, glyphs, item flows, button prompts (`info_item`) |
| main checkout `local/screens-re/flow.txt` (decoded `system/flow.bin`) | links between the screens and their entry points |
| `system/hardware_settings_options.xml`, `hardware_settings_config.xml` | the PC graphics and sound choices and their defaults |
| `system/ActionMap/*.xml`, `repeatSettings.xml` | menu actions per device; key repeat |
| [GRAPHICS_OPTIONS.md](GRAPHICS_OPTIONS.md), [PAUSE_MENU.md](PAUSE_MENU.md), [CAREER_RESEARCH.md](CAREER_RESEARCH.md) §9.2, [PLATFORMS_AND_INPUT_RESEARCH.md](PLATFORMS_AND_INPUT_RESEARCH.md) | earlier findings with addresses |

Line ranges in `states.txt`: entry states 262–334, autosave and restart 1160–1185, main menu and
`optionsmain` 2463–2614, profile 2615–2641, driving and aids 2932–3055, controller setup
3056–3126, force feedback and advanced controls 3127–3226, OSD 3227–3280, graphics 3281–3408,
sound 3409–3447, bonus 3448–3490, pause settings 7140–7273. In `flow.txt`: `optionsmain` links
3663–3673, profile and driving 3674–4148, OSD, graphics and sound 4149–4289, pause options entry
5165–5239.

## 1. Screens and entry points

- **From the title screen** [D]: the main menu's Options button opens `optionsmain`
  (`ScreenGarageBase`, glyph `menu_6_button`, PC only). Its six buttons:
  - **Profile**: manage and edit the profile.
  - **Driving**: `optionsdrivingentry` picks a menu by device (standard, wheel without force
    feedback, wheel with force feedback) with Driver Aids, Controller Setup (`pc_con_setup`),
    Advanced Controls (wheels) and Force Feedback (force feedback wheels).
  - **OSD**: the HUD items and units.
  - **Graphics**: `pc_gfx_optionsscreen`, with the child screen Advanced
    (`pc_gfx_advanced_settings`).
  - **Sound**: `pc_sound_optionsscreen`.
  - **Bonus**: codes.
- **From the pause menu** [D]: Options (link `settings`) opens a two-, three- or four-button menu
  by device with Sound, OSD, Advanced Controls and Force Feedback only. The pause menu has no
  Graphics, Controller Setup, Driver Aids or Profile; each game mode has its own copy of these
  screens.
- **Career** [D]: no separate options hub; only driver-aids screens before an event.

## 2. Item types

Each screen is an item flow of these behaviours [D]:

| Behaviour | Use | Example |
|---|---|---|
| `IBSelectableSimple` | menu button with a link | `optionsmain` Graphics |
| `IBTextStatic` (`header`, `subheader`, `content`) | titles and section headers | `pc_gfx_screen_title` |
| `IBComboTextSimple` | left/right choice, wraps | OSD lap timer, imperial units |
| `IBSliderDiscreteValueDisplay` | stepped slider, percent or offset display | music volume, steering dead zone, wheel linearity |
| `IBHWConfigBasedCombo`, `IBHWConfigBasedSlider` | values from `hardware_settings_options.xml` | resolution, gamma |
| `disable_on_one_option`, `IBFlaggedEnable` | greyed items | sound acceleration with one choice; force feedback sliders while it is off |
| `IBVisibilityControl` | hidden items | sound output, headset |
| `IBHelpInfo` | help line under the list | `tickertape_controller_*` |
| `IBListSlidingFrame` | scrolling list | Graphics Advanced: 7 of 15 items visible |
| `tab_control`, `IBControllerSetupCustom`, `IBControlSchemeSelect` | the controls screen | `pc_con_setup` |
| `info_item` overlay | button prompts per screen | Back, Undo, button4 = reset to defaults or "advanced" |

## 3. The seven categories

| PC Settings category | Original counterpart | No counterpart (AUTHORED) |
|---|---|---|
| Display | Graphics screen: resolution, refresh rate, aspect, vsync, multisampling, gamma [D] | window mode and size, render height, frame latency |
| Graphics | Graphics "overall" preset and Advanced (15 items; editing one makes the preset read Custom, 0x553D40 [V]) | Base/Enhanced, Picture rows, anti-aliasing and DLSS |
| Performance | none; physics and particles sit in Advanced [I] | FPS limit, refresh pacing, perf switches |
| Audio | Sound: hardware acceleration, Effects, Speech, Music (slider_of 0x411DE0 [V]) | Speakers layout, mono, HRTF, Voices, Audio Name (in the original on the profile page) |
| Controls | Driver Aids, Force Feedback, Advanced Controls (0x654C20 applies them to every binding [V]) | input device choice, touch and tilt on phones |
| Buttons and keys | `pc_con_setup` [D] | none |
| System | Profile, Bonus codes, OSD units are the nearest [D] | language, game root and mods folder |

## 4. The controls screen

[D] `pc_con_setup` (`ScreenOptionsController`, glyph `options_controls_custom`) has two tabs: the
read-only Preset and the editable Custom scheme, listing 23 actions (steering, pedals,
handbrake, gears up and down, camera, four look directions, mirror, pause, instant replay, boost,
gears 1–6 and reverse). In edit mode the prompts change: Select = change, Back = end editing,
button3 = edit or delete, button4 = reset to defaults (asks first). Leaving with changes
autosaves the profile; an invalid scheme shows a popup. [I] How a key is captured (time-out,
duplicates) is in the executable only: ActionMap save, assign and load at 0xADAA10, 0xADAAE0,
0xADB110 [V]. Menu navigation uses the Menu Actions of action map preset 0 (keyboard) and preset 4
(pad); held keys repeat after 0.35 s, then every 0.15 s [D].

## 5. Where the original saves (the port must not write there)

- [V] `Documents\Codemasters\GRID\hardwaresettings\hardware_settings_config.xml`: graphics and
  sound, written when those screens are saved; when a change needs it, `pc_restart_prompt`
  offers a restart [D].
- [V] `Documents\Codemasters\GRID\savegame\Autosave0\`: the encrypted profile (`PROFILE`:
  volumes, OSD, aids, force feedback, advanced controls; `INPUTDATA`: controls), CAREER_RESEARCH.md
  §9.2.
- The port keeps its own `settings.ini` (docs/SETTINGS.md) and never writes these files.

## 6. What this means for the hub (AUTHORED, proposals)

- Enter "PC Settings" from the main menu's Options and from the pause Options, as one more
  button in the original's button-menu style.
- Use the original's item types as the widget set: choice, stepped slider, header, greyed,
  hidden, help line, sliding list, and the `info_item` prompts including button4 = reset to
  defaults.
- Changes that need a restart follow `pc_restart_prompt`: say so on screen.
- The original page look is row 424: since the owner's decisions of 2026-12-23 (Q69 to Q71) all menu lists use
  the original's fonts and row colours (menu_panel.rs) and its button pictures (button_art.rs); the glyph layouts of the
  front-end `.pssg` files are not drawn yet.

## 7. One screen's text at a time

- The original [D]: `optionsmain` is a `ScreenGarageBase` of its own in the zone `g_zone_options`. The main menu
  `g_main` links to it and is left; `BACK` enters `g_main` again (`back=true`). So its words and the main menu's are
  never on the screen together.
- The port keeps the garage or the race behind the page, and hides the text of every lower screen
  (`text_layers.rs`, owner decision Q72). Every root that draws text has a `TextLayer`: Hud, Results, Menu (the 3D
  words), Pages (career and Race Day text pages, questions), Pause (the pause menu, the Options list), Settings
  (PC Settings, Race Options). `Over` belongs to no screen: the FPS counter,
  a menu's touch buttons at the edges and the loading cover.
- The 3D words leave at once, without their way out, and return with the original's `enterback` animation.
- A question over the results replaces them until it is answered.
- A new screen needs one component on its root. A unit test names each source file with screen text and no layer, and
  `GRID_TEXT_LAYERS_CHECK=1` logs the layers whose text is drawn (`overlap=1` when there are two).

## 8. One look for every page

`menu_panel.rs` draws every menu page that the original's own artwork does not draw (rows 424 and
620). Each user has its own `Owner`, and one frame never shows two of them:

| Owner | Pages |
| --- | --- |
| Front | PC Settings, Race Options, Driver Assists |
| Pause | The pause menu and the Options list |
| Page | The career's text pages and questions (`Screen::sheet`), Race Day where there is no garage and the strip under its 3D menu (`Menu::sheet`), its questions (`Menu::question`), the wreck page and the questions after a race (`PostRace::page`) |

- `Page::yes_no` is the original's `ScreenYesNo`: a title, a question and No above Yes. `body` holds a page's facts.
- The Team Branding page is compact and stands at the top (`top`), so the 3D pills below it stay free.
- The strip under Race Day's 3D menu (`foot`) shares the text layer of those words.
- Not on this panel: the results without their artwork. They show only while it loads or when its files are missing.

## 9. The port's Options in the garage

F1895. The main menu's Options is the original's `optionsmain` in the garage's zone 4 (`g_zone_options`), drawn by
garage_menu.rs with that zone's lights and magnets like the main menu. Its Driving button opens `optionsdriving_ffb`,
or `optionsdriving_standard` when the player set the input device to Keyboard (AUTHORED: the original's own test in
`StateOptionsDrivingEntry` was not read). Back goes one screen up. Each button opens a page of the port, alone: Back
saves it and shows the words again.

| Button [D] | Page of the port |
| --- | --- |
| Profile | none yet (row 573); a note says so |
| Driving: Driver Assists | Driver Assists |
| Driving: Controller Setup | PC Settings, Buttons and keys |
| Driving: Force Feedback / Vibration | PC Settings, Controls, at Force feedback |
| Driving: Advanced | Advanced Controls |
| OSD | Screen Setup |
| Graphics | PC Settings, Graphics |
| Sound | Sound Setup |
| Bonus | AUTHORED: PC Settings stands in its place, because DRIG has no bonus codes |

- A garage that does not load, and a phone without it, keep the plain list of the pause menu.
- The pause menu's Options is a screen of its own in the original too (`pause_settings_*`) and stays a list.

## Open questions

- The glyph layouts `menu_6_button`, `options_graphics_pc`, `controls_list` were not inspected.
- The English label texts of the options screens were not decoded here (`language.rs` reads
  them).
- How the original captures a key, and the `INPUTDATA` layout.
