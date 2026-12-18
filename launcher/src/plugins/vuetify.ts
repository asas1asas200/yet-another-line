import 'vuetify/styles'
import { createVuetify } from 'vuetify'
import { aliases, mdi } from 'vuetify/iconsets/mdi-svg'
import colors from 'vuetify/util/colors'

/**
 * The window is dark (docs/ui-guidelines.md). Colours by their Material Design names, each the
 * first step of its hue whose text on a tonal button's tint reads at 4.5:1 or more: an action that
 * does what it says uses `primary`, one that undoes or replaces uses `warning`, one that destroys
 * uses `error`; what identifies, such as the product or the Environment, uses `accent`.
 */
export default createVuetify({
  icons: { defaultSet: 'mdi', aliases, sets: { mdi } },
  theme: {
    defaultTheme: 'dark',
    themes: {
      dark: {
        dark: true,
        colors: {
          primary: colors.blue.lighten1,
          accent: colors.teal.lighten2,
          error: colors.red.lighten2,
          warning: colors.orange.darken1,
        },
      },
    },
  },
})
