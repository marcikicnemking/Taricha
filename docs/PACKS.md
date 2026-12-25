# Pack Specification

Skill packs are **data files only**: nothing in them runs. A pack fills in the usual
settings and formulas of a field and tells the AI about them. It is off until the user
picks one in the Formulas tab, one at a time.

## Pack file: `pack.toml`

Taricha's own are in `Backend/packs/<discipline>/pack.toml` and built into the app.
A user's own go in `~/.taricha/packs/<name>/pack.toml`: copy
`Backend/packs/_template` for that. A file may have at most 64 KB and 50 fields.

```toml
id = "my-pack"               # unique identifier (required)
name = "My pack"             # shown in the Skill pack list (required)
version = "0.1.0"            # semver (required)
discipline = "mechanical"    # discipline key (required)
about = "What it works out, in one line."
guide = "Give sizes in millimetres."   # told to the AI while the pack is on
formulas = '''
part_weight = part_volume * {part_material}.density in g
'''

[[fields]]
name = "part_volume"
label = "Part volume"
type = "number"
default = "10"
unit = "cm^3"

[[fields]]
name = "part_material"
label = "Material"
type = "material"
default = "steel"
```

Field types:

- `number` — a line in the formula sheet, in its `unit`; the user may type another one, such as `8 ft`.
- `material` — a choice from the material list, put in the formulas where `{name}` stands.
- `text` — only for the AI.

## Rust schema (`Backend/crates/packs/src/lib.rs`)

```rust
pub struct Pack { id, name, version, discipline, about, guide, formulas, fields: Vec<Field> }
pub struct Field { name, label, r#type, default: Option<String>, unit }
```

- `[[fields]]` in TOML maps to `Vec<Field>`. A pack without settings needs `fields = []`.
- `about`, `guide`, `formulas`, `label` and `unit` may be left out: they are empty then.
- `default` is `Option<String>` because TOML has no null — absent `default` => `None`.

## Loader functions

- `packs::all(own)` — the built-in packs, then the user's from the folder `own`; one with an `id` that is taken is left out.
- `packs::lines(pack, values)` — a pack's lines for the formula sheet: its settings, then its formulas.
- `packs::load(path)` — reads + parses a `pack.toml` into `Pack`.
- `packs::validate(pack)` — rejects an empty `id` or `name`, an `id` with more than small letters, digits and `-`, a field name with more than small letters, digits and `_`, an unknown field type, and more than 50 fields.
- `packs::discover(packs_dir)` — looks for `<name>/pack.toml`, loads+validates each, returns sorted by `id`. A broken one is left out. Missing dir => empty `Vec`.

## Packs (17 disciplines, plus `_template`)

| Pack | Works out | Fields |
|------|-----------|--------|
| `3d-animation` | frames, length and render time | frame_rate, duration, image_width, image_height, frame_render_time, engine |
| `architecture` | room sizes, drawing scale and stairs | drawing_scale, room_length, room_width, room_height, storey_height, step_rise |
| `chemical` | flow, pressure and heat in a pipe | medium, pipe_diameter, pipe_length, flow, viscosity, warming |
| `civil` | a square footing under a column | footing_material, column_load, soil_capacity, footing_depth |
| `electrical` | current, cable and voltage drop | voltage, load_power, cable_length, cable_area, hours_a_day |
| `energy` | what solar panels give and cover | panel_area, panel_efficiency, sun_hours, system_losses, daily_use |
| `fashion-textile` | fabric needed and garment weight | fabric_type, color_way, pattern_size, fabric_weight, fabric_width, garment_area, seam_length, layout_use, seam_allowance, garments |
| `game-design` | jumps, speed and time for a frame | genre, frame_rate, jump_height, jump_time, run_speed |
| `industrial` | weight and cooling of a moulded part | part_material, part_volume, wall_thickness, parts, melt_temperature, mould_temperature, release_temperature |
| `mechanical` | a round shaft that turns | shaft_material, torque, shaft_diameter, shaft_speed, shaft_safety |
| `print` | pixels and paper weight | page_width, page_height, bleed, dots_per_inch, paper_weight, sheets |
| `software` | load, traffic and downtime | language, requests, response_time, kilobytes_each, availability |
| `sound` | file size, delay, beats and notes | sample_rate, bit_depth, channels, sound_length, tempo, buffer_size, tuning |
| `structural` | a beam on two supports with an even load | beam_material, span, beam_load, beam_width, beam_height, beam_safety, bend_limit |
| `systems` | parts in a row, a spare, and a step | subsystem, part_a, part_b, target, time_constant |
| `ui-ux` | column grid and text sizes | screen_width, columns, gutter, side_margin, text_size, type_scale |
| `video` | frames, file size and compression | codec, frame_rate, video_length, image_width, image_height, megabits_a_second |

## Security
Packs are data only: nothing in them runs.
A pack may come from anyone: a damaged one, or one over 64 KB or 50 fields, is left out.
