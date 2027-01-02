# KOLO GANG

KOLO GANG is a PS1 game, ported to Bevy 0.20 and drawn through
[`bevy_psx`](https://github.com/tajo48/bevy_psx) at 320x240 with vertex snapping. The picture widens to fill the window or
screen: about 427x240 at 16:9.

## Running

    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
    . "$HOME/.cargo/env"
    cargo run

The first build compiles all of Bevy and takes several minutes. On Debian or
Ubuntu, Bevy needs these to build:

    sudo apt install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev

On Windows, install Rust from [rustup.rs](https://rustup.rs), with the Visual Studio C++ build
tools that its installer offers, and then `cargo run` works there too.

### Without cargo

To start the game by itself, build it and put the program next to the `assets` folder.
On Linux:

    cargo build --release
    cp target/release/kologang .
    ./kologang

That only starts on systems with the same glibc or a newer one; elsewhere it says "version
`GLIBC_2.43' not found". For others, such as Linux Mint or Ubuntu, this builds one that starts from
Mint 20 and Ubuntu 20.04 on, and packs it with the `assets`. It needs [zig](https://ziglang.org):

    ./package.sh

Copy `target/kologang-linux.tar.gz` to the other computer, and there:

    tar xzf kologang-linux.tar.gz
    kologang/kologang

On Windows:

    cargo build --release
    copy target\release\kologang.exe .
    kologang.exe

The program looks for `assets` in its own folder and those that one is in, and then from where
it was started, so `target/release/kologang` works as well. To give the game to
somebody, the program and the `assets` folder (without `assets/models/originals`) are all it takes.

## Controls

| Action              | Gamepad      | Keyboard (player 1)    |
|---------------------|--------------|------------------------|
| Walk, also sideways | Left stick or D-pad | Arrows or WASD  |
| Look around         | Right stick  | Mouse                  |
| First person or not | Both sticks pressed (L3 + R3) | C     |
| Run                 | Square / X   | Shift                  |
| Jump                | Cross / A    | Space                  |
| Handbrake in a car  | R1 / RB      | Space                  |
| Select in menus     | Cross / A    | Space or Enter         |
| Fire while aiming   | R1 / RB      | Left click or Enter    |
| Dive while aiming   | Cross / A    | Space                  |
| Reload the pistol   | Square / X while aiming | R           |
| Drop the weapon     | Square / X in the inventory | G       |
| Open the gate, take a note | Cross / A | E                  |
| Inventory           | Triangle / Y | Tab                    |
| Get in or out of a car | Triangle / Y | F                   |
| Noclip, if allowed  | Select       | V                      |
| Aim                 | R2 / RT      | Right mouse button (or Ctrl) |
| Look straight ahead again | L1 / LB | Q                     |
| Names of the keys   | Select       | L                      |
| Coordinates and FPS | -            | H                      |
| Spawn menu, if allowed | L1 + Select | F1                   |
| Yes or no to a vote | Select, L1 + Select | F1, F2          |
| Pause menu          | Start        | Esc or Backspace       |
| Back, close items   | Circle / B   | Esc or Backspace       |
| Join or leave (second player) | Start | -                      |
| Gamepad settings    | Hold Select  | -                      |
| Full screen or not  | -            | F11                    |
| Console             | -            | ` (backtick)           |

OPTIONS, CONTROLS changes the keyboard and mouse: every action can have up to three keys or
mouse buttons. Choose one, press Enter and then the new key; Delete leaves it empty. A
key that did something else before no longer does. RESET ALL goes back to those above. In the menus
the arrows, Space, Enter and Esc always work too, and Esc always opens the pause menu. The
gamepad's buttons stay as they are.

The items are in a ring, as in Silent Hill: the next ones turn smaller and darker on both sides
of the chosen one, and the ring slides along with left and right.

The radar in the upper left corner shows the map from above, turned with the view, as in GTA San
Andreas; it shows more of it the faster one drives. The white arrow is oneself, vehicles are blue, the
other players are green, and N is north. The PC's marker stays at its edge when it is further away.

In the world the screen only says what can be done right there, such as opening the gate or getting
into a car. Select, or L on the keyboard, shows what all the other buttons do, and hides it again:
in the bottom right corner, and in split screen in the top right one of each half.

QUIT, the last one in the main menu, closes the game.

CREDITS scrolls slowly by itself. Down, on the keyboard or the D-pad, or the mouse wheel makes it
faster, and up goes back.

Near the closed gate there is no jumping: Cross opens it instead.

One walks as in Counter-Strike 1.6: forwards, backwards and sideways from where one
looks, with its acceleration and friction, and turning in the air bends a jump.
Only the mouse and the right stick turn. Standing still one can look at the
character from all sides, and in a car the camera swings back behind it after a
while of driving.

In first person the pistol is always up, and fires without aiming first. In a car
it is the view from the bonnet.

The inventory has a USP pistol at first. `spawn rpg` adds an RPG: left and right go from one to
the other, and the select button takes it in hand or puts it away. A rocket flies to what is under the
crosshair, unless a wall, a vehicle or the wire mesh fence is in its way, and its explosion kills within 3 metres, whoever fired it too, and hurts and
throws people over within 7. It blows up a vehicle that it hits, and those near it lose
health. The next one goes in by itself, in two seconds.

The USP has 12 rounds in its magazine and 24 more, the RPG one rocket in it and two more. The
lower right corner shows both, in red when the magazine is almost empty. An empty pistol is reloaded
by itself, and R does it earlier. `spawn usp` and `spawn rpg`, or the same in the menu under F1,
give 36 rounds or 3 rockets more; one can carry 100 besides what is in the weapon.

G throws the weapon in one's hands on the floor, with all of its ammo, and the inventory can do
that with the chosen one. Whoever walks over it picks it up, or only its ammo if they have such a
weapon already. Whoever dropped it has to step away from it first. After dying one has just the USP
again, with its first 36 rounds.

Jumping while aiming is a dive, as in Max Payne: forwards, backwards or to either side, head first,
with the weapon on the crosshair all the way. One can shoot in the air and on the floor, turn
around there, and stays down for as long as one aims. Letting go, or jumping again, gets up.
In first person one sees oneself from behind meanwhile.

While aiming, the shot goes where the crosshair is. All menus can be used with the
mouse too.

The first gamepad is player 1's and the second is player 2's. To change that, hold
Select on any gamepad: up and down choose a gamepad, and left and right give it to
player 1 or 2. The other player's gamepad changes places with it. The game waits
meanwhile. The keyboard always controls player 1, so with a single gamepad given to
player 2, two can play. The choice is kept for the next time; two gamepads of the
same make can only be told apart by the order they connect in. The game starts in
full screen.

The button names on screen follow what player 1 pressed last: keyboard or
mouse, or gamepad.

## The story

On the deathmatch map there is something to do. The game starts with a look at you from above,
and once the gate opens, or somebody walks round the fence, four sticky notes have to be found. They are on
the walls of the abandoned buildings, somewhere else each time. Each has a number, and under it
which part of an IP address that is. Near one, and looking at it, E or X on a gamepad takes
it, for everybody who plays. With all four, the address goes into the PC.

Meanwhile a monster hunts whoever is nearest. It always knows where that is, and is faster than one
runs. Nothing kills it, but a bullet or an explosion stops it for three seconds. It cannot jump:
walls up to about 1.1 metres, which one can jump onto, make it go round. When it
touches somebody, the whole level starts again for everybody, with other notes. It goes away
when somebody sits down at the PC with all the notes.

## Console

The backtick key slides a Yakuake style console down from the top, and back
up (so does Esc). In split screen only player 1 has it, as the keyboard is
theirs; the game goes on underneath. The up and down arrows go through earlier commands, and left and
right move the cursor. The mouse wheel scrolls through what is there.

| Command          | What it does                                                |
|------------------|-------------------------------------------------------------|
| `sv_cheats 1`    | Lets everybody cheat (`0`: no longer)                       |
| `host_cheats 1`  | Lets only the host, player 1, cheat (`0`: no longer)        |
| `party 1`        | Lets everybody use all commands but `noclip`, `map` and these three (`0`: no longer). Only the host can change it |
| `noclip`         | Fly through everything, or stop. Needs one of the cheats: `party` is not enough |
| `noclip p2`      | The same for player 2 (of `p1` to `p4`), or a nickname. Only the host can do it for others |
| `help`           | Lists all commands and how they are used. `help spawn`: just that one |
| `respray purple` | Paints the vehicle you are in. Anybody may, without cheats. Any of 64 colours, `#ff8000` or `default`; `respray` alone lists them |
| `map city`       | Goes to another map: `city`, `city2`, or `deathmatch` (or `dm`), the first one. Only the host can, without cheats |
| `callvote city`  | Asks everybody for another map. Needs cheats or a party, like the menu |
| `vote yes`       | Or `vote no`: what you say to that                          |
| `clear`          | Empties the console                                         |
| `wheelie 1`      | Keeps your motorbike on its rear wheel by itself. `0`, as it is at first: you balance it. Needs cheats or a party |
| `flip`           | Turns the car you are in upside down. Needs cheats or a party |
| `spawn car 1`    | Puts a car in front of you. Or `spawn car renault`, or `spawn renault`. Every `spawn` needs cheats or a party |
| `spawn car 2`    | The same with a Lambo: also `spawn car lambo`, `spawn lambo` |
| `spawn car 3`    | The same with a BMW: also `spawn car bmw`, `spawn bmw`      |
| `spawn car 4`    | The same with the gun truck: also `spawn truck`             |
| `spawn motor 1`  | The same with the motocross bike: also `spawn cross`, `spawn motor cross` |
| `spawn weapon 1` | A USP, or more ammo for it: also `spawn usp`, `spawn weapon usp` |
| `spawn weapon 2` | An RPG, or more rockets for it: also `spawn rpg`, `spawn weapon rpg` |
| `spawn pc`       | Puts a PC on a table in front of you, which works like the one in the ruin |
| `spawn skibidi-virus` | Puts a skibidi virus in the air in front of you. Also `spawn skibidi` |
| `spawn enemy`    | Puts an armed enemy in front of you. Also `spawn npc enemy`, `spawn npc 1` |
| `spawn monster`  | The same with the monster. Also `spawn npc monster`, `spawn npc 2`. There can be four |
| `ai 0`           | Enemies and monsters do nothing any more (`1`: they do again). Needs cheats or a party |

Changing the map starts everybody again at its beginning, without the cars, enemies and PCs
that were there. The large city takes some seconds to read; the game goes on meanwhile.
The sliding gate, the fences, the PC in the ruin and its marker are only on `deathmatch`.

Without a number, the first three say what they are set to. On a gamepad,
Select is `noclip` for oneself, for whoever may use it: everybody under
`sv_cheats 1`, and only player 1 under `host_cheats 1`. So is V on the keyboard. Once cheats are
off, Select shows the names of the keys again; L on the keyboard always does.

Flying: Cross / Space goes up, Circle / Ctrl down, and Square / Shift is faster.
Stopping inside a wall puts one back at the last place with room to stand. Turning
both cheats off stops everybody's noclip, and the wheelies that need no balancing.

## Spawn menu

F1, or L1 and Select together on a gamepad, opens a menu like the one in Garry's Mod, as long as
`sv_cheats`, `host_cheats` or `party` is 1. The world goes on behind it, and in split screen each
player has their own. Its pages, which Q and E or L1 and R1 go through, are:

- SPAWN: everything that `spawn` can make, with a picture of each. Up and down, or the mouse, go
  through its kinds: CARS, MOTORCYCLES, WEAPONS, NPC and OTHERS
- RESPRAY: the 64 colours for the vehicle one is in; the first place is its own colour
- VEHICLE: `flip` and `wheelie`
- MAPS: the host goes to the chosen map, and anybody else starts a vote for it

It can do no more than the same commands in the console: under `host_cheats 1` alone, others can
respray and vote, but not spawn.

A vote works as in Counter-Strike. Everybody has 15 seconds to say yes with F1 or no with F2, or
on a gamepad with Select, or L1 and Select. Whoever started it is for it. It takes more than half
of all players, so with two players both have to agree. The host can change the map at any time.

## Multiplayer

Two computers can play over a network, with one or two players at each, so up to four. One
picks MULTIPLAYER, then HOST SERVER: the screen shows the address of their computer
on its own network. The other picks JOIN SERVER and types that address, or pastes it
with Ctrl+V; it is remembered for the next time. The port is
always 6969 (TCP). To play over the internet, the host has to let that port through
their firewall and forward it on their router, and the other types the host's
public address. Both need the same version of the game.

The first time one hosts or joins, the game asks for a nickname. It has up to 16 characters, which
can be the letters A to Z, large and small, numbers, `_` and `-`. OPTIONS
can change it, also in the middle of a game. Others see it over one's head, unless a wall is
in between. The second player at a computer is just PLAYER 2, or PLAYER 4.

The host is player 1 and runs the game. Who joins is player 3. Both can use the keyboard or a
gamepad, and have the whole screen to themselves, until somebody presses Start on a second
gamepad: at either computer that brings in another player, as it does without a network, and the
screen is split. They are player 2 at the host's computer and player 4 at the other one. Start
on that gamepad leaves again.

Who joins has a console too: under
`sv_cheats 1` they can cheat for themselves, and under `party 1` do everything but fly. Only the host changes
the map, but others can start a vote for that. Everybody goes to the new map. The server closes when the host goes
back to the main menu. There is no password, and nothing is encrypted: anybody who
can reach the port can take the place of the other computer.

## The skibidi virus

`spawn skibidi-virus` leaves one hanging in the air, at the height of one's belly. It grows
by more than half a metre every second, and goes through all colours of the rainbow. As soon as a
player or a vehicle touches it, it goes off
like a nuclear bomb: that kills everybody and destroys every vehicle within about 22 metres,
and hurts up to 55. The larger it has become, the further that reaches. There can be eight at a
time, and an explosion takes those close by with it.

## Enemies

Enemies patrol, and come for whoever they see or hear shooting: round corners, and
through the gate, which they open. They shoot in bursts, and miss more from afar
and when one runs. Three hits kill one, and so do cars and explosions. There can be
eight at a time.

## Cars

| Action                       | Gamepad               | Keyboard         |
|------------------------------|-----------------------|------------------|
| Accelerate                   | R2 / RT or up         | Up or W          |
| Nitro (and accelerate)       | Cross / A             | Shift            |
| Brake, then reverse          | Square / X or down    | Down or S        |
| Steer                        | D-pad left and right  | Left/right, A/D  |
| Handbrake                    | R1 / RB               | Space            |
| Roll over, in the air or flipped | D-pad left and right | Left/right, A/D |
| Nose up or down, in the air  | D-pad up and down     | Up/down, W/S     |
| Wheelie, on the motocross bike | Left stick or D-pad back, or the stick pressed in, on the gas | Right mouse button |
| Look behind                  | L1 / LB               | Q                |
| The gun truck's guns         | Circle / B            | Left click (hold) or Enter |
| Get in or out                | Triangle / Y          | F                |

The Lambo is the fastest and has two seats, and so have the gun truck and the motocross
bike; the others have four. Crashes dent a car where it was hit. The doors open for
whoever gets in, and those, the bonnet and the boot spring open when battered.

Damage works as in GTA San Andreas. Every vehicle has health, the upper bar over the
hearts. Crashes, the pistol, the truck's guns and explosions take some of it. Below
two thirds it smokes, and with the last quarter it catches fire: then it explodes
five seconds later, so get out. The truck can take twice as much as the cars, and the
bike a little less.

The gun truck's guns fire straight ahead for as long as the button is held, one after the other,
and turn a little towards whoever is nearly in front of them. They hurt enemies, the
other players and vehicles.

The bike stays upright by itself and leans into bends a little, with its handlebars and
front wheel turned. Whoever hits something with it at more than 17 metres a second goes on
without it.

A wheelie needs a little speed and, as in GTA San Andreas, some balance. Leaning back raises the
nose, and letting go lowers it slowly. Whoever never lets go creeps further over and falls off
after about seven seconds: let go for a moment now and then to stay up there. The brake brings it down
quickly, and the bike can be steered meanwhile. The stick back without any gas is the brake too.
With the cheat `wheelie 1` holding the button is enough.

The first to get in drives, and others are passengers. Next to a car or in one,
Triangle is for its doors and does not open the inventory; Tab still does.

Nitro burns blue from the exhausts. A full tank, the bar over the hearts, lasts six
seconds and fills up again in twelve.

They drive as in GTA San Andreas: gears, tyres that grip up to a limit, steering
that closes with speed and a handbrake (Space, or R1) that lets the
rear slide. After three
seconds upside down a car explodes. That kills everybody in it or within about 4 metres,
hurts those within 7.5, and sets off other cars close by. A car knocks over
whoever it hits: that costs one to three hearts, and from 13 metres a second on it
kills. They get up again by themselves, unless a car stands on them, which takes a
heart every two seconds. The wire mesh fence holds a car that only rolls against
it, and gives way panel by panel to a faster one.
The gate opens by itself for a car. There can be eight at a time.

Whoever dies starts again at the beginning after a few seconds, and everything else
in the world stays as it is.

## Settings

SKIN in the main menu is where one chooses a character and a T-shirt, for playing
alone, as player 1 and online. In split screen player 2 chooses both when joining.

OPTIONS has the menus' background colour, the volume of all sounds, one's nickname, and the
crosshair: its size, gap, thickness and colour, and whether it has a dot and an
outline.

Esc or player 1's Start opens the pause menu over the world: resume, options, skin,
and quit to the main menu. The world waits behind it, except online.

All of that, the controls, the gamepads' players and the address last joined are saved in
`~/.config/kologang/settings.txt`, and on Windows in `%APPDATA%\kologang\settings.txt`.

## The PC

There is a PC on the table in the ruined building. In front of it, E or X on a gamepad
sits down at it. The first time it shows Windows XD starting, and then a real web
browser, which begins at YouTube. Esc, Start or the red cross leaves it, and what it
plays goes on, heard from where it stands and no further than 90 metres away.

A marker shows which way that PC is and how far, also through walls. `spawn pc` puts more of
them anywhere, up to seven. They all show the same pages, and one hears the nearest.

| At the PC            | Gamepad        | Keyboard and mouse    |
|----------------------|----------------|-----------------------|
| Point                | Left stick     | Mouse                 |
| Click                | X              | Left button           |
| Scroll               | Right stick    | Wheel                 |
| Back, forward        | L1, R1         | The mouse's own buttons |
| Address or search    |                | Ctrl+L, or click on it |
| Go there             | X on GO        | Enter, or click on GO |
| Copy, cut, paste     |                | Ctrl+C, X, V          |

It needs Chromium, Chrome, Brave or Edge installed, from a package, from Flatpak or as
usual on Windows and macOS. `KOLOGANG_BROWSER` can name another program of that kind. The
game runs it without a window, with a profile of its own, and closes it at the end.
Downloads are off. One player at a time can use the PC, only player 1 can type, and
in a network game everybody has their own pages and sound.

## Layout

- `src/game.rs`: rules, movement, collision, gate, shooting, rounds (no Bevy)
- `src/pose.rs`: arm, pistol and death poses
- `src/scene.rs`: cameras, meshes, materials, fog
- `src/enemy.rs`, `src/enemyview.rs`: what enemies do, and drawing them
- `src/fence.rs`: the wire mesh fence, and how it falls over
- `src/car.rs`: cars: driving, crashes, explosions, getting in and out
- `src/carview.rs`: draws them and their fire, and plays their engines
- `src/guns.rs`: the gun truck's guns, and what bullets do to cars
- `src/maps.rs`: changing the map
- `src/spawnmenu.rs`: the menu under F1
- `src/vote.rs`: voting for another map
- `src/radar.rs`: the radar, and the picture of a map from above
- `src/rocket.rs`: the RPG's rockets
- `src/drop.rs`: weapons that lie on the floor
- `src/desk.rs`: where the PCs are
- `src/story.rs`: the first look, the notes and what is to be done
- `src/monster.rs`, `src/monsterview.rs`: the monster, and drawing it and the notes
- `src/nav.rs`: the ways it takes through a map
- `src/virus.rs`, `src/virusview.rs`: the skibidi virus and its explosion
- `src/paint.rs`: the colours of `respray`
- `src/pc.rs`: the PC: its screen, mouse, keyboard and sound
- `src/browser.rs`: runs the web browser behind it
- `src/hud.rs`: text, hearts, menus, the console's looks
- `src/net.rs`: hosting and joining servers
- `src/wire.rs`: the game's state as bytes, for sending
- `src/sound.rs`: sounds, heard from where they are
- `src/controls.rs`: which key does what
- `src/pads.rs`: which gamepad is whose, and the menu for it
- `src/console.rs`: the console's typing, sliding and commands
- `src/main.rs`: app, input, sound
- `src/load/`: builds the map, characters and pistol from the models
- `assets/models`, `assets/sounds`: the game's files, read when it starts

`cargo test` checks the gates, hits, respawning, cars, cheats, sounds and
playing over a network. `cargo test -- --ignored a_real_browser` also starts the browser
of the PC.

## Changing the models

Replace a file in `assets/models` or `assets/sounds` and start the game again. The
loader (`src/load`) still expects things about them:

- `deathmatch.glb`: the gates are the objects `D_M` and `D_M.001`; trees and
  scenery one walks through are told apart by material name; the playable area and spawn point
  are set at the top of `map.rs`.
- `city.glb`, `city2.glb`: their size, area, spawn point and fog are there too. Everything in
  them is solid. `city.glb` was made coarser with `examples/lowpoly.rs`.
- `psx_characters_pack.glb`: one mesh for each character, standing in a T-pose.
  The skin menu shows five.
- `enemy.glb`: `src/load/enemy.rs` works out the poses from the skeleton and the
  animations whose names start with `SMG`.
- `monster.glb`: `src/load/monster.rs` says how tall it is and which way it faces.
- `lambo.glb`, `bmw.glb`: `src/load/car.rs` says which way round they are, and
  what their wheels and doors are called.
- `gun-truck.glb`, `cross.glb`: their wheels are not parts of their own, and are found
  by where they are. Where the doors, bonnets and boots that open are cut out of a car is there too,
  and so is which texels are paint.
- `renault.glb`: the body and wheels hang from a node called `Car`, and the wheels'
  names start with `Tire`. How it drives is set in `src/car.rs`.
- `pc.glb`: `src/load/pc.rs` puts its parts on the table, by their names, and says
  where the glass of the monitor is.
- `drip.glb`: the T-shirts are the objects called `t_shirt`, each around its own
  middle. `src/load/shirts.rs` fits them on the characters.
- `rpg.glb`: `src/load/rpg.rs` says where its grip is, and puts the rocket in its mouth.
- `usp.glb`: the slide is found by how many triangles its pieces have.

Detailed models can be made as coarse as those of the PS1 first:
`cargo run --release --example lowpoly -- in.glb out.glb tris=2500 tex=128`. What else it can do
is at the top of `examples/lowpoly.rs`.

The models are the source now: changes to the PS1 game's code or converters need
porting by hand.

## Differences from the PS1 version

- The picture is sharper: no affine texture warping, no 15-bit colour, and no
  level of detail (only what is out of view or lost in the fog is left out).
- `bevy_psx`'s palette, colour quantising and dithering are off, to keep the PS1
  game's colours. They are set in `PsxSettings` in `src/main.rs`.
- The tall grass, plants and forest around the map are there, the trees are the
  model's own, and the fog is further away so that they show.
- The muzzle flash is solid rather than added onto the picture.
- The sliding gate has its twin next to it (`D_M.001`) complete.

## Models

The car is [PSX Low-poly Car - Renault](https://sketchfab.com/3d-models/psx-low-poly-car-renault-652615054a504e4b94933b870118e434)
by korkskrew2000, under [CC BY-SA 4.0](http://creativecommons.org/licenses/by-sa/4.0/).

The PC is [PSX Retro Computer](https://sketchfab.com/3d-models/psx-retro-computer-7e7f8a9dfa1f4b34abde94bb02b9f46c)
by Tomitos, under [CC BY 4.0](http://creativecommons.org/licenses/by/4.0/).

The motocross bike is [2026 Yamaha YZ450F](https://sketchfab.com/3d-models/2026-yamaha-yz450f-e11e3f32763247b4a1d66aea8e6ce71a)
by Res1n, under [CC BY 4.0](http://creativecommons.org/licenses/by/4.0/). Changed: `examples/lowpoly.rs`
made it coarser, from 29,661 triangles to 2,599.

The maps come from others too. City is credited to RegionChaos; its file names the author as
"Leafia dev. (sketchfab Chano_old)", the title as Gm_big_city and the licence as
[CC BY 4.0](http://creativecommons.org/licenses/by/4.0/). Changed: `examples/lowpoly.rs` made it
coarser, to 64,084 triangles with small textures. City2 is
[Low_poly City v2](https://sketchfab.com/3d-models/low-poly-city-v2-9c06dab22dfa4292b5d6390a5148dda4)
by Riyan, under [CC BY 4.0](http://creativecommons.org/licenses/by/4.0/).

The RPG is [PSX Rocket Launcer - RPG](https://sketchfab.com/3d-models/psx-rocket-launcer-rpg-e2b0915570c04bdfb79cf1e76e05ca20)
by dohnjoe/raydev, under [CC BY 4.0](http://creativecommons.org/licenses/by/4.0/).

The monster is [psx ghost](https://sketchfab.com/3d-models/psx-ghost-b1151988033c4baf82c3510dcd0f78a6)
by petya-petyavich, under [CC BY 4.0](http://creativecommons.org/licenses/by/4.0/).

The skibidi virus is by medusa, who allowed this game to use it for free.

The gun truck is [Twisted Metal Harbor City: Old Pickup PSX style](https://sketchfab.com/3d-models/twisted-metal-harbor-city-old-pickup-psx-style-8f4fb37275794e4d9b18c14f1148dbd8)
by mrroblinx1, under [CC BY-NC 4.0](http://creativecommons.org/licenses/by-nc/4.0/): it may not
be used commercially.
