# jiv

Read the `AIDEV-NOTE:` comments (`grep -rn AIDEV-NOTE src`) before changing the engine.

- The rule that must hold: rendered pixels are never the input of another edit. Everything is
  `render(source, recipe)`.
- `src/commands.rs` is the only place keys are defined.
- `geometry`, `render`, `adjust`, `tone`, `histogram`, `shapes`, `metadata`, `jpeg`, `recipe` and `save`
  know nothing about the interface.
- Tests: `tests/engine.rs` for the promises about quality, `tests/ui.rs` for the real app driven by
  key events. Copy and paste, window placement and the side windows can only be checked by hand.
