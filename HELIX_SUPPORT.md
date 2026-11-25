# Helix support

`BuiltinCanvasKeybindingPreset::Helix` enables Helix-style normal, insert, and
select modes in `TextArea`, `TextForm`, and `TextInput`. The widgets share
single-selection editing, count prefixes, character finds, text objects,
surrounds, yank and paste, insert-register access, and normal-mode edit repeat.

`TextArea` adds multiline editing, literal smart-case search, and viewport
commands. `TextForm` keeps a fixed set of fields and uses field navigation for
page motions and `o`/`O`. `TextInput` applies the fixed-row behavior to a
single line and submits on Enter through its input event API.

See [Helix preset coverage](docs/HELIX_MISSING.md) for the command inventory,
widget parity table, and remaining gaps.
