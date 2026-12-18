import { expect, test } from '@playwright/test'
import { LANGUAGES, STATUS, count, open, statusLine, tr } from './fake'

/**
 * The About tab (docs/launcher.md), in each language: the first-run notice's statement with the
 * terms of use, ya-line's version, the selected Runtime with its version, the application's
 * version, ya-line's licence with its text, and the components the AppImage carries by group, as
 * `ya-line about` reports them; a build that carries no list, or one that cannot be read, says so.
 * /
 */

const STOPPED = statusLine({
  state: 'stopped',
  installed: 'yes',
  stamp: 'fresh',
  'application.version': '1.0.0',
  'application.compatibility': 'works',
  'runtime.state': 'ready',
  'runtime.version': '11.21',
})

const ABOUT = [
  '@@about version=0.1.0+1a2b3c4d5e6f licence=MIT components=5 texts=usr/share/ya-line/licences',
  '@@component group=ya-line name=ya-line version=0.1.0 licence=MIT',
  '@@component group=window name=tauri version=2.11.6 licence="Apache-2.0 OR MIT"',
  '@@component group=frontend name=vue version=3.5.47 licence=MIT',
  '@@component group=library name=libgtk-3-0 version=3.24.33-1ubuntu2.2 licence="LGPL-2+, LGPL-2.1+"',
  '@@component group=runtime name=Wine version=11.21 licence=LGPL-2.1-or-later source="https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz, built by https://github.com/Kron4ek/Wine-Builds/releases/tag/11.21"',
  '@@attribution name="Twemoji Mozilla" licence="CC BY 4.0 and Apache License 2.0" licence.url=https://creativecommons.org/licenses/by/4.0/ text="Twemoji Mozilla 0.7.0. Emoji art from Twemoji, under CC BY 4.0. Changed by ya-line."',
  'MIT License',
  '',
  'Copyright (c) 2026 yet-another-line contributors',
]

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)
  const code = language.locale.startsWith('ja')
    ? 'ja'
    : language.locale.startsWith('zh')
      ? 'zh-TW'
      : 'en'

  test.describe(`in ${language.name}`, () => {
    test.use({ locale: language.locale })

    test('About carries the statement, the versions, ya-line’s licence and the components by group', async ({
      page,
    }) => {
      await open(page, {
        status: [STOPPED],
        responses: { about: { lines: ABOUT } },
      })
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-about').click()
      const about = page.getByTestId('about')
      await expect(about.getByTestId('about-statement')).toHaveText(t('notice.text'))
      await expect(about.getByTestId('about-terms')).toHaveText(t('notice.terms'))
      await expect(about.getByTestId('about-ya-line')).toHaveText('0.1.0+1a2b3c4d5e6f')
      await expect(about.getByTestId('about-runtime')).toHaveText(
        t('settings.about.runtimeWithId', {
          runtime: t('status.summary.wine', { version: '11.21' }),
          id: 'kron4ek-11.21-wow64',
        }),
      )
      await expect(about.getByTestId('about-application')).toHaveText('1.0.0')
      await expect(about.getByTestId('about-licence')).toHaveText('MIT')
      await about.getByTestId('about-licence-panel').click()
      await expect(about.getByTestId('about-licence-text')).toContainText('MIT License')
      await expect(about.getByTestId('about-licence-text')).toContainText(
        'Copyright (c) 2026 yet-another-line contributors',
      )
      await expect(about.getByTestId('about-components-text')).toHaveText(
        t('settings.about.listed', { count: '5', texts: 'usr/share/ya-line/licences' }),
      )
      for (const [group, size] of [
        ['ya-line', '1'],
        ['window', '1'],
        ['frontend', '1'],
        ['library', '1'],
      ] as const) {
        await expect(about.getByTestId(`about-group-${group}`)).toContainText(
          t(`settings.about.groups.${group}`, { count: size }),
        )
      }
      await expect(about.getByTestId('about-group-image')).toHaveCount(0)
      // The full variant's Runtime, with where the source of its build is.
      await expect(about.getByTestId('about-group-runtime')).toContainText(
        t('settings.about.groups.runtime', { count: '1' }),
      )
      await about.getByTestId('about-group-runtime').click()
      await expect(
        about.getByTestId('about-group-runtime').getByTestId('about-component-source'),
      ).toHaveText(
        t('settings.about.source', {
          source:
            'https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz, built by https://github.com/Kron4ek/Wine-Builds/releases/tag/11.21',
        }),
      )
      await about.getByTestId('about-group-library').click()
      const row = about.getByTestId('about-group-library').getByTestId('about-component')
      await expect(row).toHaveCount(1)
      await expect(row).toContainText('libgtk-3-0')
      await expect(row).toContainText('3.24.33-1ubuntu2.2')
      await expect(row).toContainText('LGPL-2+, LGPL-2.1+')

      // The credit a font ya-line offers asks for.
      await expect(about.getByTestId('about-attribution')).toHaveText(
        'Twemoji Mozilla 0.7.0. Emoji art from Twemoji, under CC BY 4.0. Changed by ya-line.',
      )
      await expect(about).toContainText(t('settings.about.fonts'))

      // The terms open from here too.
      await about.getByTestId('about-terms').click()
      await expect.poll(() => count(page, `notice --open-terms ${code}`)).toBe(1)
    })

    test('About says when a build carries no list of its components, or cannot read it', async ({
      page,
    }) => {
      const withAbout = (line: string) => ({
        status: [STATUS.notInstalled],
        responses: { about: { lines: [line, 'MIT License'] } },
      })
      await open(page, withAbout('@@about version=0.1.0+1a2b3c4d5e6f licence=MIT components=none'))
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-about').click()
      await expect(page.getByTestId('about-components-text')).toHaveText(t('settings.about.none'))
      await expect(page.getByTestId('about-application')).toHaveText(
        t('status.summary.notInstalled'),
      )
      // The selected Runtime is named even before it is installed.
      await expect(page.getByTestId('about-runtime')).toHaveText(
        t('settings.about.runtimeWithId', {
          runtime: t('status.summary.notInstalled'),
          id: 'kron4ek-11.21-wow64',
        }),
      )
      await open(
        page,
        withAbout(
          '@@about version=0.1.0+1a2b3c4d5e6f licence=MIT components=unreadable reason="usr/share/ya-line/components.tsv, line 3: no component"',
        ),
      )
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-about').click()
      await expect(page.getByTestId('about-components-text')).toHaveText(
        t('settings.about.unreadable', {
          reason: 'usr/share/ya-line/components.tsv, line 3: no component',
        }),
      )

      // A ya-line that could not say: unknown, never a count of none.
      await open(page, {
        status: [STATUS.notInstalled],
        responses: { about: { lines: [], exitCode: 2 } },
      })
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-about').click()
      await expect(page.getByTestId('about-failed')).toBeVisible()
      await expect(page.getByTestId('about-components-text')).toHaveText(t('settings.unknown'))
      await expect(page.getByTestId('about-ya-line')).toHaveText(t('settings.unknown'))
    })
  })
}
