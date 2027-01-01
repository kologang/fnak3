# FNAK 3

The PS1 FNAK 3 game, ported to Bevy 0.20 and drawn through
[`bevy_psx`](bevy_psx) at 320x240 with vertex snapping. The picture widens to fill the window or
screen: about 427x240 at 16:9.

## Running

    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
    . "$HOME/.cargo/env"
    cargo run

The first build compiles all of Bevy and takes several minutes. On Debian or
Ubuntu, Bevy needs these to build:

    sudo apt install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev

## Controls

| Action              | Gamepad      | Keyboard (player 1)    |
|---------------------|--------------|------------------------|
| Walk and turn       | D-pad        | Arrows or WASD         |
| Run                 | Square / X   | Shift                  |
| Jump or leap        | Cross / A    | Space                  |
| Select in menus     | Cross / A    | Space or Enter         |
| Fire while aiming   | Cross / A    | Left click or Enter    |
| Open the gate       | Cross / A    | E                      |
| Inventory           | Triangle / Y | Tab                    |
| Aim                 | R2 / RT      | Ctrl (or right click)  |
| Quick camera        | L1 / LB      | Q                      |
| Coordinates and FPS | Select       | H                      |
| Main menu, in game  | Start        | Esc or Backspace       |
| Back, close items   | Circle / B   | Esc or Backspace       |
| Join or leave (P2)  | Start        | -                      |
| Gamepad settings    | Hold Select  | -                      |
| Full screen or not  | -            | F11                    |
| Console             | -            | F12 or ` (backtick)    |

Near the closed gate there is no jumping: Cross opens it instead.

The first gamepad is player 1's and the second is player 2's. To change that, hold
Select on any gamepad: up and down choose a gamepad, and left and right give it to
player 1 or 2. The other player's gamepad changes places with it. The game waits
meanwhile. The keyboard always controls player 1, so with a single gamepad given to
player 2, two can play. The game starts in full screen.

The button names on screen follow what player 1 pressed last: keyboard or
mouse, or gamepad.

## Console

F12 or the backtick key slides a Yakuake style console down from the top, and back
up (so does Esc). Only player 1 has it, as the keyboard is theirs; the game goes
on underneath. The up and down arrows go through earlier commands.

| Command          | What it does                                                |
|------------------|-------------------------------------------------------------|
| `sv_cheats 1`    | Lets everybody cheat (`0`: no longer)                       |
| `host_cheats 1`  | Lets only the host, player 1, cheat (`0`: no longer)        |
| `noclip`         | Fly through everything, or stop. Needs one of the above     |
| `noclip p2`      | The same for player 2. Only the host can do it for others   |

Without a number, the first two say what they are set to. On a gamepad,
Select is `noclip` for oneself, for whoever may use it: both players under
`sv_cheats 1`, and only player 1 under `host_cheats 1`. Player 1's Select shows the
coordinates again once cheats are off; H on the keyboard always does.

Flying: Cross / Space goes up, Circle, R2 / Ctrl down, and Square / Shift is faster.
Stopping inside a wall puts one back at the last place with room to stand. Turning
both cheats off stops everybody's noclip.

## Settings

The background colour chosen in the options is saved in
`~/.config/fnak3/settings.txt`.

## Layout

- `src/game.rs`: rules, movement, collision, gate, shooting, rounds (no Bevy)
- `src/pose.rs`: arm, pistol and death poses
- `src/scene.rs`: cameras, meshes, materials, fog
- `src/hud.rs`: text, hearts, menus, the console's looks
- `src/pads.rs`: which gamepad is whose, and the menu for it
- `src/console.rs`: the console's typing, sliding and commands
- `src/main.rs`: app, input, sound
- `src/load/`: builds the map, characters and pistol from the models
- `assets/models`, `assets/sounds`: the game's files, read when it starts

`cargo test` checks the gates, hits, round restart, cheats and sounds.

## Changing the models

Replace a file in `assets/models` or `assets/sounds` and start the game again. The
loader (`src/load`) still expects things about them:

- `deathmatch.glb`: the gates are the objects `D_M` and `D_M.001`; trees and
  scenery one walks through are told apart by material name; the playable area and spawn point
  are set at the top of `map.rs`.
- `psx_characters_pack.glb`: one mesh for each character, standing in a T-pose.
  The character select screen shows five.
- `usp.glb`: the slide is found by how many triangles its pieces have.

The models are the source now: changes to the PS1 game's code or converters need
porting by hand.

## Differences from the PS1 version

- The picture is sharper: no affine texture warping, no 15-bit colour, and no
  level of detail (the whole map is drawn in full).
- `bevy_psx`'s palette, colour quantising and dithering are off, to keep the PS1
  game's colours. They are set in `PsxSettings` in `src/main.rs`.
- The tall grass, plants and forest around the map are there, the trees are the
  model's own, and the fog is further away so that they show.
- The muzzle flash is solid rather than added onto the picture.
- The sliding gate has its twin next to it (`D_M.001`) complete.
