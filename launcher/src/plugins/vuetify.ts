import 'vuetify/styles'
import { createVuetify } from 'vuetify'
import { aliases, mdi } from 'vuetify/iconsets/mdi-svg'
import colors from 'vuetify/util/colors'

/**
 * Colours by their Material Design names: actions use `primary`; what identifies, such as the
 * product or the Environment, uses `accent`.
 */
export default createVuetify({
  icons: { defaultSet: 'mdi', aliases, sets: { mdi } },
  theme: {
    defaultTheme: 'light',
    themes: {
      light: {
        colors: {
          primary: colors.blue.darken2,
          accent: colors.teal.darken1,
        },
      },
    },
  },
})
