# ReXen Center

- **Dialogs** (`crates/xenadmin`): read `.claude/skills/dialogs/SKILL.md`
  before adding or changing one.
  - An auto-sized dialog is sized to its contents every frame. A vertical
    `ui.separator()` in a row makes it as tall as the main window, and so
    does anything else that takes all the height it is given: use
    `controls::divider_gap` and `controls::paint_divider` instead.
