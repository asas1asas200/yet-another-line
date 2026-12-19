# Launcher window guidelines

The Launcher window looks like a stock Vuetify application and says little.

## Look

- The window is dark; a light theme waits until the window offers a choice between the two.
- Use Vuetify components with their default styling. Write a custom component only when no stock
  one fits.
- Name colours by their Material Design names (`primary`, `error`, `grey-lighten-2`), not by hex
  value. Each theme colour is the first step of its hue whose text reads at 4.5:1 or more on a
  tonal button's tint (`launcher/src/plugins/vuetify.ts`).
- A colour answers a question the user has: is it running, did it fail. Decoration gets no colour.
- A button's colour says what pressing it does, not how important it is:
  - it does what it names, and something moves forward (Install, Start, Repair, Download, Try
    again): `primary`;
  - it undoes, stops or replaces something (Stop, Reinstall, Roll back): `warning`;
  - it destroys something that cannot be had back (Wipe): `error`, behind a dialog that names what
    goes;
  - it only takes the user somewhere else, opens a page, a folder or a dialog, copies, goes back or
    cancels: no colour, a grey button with an icon and its label;
  - it is a tool on one row of a list, such as removing a drive that can be added again: an icon
    button with no colour and its name as the tooltip.
  Every button with a label is `variant="tonal"`, coloured or not, so that it has a shape and reads
  as a button; `text`, `flat` and `outlined` are not used for one (a label alone, as `text` drew
  it, read as plain text). Only an icon button, a tool of a row, a dialog's close or the window's
  settings, is an icon alone. Things that identify, such as the product or the current
  Environment, use the accent colour.
- Buttons that stand together as one group, as the reset levels in their column or Show and Stop
  side by side, have one width.
- Buttons are large enough to hit without aiming: the default size or larger.
- Cards and dialogs have a border rather than a shadow, which a dark background swallows.
- What has room to grow, as the settings with their tabs, is a view of the window, not a dialog: it
  fills the window and follows its size, and its content scrolls inside it. A dialog is for a short
  question, as the Wipe's confirmation.

## Words

- Short. A label where a label will do, one sentence where one will do.
- Every string comes from the translation files: English, Traditional Chinese, Japanese.

## Truth

- Show only what a check has confirmed. Unknown is displayed as unknown.
- A loading state says it is loading. An empty or zero value is never shown while the real one is
  on its way.
- A control that cannot be used stays visible and disabled, with a tooltip that says why.
- Progress shows real step names, and real numbers when they exist; otherwise an indeterminate bar.
