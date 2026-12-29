Fnew-the-player-s-nationality-decides-e2ff The player's nationality decides the career's money, flag and units (2026-12-28, Claude Code).
- PC Settings > System > Nationality chooses one of the game's 60, or none; `settings.ini` keeps it as `[game] nationality`. Career saves hold pounds as before and do not know the choice.
- The career's money is in the nationality's currency (pounds, dollars, euros) on every page, in the pause menu and on the loading screen; the guide's first line about money follows it. A change in the settings shows at once in GRID World.
- The player has the flag on the driver rankings; without a choice still the Earth. The results keep the player's flag hidden, as the original (0x5E8790).
- A new choice also sets the speed unit, as the original's setter (0x4C7C60) [D]; the player can change the unit afterwards.
- Every grouped number takes the currency's separator (0x4E3660) [D]: a dot with euros, in the career and in drift scores alike.
- The driver offers' page showed miles for everyone; it now follows the speed unit (0x4C8430) [D], so without a choice it shows kilometres, as the port's race display does.
- AUTHORED: "Not chosen" stands for a profile without a nationality, which the original does not have; the order of the list is the database's.
- Open: the choice moves to the Edit Profile page (row 573); eBay lots still show miles (row new-ebay-lots-show-miles-for-everyon-8169).
- Checked: 481 tests of the career, the settings and the pages, and Clippy, all without an error; pictures in a window: a German player's offers and money in euros with dots and the track in km, the German flag in Driver Rankings, the row in the settings, and $80,000 becoming £40,000 in GRID World right after England was chosen.
