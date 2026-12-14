# Launcher window guidelines

The Launcher window looks like a stock Vuetify application and says little.

## Look

- Use Vuetify components with their default styling. Write a custom component only when no stock
  one fits.
- Name colours by their Material Design names (`primary`, `error`, `grey-lighten-2`), not by hex
  value.
- A colour answers a question the user has: is it running, did it fail. Decoration gets no colour.
- Actions use `primary`. Things that identify, such as the product or the current Environment, use
  the accent colour.
- Buttons are large enough to hit without aiming: the default size or larger.
- A dialog with tabs keeps one fixed height across its tabs.

## Words

- Short. A label where a label will do, one sentence where one will do.
- Every string comes from the translation files: English, Traditional Chinese, Japanese.

## Truth

- Show only what a check has confirmed. Unknown is displayed as unknown.
- A loading state says it is loading. An empty or zero value is never shown while the real one is
  on its way.
- A control that cannot be used stays visible and disabled, with a tooltip that says why.
- Progress shows real step names, and real numbers when they exist; otherwise an indeterminate bar.
