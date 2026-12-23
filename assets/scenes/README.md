# The picture scenes

Each folder is one wallpaper: `still.jpg` is the picture, `scene.hlsl` its motion, and the numbered files are the masks and
painted parts the motion needs.

## Who owns what

- **The motion** (`scene.hlsl`) is part of Deskslab and under the [MIT licence](../../LICENSE).
- **The pictures**, and the masks made from them, are **not** under the MIT licence. They were collected as freely shared
  wallpapers, then cropped, sharpened and cleaned up; their original authors are not known to us. All rights stay with
  those authors.

So: using them as your wallpaper is what they are here for. Before you publish them somewhere else, or sell something
with them in it, find out who made them and ask.

**Did you make one of them?** Open an [issue](https://github.com/rawattanush/deskslab/issues). We will gladly name you, or
take it out, whichever you prefer.

The other four wallpapers (Horizon, Aurora, Night Rain and Swell) are computed by Deskslab itself and are MIT licensed
like the rest of it.

## Leaving them out

Delete the `made!` lines in `src/wall/scenes.rs` and this folder. Everything else keeps working.
