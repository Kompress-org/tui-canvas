# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- **Breaking:** `gg` is no longer read as two key presses, so a typo is reported instead of
  becoming a sequence. Write `g+g`.
- **Breaking:** `c`, `m` and `s` are no longer short for `ctrl`, `alt` and `shift`, so `c+e`
  means press `c`, then `e`.

## [v0.8.46] — 2026-08-16

### Added

- **Atomic cursor placement** — `EditorCore::place_cursor()` places the cursor in
  a target field as one host-controlled operation, returning the resolved
  `CursorLocation` (field index and column). `CursorColumnPlacement` chooses
  where the cursor lands: `Start`, `End`, `Preserve`, or an explicit
  `Column`. The operation is meant for page-level state changes such as loading
  another record: it deliberately does not run the previous field's blur
  validation (the host has already replaced the page data), resolves hidden and
  computed fields to the nearest navigable field, preserves the ideal column for
  `Preserve`, clears the selection, and dismisses any open suggestions.

### Changed

- **A host-provided display override now wins over semantic formatting.** When a
  `DataProvider` returns a value from `display_value()`, it is rendered verbatim
  by `current_display_text()` and `display_text_for_field()`, and
  `display_cursor_position()` maps the raw cursor onto the overridden text —
  previously the semantic formatter/mask always ran first, so a host that
  replaced a field's presentation (for example to prefix a raw value with a
  resolved name) could never get its text on screen.

## [v0.8.39] — 2026-08-08

### Changed

- **A typo in a config file is now a parse error, not an action.**
  `CanvasKeyAction::Unknown(String)` is gone. `from_name` returns
  `Option<CanvasKeyAction>`, `FromStr::Err` is `UnknownCanvasKeyAction` instead
  of `Infallible`, and `Deserialize` rejects an unrecognised name rather than
  accepting it. Previously every unknown name parsed "successfully" into
  `Unknown`, and each caller had to remember to check for it — three of them
  did, converting it into the `UnknownAction` issue that already existed, so the
  variant was a second, weaker copy of a diagnostic the crate already had. A
  missed check silently installed an action that could never match anything.
  `as_str()` is `&'static str` again as a result.
- **`CanvasKeybindingPresetIssue::InvalidBinding::action` is now
  `Option<CanvasKeyAction>`.** Unbinding names a key, not an action, and used to
  pass `Unknown("<unbind>")` as a placeholder; absence is now expressed directly.

### Removed

- **`KeySequenceTracker` is no longer public.** With the timeout gone it held
  nothing but a `Vec<KeyStroke>`, so it folded into the editor's own sequence
  state, which now lives beside the editor rather than under `keybindings`.
  Nothing outside the crate constructed one.
- **Key sequences no longer expire.** `SequenceTimeout`, `EditorCore::set_key_sequence_timeout`,
  `set_key_sequence_timeout_ms`, and `TextFormState::set_key_sequence_timeout` are
  gone, and `KeySequenceTracker::new()` takes no argument. Once a prefix starts it
  waits indefinitely for the key that resolves it; a sequence ends by matching a
  binding, by matching nothing, or by being reset — never by elapsed time.
  A timeout meant a chord could silently die between keystrokes, so the same two
  keys did different things depending on typing speed, and it forced every
  surface holding the same prefix to agree on a clock. Deliberate abandonment is
  now the only way out: any key that completes no binding (Esc, Ctrl+G, anything
  unbound) cancels the sequence and is itself swallowed.

### Added

- **`CanvasKeyAction::description()`** — human text for every action, in the same
  terse lowercase style as `CanvasAction::description`. The 38 actions that map
  to a `CanvasAction` delegate to it so the two cannot drift; the other 69 — the
  modal editing verbs the canvas handles internally, which no `CanvasAction`
  models — are described directly. Hosts previously had to invent prose from the
  snake_case config name.
- **`ALL_CANVAS_KEY_ACTIONS`** — every canvas key action, in declaration order. The
  canonical list for anything that must enumerate the editor's vocabulary: a
  keybinding reference, a config validator, a "did you mean" suggestion. There
  was no such list before, so callers could only enumerate the subset reachable
  through `CanvasAction`.
- **`UnknownCanvasKeyAction`** — the error returned when an action name matches
  nothing, now that parsing one can fail.
- **Editors can describe an in-flight key sequence** — `TextAreaState` and
  `TextFormState` gained `pending_sequence()` (the partially-matched strokes),
  `sequence_hints()` (the keys that may follow, each with the action it leads
  to), and `abandon_sequence()` (drop the prefix without running it).
  `CanvasKeyBindings::sequence_hints(mode, prefix)` backs them. Previously an
  editor could only report *that* it was waiting (`is_sequence_pending`), never
  what for, so a host could not show a which-key menu for editor motions or
  release a prefix another input layer had resolved.

## [v0.8.37] — 2026-08-02

### Added

- **New `choice` module** — a reusable interaction protocol and state model for
  navigating and choosing from ordered options. Suggestions, pickers, completion
  menus, and application selectors now adapt against it instead of owning their
  own behavior.
  - **`Rows`** — deterministic ordered-collection state with source/visible index
    tracking, boundary behavior (wrap/clamp), and change outcomes after insertion
    or replacement.
  - **`ChoiceSurface` / `ChoiceLifecycle` / `ChoiceOutcome`** — the interaction
    lifecycle and outcome vocabulary used across choice surfaces.
  - **`History`** — reusable navigation history with configurable draft
    restoration, used by the command line.
  - **`RowsViewport`** — viewport projection for scrolling through a large
    ordered set.
- **Command-line history navigation** — the command line now navigates previously
  entered entries (with draft restoration), backed by the new reusable `History`.

### Changed

- **Jiff local display** — `JiffField` now distinguishes presentation from
  canonical values and supports authenticated-user-timezone temporal types;
  user-facing display no longer changes how a value is stored.
- **Editor suggestions reworked** — the suggestions feature now consumes
  `InteractionIntent` / `InteractionMovement` and `Rows`, with a clear
  replace/clear lifecycle for fetched results.
- **Generalized movement in elements** — movement actions across canvas elements
  were unified behind the shared interaction vocabulary.
- **Keybinding preset actions renamed** — the editor presets (vim, emacs, helix,
  vscode) replace suggestion-specific bindings (`suggestion_down`,
  `suggestion_up`, `apply_suggestion`, `exit_suggestions`) with the generic
  `move_next`, `move_previous`, `select`, and `exit` actions, and now also expose
  suggestions in selection mode. `open_suggestions` moved to `Ctrl+space`.

### Fixed

- **Textform state tests** — added comprehensive coverage for textform input
  state and policy behavior.

---

## [v0.8.31] — 2026-07-21

### Added

- **Bottom panel** — bottom panel improvements with more flexible layout and status
  line information hierarchy.
- **Max-width validation** — known input types now enforce maximum width validation,
  preventing data entry that exceeds backend field limits.
- **Picker textinput line break** — the picker's text input now properly handles line
  breaks for multi-line search query editing.
- **Keymenu for keybindings** — keybinding reference menu infrastructure for
  displaying registered keybindings.
- **Dual visibility/non-visibility lists** — dynamic show/hide toggling for form
  fields and UI elements (BREAKING CHANGE).
- **Phone number fixes and optimizations** — phone number input rendering and
  validation improvements.
- **Type-specific input types** — new input modules integrated:
  - **IBAN** — International Bank Account Number input with format validation.
  - **GTIN** — Global Trade Item Number input with 4 format variant support.
  - **Email** — email address input with format validation.
  - **Credit card** — credit card number input with Luhn check.
- **Jiff polishing** — Jiff temporal type system refined with trait-based
  architecture, instant-based `UserDateTime` implementation, and improved
  overflow/validation behavior.
- **Overflow max char** — input now enforces maximum character limits with proper
  overflow handling.

### Changed

- **Jiff refactored** — Jiff support moved from `editor/jiff.rs` to top-level
  `jiff/mod.rs` with trait-based abstraction for temporal field handling.
- **Phone number reworked** — phone number module rewritten with improved formatting,
  validation, and rendering.
- **Validation config** — validation configuration extended to support type-specific
  constraints and max-width enforcement.
- Keybinding module updated with new actions for visibility toggling and type-specific
  operations.

### Fixed

- Phone number input now correctly handles international format validation.
- Jiff temporal field overflow edge cases resolved.

---

## [v0.8.29] — 2026-07-19

### Added

- **Type-specific input types** — new dedicated input modules for domain-validated
  data types:
  - **IBAN** — `src/iban/mod.rs` with country-specific format validation.
  - **GTIN** — `src/gtin/mod.rs` with 4 format variant support (GTIN-8, -12, -13, -14).
  - **Email address** — `src/email_address/mod.rs` with format validation.
  - **Credit card** — `src/credit_card/mod.rs` with Luhn check and card type detection.
  - **Phone number** — `src/phone_number/mod.rs` with international format validation
    and formatting.
- **Visibility system** — `src/editor/visibility.rs` providing dynamic field
  visibility control, enabling conditional show/hide of form fields based on state.
- **Field semantics** — `src/field_semantic.rs` and `src/editor/semantic.rs` for
  semantic type classification and field-level metadata.
- **Jiff temporal types** — Jiff module refactored from `editor/jiff.rs` to top-level
  `src/jiff/mod.rs` with expanded API surface.
- `TextInput` widget extended with type-specific rendering and cursor management for
  formatted input fields.

### Changed

- **Jiff module promoted** — the Jiff temporal handling code was extracted from the
  editor module to a top-level `jiff/` module, making it a first-class input type.
- **Textinput rendering** — `TextInput` widget updated to support formatted input
  types with mask-like editing behavior.
- **Editor core extended** — `EditorCore` gained support for semantic field
  operations and visibility-aware navigation.
- **Data provider** — `DataProvider` trait extended with visibility and semantic
  query methods.
- **Keybindings** — new keybinding actions for visibility toggling and semantic
  field operations.
- **Crate dependencies** updated with new type-specific modules.

### Fixed

- Jiff temporal field rendering and cursor positioning refined for all temporal
  variants (datetime, date, time).

---

## [v0.8.27] — 2026-07-15

### Added

- **Jiff temporal type integration** — full support for Jiff-based temporal types
  (`Timestamp`, `Zoned`, `Date`, `Time`, `DateTime`) in the form/editor layer:
  - `src/jiff/mod.rs` — Jiff type definitions, formatting, and conversion utilities.
  - `src/editor/jiff.rs` — editor integration for temporal field editing, navigation,
    and validation.
  - `DataProvider` extended with Jiff type metadata queries.
- **Editor movement extended** — cursor movement primitives updated to handle
  temporal field segments (year, month, day, hour, minute, second).
- **Editor display** — display module updated to render temporal field values with
  proper formatting and segment highlighting.

### Changed

- **Editor core** — `EditorCore` extended with Jiff field awareness for cursor
  positioning, selection, and editing operations.
- **Editor mode** — mode handling updated to support temporal field interaction
  patterns.
- **Data provider trait** — new methods for querying temporal field constraints and
  format information.
- Crate dependencies updated: `jiff` crate added.

---

## [v0.8.21] — 2026-07-12

### Added

- **Diagnostics system** — comprehensive validation error/warning display system:
  - `src/diagnostics/mod.rs`, `src/diagnostics/state.rs`, `src/diagnostics/validation.rs`
    — modular diagnostics with typed error/warning states and validation logic.
  - Error messages with styled display in form fields.
  - Colored diagnostic indicators (error/warning shapes) per field.
  - Cursor-capped-at-max behavior for fields hitting their character limit.
- **Form render restructured** — `src/form/render.rs` (2206 lines) split into
  modular sub-modules:
  - `active_line.rs` — active row background rendering.
  - `cursor.rs` — cursor positioning and rendering.
  - `diagnostics.rs` — diagnostic indicator rendering.
  - `fields.rs` — individual field rendering logic.
  - `highlight.rs` — selection highlighting during scroll.
  - `options.rs` — `CanvasDisplayOptions` and configuration.
  - `text.rs` — text content rendering utilities.
  - `tests.rs` — comprehensive render test suite (937 lines).
  - `mod.rs` — module orchestration (275 lines).
- **Textarea state restructured** — `src/textarea/state.rs` (3507 lines) split into
  sub-modules: `api`, `commandline`, `delegate`, `features`, `line_numbers`, `wrap`,
  `tests`, `mod`.
- **Textform state restructured** — `src/textform/state.rs` (1925 lines) split into
  sub-modules: `api`, `keybinding`, `policy`, `tests`, `mod`.
- **Textinput state restructured** — `src/textinput/state.rs` split into
  `src/textinput/state/mod.rs` and `tests.rs`.
- **Navigation projection** — `src/editor/navigation_projection.rs` for semantic
  row/field navigation with projections.
- **Character limit tests** — `tests/character_limit.rs` with comprehensive tests for
  max-length enforcement.
- **Suggestions on fixed-value options** — autocomplete suggestions for fields with
  a fixed set of valid options.
- **Max chars enforcement** — per-field maximum character count with visual feedback.

### Changed

- **Form rendering overhaul** — complete rewrite of form rendering into modular
  architecture with separate concerns for active line, cursor, diagnostics, fields,
  highlight, and text rendering.
- **Editor movement** — `src/editor/movement.rs` significantly expanded with new
  movement primitives and Helix word-motion corrections.
- **Helix word selection** — `src/editor/paradigm/helix_word.rs` updated for correct
  word-boundary behavior.
- **Validation system** — `src/validation/config.rs` and `src/validation/state.rs`
  extended with diagnostics-aware validation pipeline.
- **Editor display** — `src/editor/display.rs` updated for diagnostic-aware display.
- Textarea/textform/textinput state modules all refactored into sub-module
  architecture for maintainability.

### Fixed

- Delete cursor position after field operations.
- Wrapping behavior at the last character of a line.
- Character replacement at max length (replacing last character).
- Form render tests updated for new modular architecture.

---

## [v0.8.20] — 2026-07-09

### Added

- **Text wrapping in text forms** — form text inputs now correctly wrap text within
  their allocated width across all form variants (textform, textarea, textinput).

### Changed

- **Form wrapping logic** — wrapping behavior implemented across 5 refinement
  iterations (`wrapping around the textforms` 1-5) ensuring proper line breaks
  and scroll behavior when text exceeds the available width.
- **Editor navigation** — navigation primitives updated to account for wrapped
  line positions.

---

## [v0.8.19] — 2026-07-09

### Added

- **Undo fix** — fixed undo coalescing in text input operations (`fixed undu`),
  ensuring undo history is properly tracked across edit operations.
- **Cursor positioning** — cursor in canvas rendering fixed for reliable positioning
  across all form surfaces.
- **Max width mask** — mask-based maximum width enforcement fixed for formatted
  input fields.

### Changed

- **Undo coalescing tests** — `tests/undo_coalescing.rs` added with 84-line test
  suite for undo behavior verification.
- **Form render** — form rendering updated with 215-line revision for cursor
  positioning and mask handling.
- **Data provider** — minor updates for mask and width constraint queries.

### Fixed

- Cursor position now correctly stays within visible area when editing at field
  boundaries.
- Undo history no longer gets stale entries from coalesced operations.
- Max-width mask correctly limits input without corrupting existing text.

---

## [v0.8.18] — 2026-07-05

### Added

- **Suggestions dropdown fixes** — the suggestion/autocomplete system received
  significant improvements:
  - Enter key handling in suggestion popup (auto-select on Enter).
  - Extra trailing character removed from autocompleted text.
  - Suggestion validation improved for edge cases.
- **Editor product extensions** — `src/editor/product.rs` updated with new product
  trait methods for suggestion-aware rendering.
- **Textform state** — `src/textform/state.rs` extended for suggestion integration
  with 65 lines of new API surface.

### Changed

- **Form render** — `src/form/render.rs` updated with 54-line revision for
  suggestion dropdown positioning and rendering.
- **Suggestions render** — `src/suggestions/render.rs` overhauled (86 lines) for
  proper suggestion popup display and interaction.

### Fixed

- Suggestions popup no longer appends extraneous characters on autocomplete.
- Enter key correctly accepts the selected suggestion instead of inserting a newline.
- Suggestion popup positioning corrected when form is scrolled.

---

## [v0.8.16] — 2026-07-03

### Changed

- **Better defaults** — default form rendering and keybinding preset values tuned
  for improved out-of-the-box experience:
  - Form field rendering defaults adjusted for consistent padding and spacing.
  - Keybinding presets (Vim, Helix, Emacs, VSCode) updated with refined default
    key mappings.

---

## [0.8.12] - 2026-06-22

### Changed

- **Breaking:** Removed `TextInput::draw_cursor(bool)` builder method — the cursor
  cell is now always rendered directly in the ratatui buffer by the `StatefulWidget`
  implementation, making cursor visibility terminal-agnostic without requiring
  per-widget configuration.
- `StatefulWidget` impl for `TextInput` now unconditionally renders the mode-aware
  cursor cell instead of gating on `self.draw_cursor`.

### Removed

- `TextInput::draw_cursor(bool)` — the public builder setter for toggleable cursor
  drawing is no longer available; cursor rendering cannot be disabled at the widget
  level.

---

## [0.8.11] - 2026-06-22

### Added
- `CanvasDisplayOptions::draw_cursor` — control whether the form renders its
  canvas-owned cursor cell; set to `false` when focus is outside the canvas to let
  the host terminal show an inactive cursor.
- `TextArea::cursor_styles(normal, insert, select)`,
  `TextInput::cursor_styles(normal, insert, select)`, and
  `CommandLine::cursor_styles(normal, insert, select)` builder methods for per-mode
  cursor cell styling.
- `TextInput::draw_cursor(bool)` builder method to toggle canvas-owned cursor drawing.
- `CommandLine` widget now renders its own mode-aware cursor cell directly in the
  ratatui buffer (previously relied on terminal block cursor).

### Changed
- **Cursor rendering moved into widgets**: Form, TextArea, TextInput, and CommandLine
  now render their own cursor cells directly into the ratatui buffer instead of
  relying on `Frame::set_cursor_position()`. This makes cursor visibility
  terminal-agnostic and independent of terminal block-cursor reversal.
- **Form-field background re-enabled**: `DefaultCanvasTheme::input_active()` now
  includes `.bg(Color::DarkGray)`, giving form fields a consistent background color
  across the full row width. The active cursor row extends the same background across
  the entire row, while selection highlighting still takes priority over the field/row
  background.
- `active_text_style()` simplified: uses `theme.input_active()` directly instead of
  `theme.input().patch(theme.cursorline())`. Active fields now use the unified
  `input_active` style consistently.
- Form cursor styling uses direct style application instead of inverted terminal
  block-cursor style (`terminal_block_cell_style` removed).
- `set_cursor_position_scrolled()` refactored into `cursor_position_scrolled()`
  returning `(u16, u16)` — cursor position is calculated by the rendering function
  and applied by the caller.
- Selection highlighting in forms now uses `theme.input()` as the normal-style
  background, removing conditional `is_active` branching that mixed input and active
  styles.
- Form field rendering always applies `active_text_style(theme)` as the paragraph
  base style, providing consistent background for every field cell.
- `render_canvas()`, `render_canvas_with_options()`, `render_canvas_default()` now
  manage cursor internally based on `CanvasDisplayOptions::draw_cursor`.
- Crate version bumped to `0.8.11`.

### Fixed
- Cursor visibility made terminal-agnostic by drawing the cursor cell in the ratatui
  buffer, avoiding inconsistencies across terminals with different block-cursor
  behaviors.
- Form-field background now correctly spans the entire input row width instead of
  only covering typed text.
- Selection highlighting properly overrides active input background (verification
  test added).
- CommandLine cursor no longer conflicts with TextArea cursor — TextArea skips
  cursor rendering when commandline is active.

---

## [0.8.10]

### Added
- `CanvasTheme` trait expanded with `label_active()`, `cursor_insert()`,
  `cursor_select()`, `suggestion_selected()`, `warning()`, `border()`, and
  `border_active()` methods, all returning `ratatui::style::Style`.
- `DefaultCanvasTheme` struct with sensible default colors for all theme roles.
- `CursorManager` struct with `update_for_mode()` and `reset()` methods for managing
  terminal cursor styles per editing mode.
- Form rendering: terminal block-cursor color inversion, cursorline row background
  highlighting, and theme-aware cursor styles per editing mode.
- Form cursor positioning accounts for horizontal scroll offset, left indicator
  columns, and end-of-line right-padding via `set_cursor_position_scrolled`.

### Changed
- **Breaking:** `CanvasTheme` trait gained 7 new required methods (`label_active`,
  `cursor_insert`, `cursor_select`, `suggestion_selected`, `warning`, `border`,
  `border_active`). All implementors must provide these; `DefaultCanvasTheme`
  supplies sensible defaults.
- Insert-mode cursor style changed to `SteadyBlock` (was platform-dependent default).
  Selection mode uses `BlinkingBlock`; command mode uses `SteadyUnderScore`.
- All `CanvasTheme` methods now return full `ratatui::style::Style` (foreground +
  background) rather than individual color components.
- Suggestions dropdown now uses theme-aware styling via `suggestion_selected()` and
  `background()` methods instead of hardcoded colors.

### Fixed
- Cursor position now correctly accounts for horizontal scroll offset, left indicator
  columns, and end-of-line right padding across form rendering and TextInput.
- Selection highlighting preserved during horizontal scroll via
  `clip_line_with_indicator_padded` (preserves `Span` styles across scroll
  boundaries).
- Form cursor no longer lands past the visible area when horizontally scrolled.

---

## [0.8.8]

### Changed
- Version bump only (0.8.5 → 0.8.8); no code changes.

---

## [0.8.5]

### Added
- `AppMode` now implements `Display`, `FromStr`, `Serialize`, and `Deserialize` for
  serde interop with downstream configuration formats like TOML.
- `CanvasKeyAction` now implements `Display`, `FromStr`, `Serialize`, and
  `Deserialize` for serde interop.
- `BuiltinCanvasKeybindingPreset` now implements `Display`, `FromStr` (with
  `ParseBuiltinCanvasKeybindingPresetError`), `Serialize`, and `Deserialize`.
- `TextAreaLineNumberMode` now implements `Display`, `FromStr` (with
  `ParseTextAreaLineNumberModeError`), `Serialize`, and `Deserialize`.
- New `textinput_helix_minimal` and `textinput_vim_minimal` examples demonstrating
  keybinding-paradigm usage with `TextInputState`.
- New `CanvasKeyAction::ExitSuggestions` and `exit_suggestions` keybindings added to
  all built-in presets (Vim, Helix, Emacs, VSCode).
- `EditorCore::is_sequence_pending()`, `TextAreaState::is_sequence_pending()`, and
  `TextFormState::is_sequence_pending()` APIs for detecting multi-key commands in
  flight (key sequences, pending counts, pending operators, literal-char captures).
  Intended for hosts such as tui-pages that need to decide whether to route subsequent
  keys to the editor or to an outer keymap.
- New `gui_utils` module providing shared rendering primitives: `display_width`,
  `slice_by_display_cols`, `effective_right_pad`, `compute_h_scroll_with_padding`,
  and styled-line clipping utilities (`clip_line_with_indicator_padded`,
  `clip_inline_completion_with_indicator_padded`).
- `TextInputState` now exposes `cursor()`, `ensure_visible()`, `take_edited_flag()`,
  `current_cursor_cols()`, and `current_display_text_for_render()` methods for
  display-coordinate-aware cursor management.
- `TextInput` widget gains `suggestion_style()`, `highlight_style()`, and
  `border_type()` builder methods.
- Characterwise selection highlighting in `TextInput` widget rendering, with
  highlight-preserving scroll via `clip_line_with_indicator_padded`.
- `CanvasDisplayOptions::row_input_width` callback for per-row input column-width
  overrides in form rendering.
- Active-row label styling via `label_active()` theme method and cursorline row
  background in form rendering.

### Changed
- `TextFormState` now automatically resynchronizes its internal fixed-field count
  from the data provider instead of panicking when the field count changes
  (`sync_fixed_rows` replaces `assert_fixed_rows`).
- `EditorCore::clamp_current_field_to_count` added as a shared cursor-clamping
  primitive used by both `sync_fixed_rows` and navigation, preventing out-of-bounds
  cursor positions when the field/row count shrinks.
- `DerefMut` on `TextFormState` now calls `sync_fixed_rows` before handing out the
  mutable core reference, so field-count changes by external data providers are
  picked up transparently.

### Deprecated
- **Breaking:** `BuiltinCanvasKeybindingPreset::name()` is deprecated and now panics
  at runtime. The method previously returned a `&'static str`; callers must migrate
  to `Display` / `to_string()`. The deprecated shim will be removed in 1.0.0.

### Fixed
- Fixed panic in `TextFormState` when the data provider's field count changes between
  operations (added dynamic resync via `DerefMut` and `with_fixed_rows`).
- Fixed stale previous-field index in `transition_to_field` when the underlying field
  count had been reduced (now clamped before validation).
- Fixed cursor scroll-at-end-of-line: the cursor now keeps a small trailing margin
  (`END_RIGHT_PAD`) at end of line instead of collapsing the right pad to zero, so
  typing at the end of a line does not pin the cursor to the right border.
- Fixed horizontal scroll calculation to account for right-indicator width when the
  cursor is at end of line, preventing off-by-one scroll jitter.
- Fixed textinput `ensure_visible` no longer resetting `h_scroll` to zero on edit
  when the text fits the viewport.
- Fixed right-indicator visibility in `clip_window_with_indicator_padded` and
  `clip_inline_completion_with_indicator_padded`: indicator now correctly hidden
  when all text fits within the viewport width.
- Fixed inline suggestion suffix not consistently cleared across all TextInput edit
  operations.
- Fixed undo coalescing in TextInput (now properly tracked via `edited_this_frame`
  flag, preventing stale undo history entries).

---

## [0.8.4]

### Changed
- Cargo.toml metadata restructured: `readme`, `repository`, `keywords`, `categories`,
  and `exclude` moved from workspace inheritance to crate-local values. Description
  updated to "Form/textarea/input for TUI".

---

## [0.8.3]

### Changed
- Rust edition reverted from hardcoded `"2024"` to workspace-wide `workspace = true`,
  resolving build issues in workspace contexts.

### Fixed
- Fixed broken `Backend` trait bounds in all examples: `Backend` → `Backend<Error = io::Error>`
  for compatibility with rust-analyzer and newer compiler versions.
- Fixed TOML preset/profile parsing that relied on `str::parse::<Value>()` (broken in
  Rust 2024 edition); replaced with `toml::from_str::<Value>()`.
- Added missing `keybindings` feature requirement to example manifest entries
  (`textarea_vim`, `textarea_normal`, `textarea_syntax`) so they compile correctly
  with `--example`.

---

## [0.8.2]

### Changed
- Rust edition bumped to 2024
- Dependency version bumps: `tracing` 0.1.44, `tracing-subscriber` 0.3.23,
  `once_cell` 1.21.4, `syntect` 5.3.0, `arboard` 3.6, `tokio-test` 0.4.5

### Fixed
- Cleaned up unused variables and dead code in form render and Emacs selection paths

---

## [0.8.1]

### Added
- Canvas keybinding profile overrides for downstream consumers

### Changed
- **Breaking:** Helix mode now clears selection on navigation operations, matching
  upstream Helix behavior. Downstream code that relied on the previous
  selection-preserving behavior should collapse selections explicitly before
  navigating.

### Fixed
- Paste clipboard integration edge case
- Canvas keybinding conflict validation

---

## 0.8.0

### Added

- Added full Helix editing paradigm support when using
  `BuiltinCanvasKeybindingPreset::Helix` via `TextFormState::use_keybinding_preset`
  or `TextAreaState::use_keybinding_preset`. Helix mode uses selection-first editing
  (`d`/`c`/`y`/`p` on the primary selection), `U` for redo, `x`/`X` for line
  selection extension, and collapses the primary selection after normal-mode
  movements. Vim, Helix, and Emacs behaviors are implemented in separate paradigm
  modules (`editor/paradigm/{vim,helix,emacs}`, `textarea/paradigm/{vim,helix,emacs}`)
  with top-level dispatch only.
- Added full Emacs editing paradigm support when using
  `BuiltinCanvasKeybindingPreset::Emacs`. Emacs mode uses mark/region editing
  (`C-SPC` set mark, `C-w` kill region, `M-w` copy region, `C-y` yank, `Esc`
  deactivate mark) with the same shared `nor`/`sel`/`ins` modes as Vim and Helix.
- Added opt-in default textarea command-line integration through
  `TextAreaState::use_default_commandline()`, including built-in `:set number`,
  `:set relativenumber`, `:set nonumber`, `:noh`, `/`, and `?` behavior with
  automatic bottom-row reservation and cursor routing.

### Changed

- `TextAreaState` and `TextFormState` now share a single editing engine on
  `EditorCore` instead of `TextFormState` duplicating the text area's selection,
  delete, change, yank, paste, and operator logic.
- Universal selection primitives (yank selection, delete character range, extract
  characterwise text) moved onto `EditorCore` in `editor/selection.rs` and are used
  by both products.
- Row-structure operations that differ by product are split into
  `editor/rows/fixed.rs` (forms: clear/overwrite slots, field count never changes)
  and `editor/rows/dynamic.rs` (areas: add/remove/merge rows). Each product calls
  its own variant directly; there is no runtime policy branch inside a shared
  function.
- Helix selection helpers (establish/collapse primary selection, exit highlight mode,
  extend selection by line, finish selection edit) are defined once on `EditorCore`
  and shared by both products.
- Renamed the duplicated `collapse_selection_helix` and
  `collapse_helix_selection_to_cursor` into a single paradigm-agnostic
  `collapse_selection_to_cursor`.

### Removed

- Removed `TextFormState`'s duplicated editing logic (selection, delete, change,
  yank, paste, Vim/Helix operators). It inherits the shared engine and keeps only
  form-specific structural handling.

### Fixed

- `d` (delete selection) returns to Normal mode in both products, whether the
  selection was created with `x` or `v`.
- Helix `a` (append) on the last character of a line positions the cursor after the
  character instead of clamping onto it.
- Helix `Esc` no longer collapses the selection; the primary selection persists in
  Normal mode and is collapsed with `;`.
- Text form: deleting a fixed-row selection clears the slot in place instead of
  shifting later fields up, yank leaves select mode, and multi-line paste writes
  into fixed slots without adding or removing rows.

---

## v0.7.5

### Changed

- Split the old form/editor layering into `EditorCore<D>` plus sibling product
  states. `EditorCore` owns shared cursor, mode, selection, keybinding, validation,
  suggestions, and history state; product states own editing policy.
- Added `TextFormState<D>` as the fixed-row product. Its fixed-row policy keeps row
  count stable: Enter/Tab traverse fields, line deletion clears the current field,
  and row insert/remove behavior is not part of the form product.
- `TextFormState<D>` now stores and enforces its initial fixed field count across
  product input, keybinding dispatch, paste, execute, undo, and redo paths. Vim line
  operations such as `dd` and counted `2dd`, plus Helix line-selection deletion such
  as `x` then `d`, clear fixed slots without shifting later fields upward; structural
  textarea operations such as join, line move, line duplicate, cut line, and linewise
  paste are inert for textform.
- `TextAreaState<P>` now owns `EditorCore<P>` directly. Textarea-only behavior such
  as split, join, insert/delete rows, and multiline paste remains textarea policy.
- `TextInputState<P>` now owns a single-row `TextFormState<P>`.
- Moved key-event sequence/count/fallback dispatch to a product-policy layer so
  `TextAreaState` and `TextFormState` share routing without sharing Enter/Tab/row-
  mutation semantics.
- Moved Helix word-selection motion onto `EditorCore`, so `TextFormState` gets Helix
  `w`/`b`/`e` selection highlighting without inheriting textarea row-mutation
  behavior.
- `TextFormState` now distinguishes Helix characterwise selections from linewise
  field selections: characterwise `d`/`c` edits text inside fixed fields, while
  linewise `x d` clears fixed slots without shifting or merging fields.
- Helix paste now works in `TextFormState`: characterwise registers insert into field
  text, while linewise registers write into fixed slots without inserting, removing,
  or shifting rows.
- `TextFormState` keybinding dispatch now uses an explicit fixed-row action policy.
  Shared cursor/text actions still route through `EditorCore`, while structural line
  actions are handled, no-op'd, or rejected without falling through to textarea-style
  row mutation.

### Migration Notes

- Replace `FormEditor`/old fixed-row state imports with `TextFormState`.
- Replace `TextAreaState::editor()` / `editor_mut()` with `TextAreaState::core()` /
  `core_mut()`.
- Replace `TextInputState::editor()` / `editor_mut()` with `TextInputState::form()` /
  `form_mut()`.
- `TextAreaEditor`, `TextInputEditor`, `FormInputEventOutcome`, and the engine-level
  `TextForm` alias were removed. Use `EditorCore<P>` only for internals,
  `TextFormState<P>` for fixed-row forms, and `TextFormEventOutcome` for fixed-row
  form input events.

---

## v0.7.2

### Added

- Added runtime-toggleable textarea line numbers with none, absolute, and relative
  modes. Line numbers are hidden by default.
- Added textarea search APIs for setting a query, clearing search, navigating to
  next/previous matches, and highlighting visible matches.
- Added a reusable Vim/Helix-style command line component with `:`, `/`, and `?`
  modes, submit/cancel events, command history, command registration/parsing helpers,
  and default bottom-row rendering.

### Changed

- Form label, default input, and per-row input visual widths are now configurable
  through `CanvasDisplayOptions`; see `src/form/render.rs`.
- Reorganized public modules around feature ownership:
  - Cursor terminal integration moved from `canvas::canvas::cursor` to
    `canvas::cursor::terminal`.
  - Form rendering moved from `canvas::canvas::gui` to `canvas::form`.
  - Suggestions rendering moved from `canvas::suggestions::gui` to
    `canvas::suggestions::render`.
  - Editor feature helpers moved under `canvas::editor::features`.
  - Editor input helpers moved under `canvas::editor::input`.
- Removed the public `canvas::widgets` module. Form, textarea, and text input modules
  now live directly under `canvas::form`, `canvas::textarea`, and `canvas::textinput`.
- Renamed `AppMode` variants to Helix-style mode labels:
  - `ReadOnly` is now `Nor`.
  - `Edit` is now `Ins`.
  - `Highlight` is now `Sel`.
- Changed built-in keybinding preset section names and canonical mode names to `nor`,
  `ins`, and `sel`. Old preset mode aliases such as `read_only`, `edit`, and
  `highlight` are still accepted when parsing custom presets.

### Migration Notes

Downstream crates should update imports that reference old module paths.

Code matching on `AppMode` should update variant names:

```rust
// Before
AppMode::ReadOnly;
AppMode::Edit;
AppMode::Highlight;

// After
AppMode::Nor;
AppMode::Ins;
AppMode::Sel;
```

```rust
// Before
use canvas::canvas::CursorManager;
use canvas::canvas::gui::render_canvas_default;
use canvas::suggestions::gui::render_suggestions_dropdown;
use canvas::textarea::{TextArea, TextAreaState};
use canvas::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
use canvas::textinput::{TextInput, TextInputEventOutcome, TextInputState};

// After
use canvas::CursorManager;
use canvas::render_canvas_default;
use canvas::suggestions::render::render_suggestions_dropdown;
use canvas::{TextArea, TextAreaState};
use canvas::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
use canvas::{TextInput, TextInputEventOutcome, TextInputState};
```

The crate root continues to re-export the main widget and rendering types:

```rust
use canvas::{
    CursorManager, TextFormState, TextArea, TextAreaState, TextInput, TextInputState,
    render_canvas, render_canvas_default, render_canvas_with_options,
};
```

Use module paths under `canvas::textarea::*`, `canvas::textinput::*`, or
`canvas::form::*` when depending on widget submodules such as textarea syntax
highlighting or providers.

[v0.8.31]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.29...v0.8.31
[v0.8.29]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.27...v0.8.29
[v0.8.27]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.21...v0.8.27
[v0.8.21]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.20...v0.8.21
[v0.8.20]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.19...v0.8.20
[v0.8.19]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.18...v0.8.19
[v0.8.18]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.16...v0.8.18
[v0.8.16]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.12...v0.8.16
[Unreleased]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.31...HEAD
[0.8.12]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.11...v0.8.12
[0.8.11]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.10...v0.8.11
[0.8.10]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.8...v0.8.10
[0.8.8]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.5...v0.8.8
[0.8.5]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.4...v0.8.5
[0.8.4]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.3...v0.8.4
[0.8.3]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.2...v0.8.3
[0.8.2]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.1...v0.8.2
[0.8.1]: https://gitlab.com/filipriec/tui-canvas/-/compare/v0.8.0...v0.8.1
