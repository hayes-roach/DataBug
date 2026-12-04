# Reliable quotes on dead-key keyboards

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `'` and `"` type reliably in the query console on keyboard layouts where those keys are dead keys (US-International and similar).

**Architecture:** A settings flag, *Type ' and " directly*, tells the editor to treat a quote-key release with no text as a dead key, insert the literal quote, and rewrite the next key to its plain US character. The rewrite happens in `DataBugApp::raw_input_hook`, before egui consumes the events; while the flag is on and the editor is focused, the editor also keeps IME off so dead keys arrive as key events instead of XIM `Commit` events. No egui or winit patch is needed. With the flag off, behavior is unchanged.

**Tech Stack:** Rust 1.89+, egui/eframe 0.31.1, existing `Settings` JSON store.

---

## Root cause

On X11 with the US-International layout, the apostrophe key is `dead_acute`. Winit reports the press as `Event::Key { key: Quote, physical_key: Quote }` with no `Event::Text`. The next key press either:

- composes to an accented character (`'` + `a` → `á`, `'` + `s` → `ś`), or
- is cancelled because there is no accented form (`'` + `b`), so both the quote and the letter disappear.

A literal quote only appears when the next key is Space (`'` + Space → `'`) or another dead key. That is why the same key “works sometimes” and not others.

There is a second path: once egui's `TextEdit` asks for the IME, XIM composes the same sequence into an `Event::Ime(ImeEvent::Commit("á"))` with no key press to inspect. The fix therefore rewrites raw events **and** keeps XIM off while the option is on, so every composition arrives as a key and text the editor can see. The editor cannot fix this after egui's `TextEdit` sees the events, so it must rewrite them first.

## Files

- Modify: `crates/databug-app/src/editor.rs` — dead-key state, event rewrite, `plain_key` helper, tests.
- Modify: `crates/databug-app/src/store.rs` — `Settings.literal_quotes` (serde default false).
- Modify: `crates/databug-app/src/app.rs` — settings checkbox and pass the setting to the editor.
- Modify: `CHANGELOG.md` — one line under *Unreleased*.
- Modify: `docs/features.md` — document the option and the accent trade-off.
- Create: `docs/plans/2026-12-04-editor-dead-key-quotes.md` — this plan.

## Task 1: Failing tests for the quote event rewrite

- [ ] **Step 1: Add the event helpers and five tests**

In `crates/databug-app/src/editor.rs`, inside `mod tests`, add:

```rust
/// A key event as egui-winit makes it for a dead quote key: the logical
/// key is `Quote` and there is no `Text` event after the press.
fn quote_key(pressed: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key: Key::Quote, physical_key: Some(Key::Quote), pressed, repeat: false, modifiers }
}

fn key(key: Key, physical: Key, pressed: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: Some(physical), pressed, repeat: false, modifiers }
}
```

Add tests named `literal_quotes_keep_dead_key_quotes_plain`, `literal_quotes_keep_a_space_after_the_quote`, `literal_quotes_recover_a_cancelled_composition`, `real_quotes_are_not_doubled`, and `dead_quotes_still_compose_when_the_setting_is_off`. They cover:

- `'` + `a` → `'a` (not `á`) when the setting is on;
- `'` + Space → `' ` (one quote and a real space);
- `'` + `b` → `'b` (the cancelled composition does not eat both);
- a plain-layout quote (`Key::Quote` followed by `Text("'")`) is not doubled;
- with the setting off, `'` + `a` still composes to `á`.

- [ ] **Step 2: Run the tests and confirm the new ones fail**

Run: `cargo test -p databug --bin databug editor::tests -- --nocapture`

Expected before the fix: the four literal-quote tests fail because the text is `á`, empty, or doubled; the “setting off” test passes.

## Task 2: Implement the rewrite

- [ ] **Step 1: Add editor state and the setting setter**

Add `literal_quotes: bool`, `quote_down: Option<(Modifiers, bool)>`, and `pending_quote: bool` to `Editor`, initialize them in `Editor::new`, and add:

```rust
pub fn set_literal_quotes(&mut self, on: bool) {
    if self.literal_quotes != on {
        self.literal_quotes = on;
        self.quote_down = None;
        self.pending_quote = false;
    }
}
```

- [ ] **Step 2: Add `plain_key`**

Add a free function that maps `Key::A`…`Key::Z`, digits, Space and US punctuation to their plain characters, honoring Shift. This is only used immediately after a dead quote, because the setting is for US-style dead-key layouts; it is not a general input remapper.

- [ ] **Step 3: Add `rewrite_quote_events`**

Call it from `DataBugApp::raw_input_hook`, before `immediate_wheel` and before egui runs:

```rust
if let Some(tab) = self.tabs.get_mut(self.active) {
    let focused = ctx.memory(|m| m.has_focus(tab.editor.id));
    tab.editor.set_literal_quotes(self.settings.literal_quotes);
    tab.editor.rewrite_quote_events(&mut raw_input.events, focused);
}
```

The method walks the raw event list and:

1. Records a quote press in `quote_down`.
2. Keeps the `Text("'")`/`Text("\"")` of a real quote and clears `quote_down`.
3. On a quote release with no text, pushes a synthetic `Text("'")`/`Text("\"")` and sets `pending_quote`.
4. On the next key press, replaces its composed text with `plain_key(...)`, using the composed text only to recover Caps Lock case.
5. Drops the dead-key composition text (`´`, `¨`, …) that would otherwise duplicate the quote.

At the end of `Editor::show`, when the setting is on and the editor has focus, set `ctx.output_mut(|o| o.ime = None)` so XIM does not turn the next key into an IME `Commit` with no key event to rewrite. Other text fields still get the IME when they have focus.

## Task 3: Settings and wiring

- [ ] **Step 1: Store the flag**

Add to `Settings`:

```rust
#[serde(default)]
pub literal_quotes: bool,
```

and set `literal_quotes: cfg!(target_os = "linux")` in `Default for Settings`. Linux is where the input method composes or cancels the quote sequence; on plain-US layouts the flag has no effect because the quote arrives as text, and Windows/macOS keep their existing behavior. Users who want dead-key accents can turn it off.

- [ ] **Step 2: Add the checkbox**

In the settings dropdown, after the completion checkbox:

```rust
changed |= crate::theme::checkbox(ui, p, &mut self.settings.literal_quotes, "Type ' and \" directly")
    .on_hover_text("For keyboards where those keys are dead keys, such as US-International.\nThe next key is typed plainly, so 'select' stays ASCII; use AltGr or another dead key for accents.")
    .changed();
```

- [ ] **Step 3: Hand the flag to the editor**

In `DataBugApp::raw_input_hook`, before the event rewrite:

```rust
tab.editor.set_literal_quotes(self.settings.literal_quotes);
```

The call before `tab.editor.show(...)` is harmless and keeps the flag in sync for screenshot scenes that inject events later.

## Task 4: Docs and local verification

- [ ] **Step 1: Update the changelog and features page**

Add one *Unreleased* line describing the option and the accent trade-off. In `docs/features.md`, add a short paragraph next to the editor settings: the option is for layouts where quotes are dead keys; with it on, the next key is plain, and accents are typed with AltGr or another dead key.

- [ ] **Step 2: Run the focused tests**

Run: `cargo test -p databug --bin databug editor::tests -- --nocapture`

Expected: all editor tests pass.

- [ ] **Step 3: Run the full checks**

Run each and require success:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release
```

- [ ] **Step 4: Exercise the UI on X11**

Run the release build against a scratch home and a SQLite console. With the setting on, send the physical apostrophe key (keycode 48 on the test layout) followed by `a`, `s`, `b`, Space, and another quote; confirm the editor shows `'a`, `'s`, `'b`, `' ` and `''`. With the setting off, confirm `'a` still composes to `á`.

- [ ] **Step 5: Review the diff and wait for approval to commit**

Run: `git diff`

Do not commit or push until the user approves the diff. After approval, commit with a Conventional Commit title, push the branch, and open the PR against `main` from the user's GitHub account.
