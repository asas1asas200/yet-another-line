# Continuous integration

The checks of `docs/checks.md`, run by GitHub on every change, so that a change that breaks one is
known without anybody's computer running it. One workflow does it, `.github/workflows/check.yml`: on
each pull request, on each push to `master`, and by hand. It adds no check of its own: each of its
two jobs, which run side by side, starts a script a contributor runs too, in the same container
(`scripts/check-in-container`), and what fails there fails the same way here. It holds no secret and
publishes nothing. Before a release, the release check runs on the maintainer's machine as before
(`docs/checks.md`), where the release is made and signed too (`docs/update.md`).

| Job | What it runs | Time |
|---|---|---|
| Quick check | the quick check (`scripts/check --again`) | 7 to 11 minutes |
| Whole check | the whole check, which tests on real Wine (`scripts/check --whole --again`), unless the change is writing alone (`scripts/check-select`) | 20 to 28 minutes |

The times are those of a rehearsal on 2026-12-24, with act (below) on a virtual machine that had
four processors, as GitHub's have; GitHub's own may differ. A run that finds nothing kept by an
earlier one takes longer (below), the quick check by some ten minutes and the whole one by up to
forty.

## Where the jobs run

Each job gets a machine of its own, GitHub's standard Linux runner: Ubuntu 24.04, four processors,
16 GB of memory and 14 GB of disk, free of charge for a public repository. The disk is what is
scarce: the whole check takes 29 GB at its peak, images and builds together. So each job first
removes what the runner brings for projects of other kinds, Android's tools and .NET among it
(`.github/actions/prepare`), and prints what is free before and after.

## What a run keeps for the next

Two things take long to make, and a job that finds them in GitHub's cache does not make them:

- **The check container's image**, for as long as its Dockerfile stays the same: nine to thirteen
  minutes to build in the rehearsal.
- **The test assets**, the archives, the fonts and the Wine source the tests take, and the overlays
  built from it, for as long as what names them stays the same: the Runtimes' manifest, the fonts
  ya-line offers and the patches. They take twelve minutes to make on a cloud machine
  (`docs/checks.md`), most of them downloads from Ubuntu's archive of past days, and longer where
  that is slow. `scripts/fetch-test-assets` checks each file against its checksum, whether it came
  from the cache or not.

GitHub drops what no run took for a week, so the first run after a quiet week makes both again. A
job keeps what it made before the check starts, so that a check that fails loses neither. A pull
request takes what `master` kept; what it keeps itself, only its own later runs see.

## What it costs

Nothing. By GitHub's
[billing rules](https://docs.github.com/en/billing/concepts/product-billing/github-actions), the
standard runners are free in a public repository and take nothing from the minutes an account has
for its private ones; the cache has 10 GB to itself in each repository, of which the image and the
assets take two, and GitHub drops the oldest past that. The rules do not say whether what a public
repository keeps as artifacts counts against its owner's storage, so the workflow keeps none.

## What the workflow may do

- **Read, and no more.** `permissions` gives its token that alone.
- **No secret.** No signing key, and no token but the run's own: a pull request from a fork runs its
  own code, and finds nothing worth taking. `pull_request_target`, which would give it more, is not
  used. A run for somebody who never contributed before waits for the maintainer's approval, as
  GitHub has it for a public repository.
- **Actions by commit.** The workflow uses GitHub's own actions alone, each by its commit and not by
  a tag, which can be moved.
- **No LINE.** No job downloads, installs or runs LINE: `scripts/check-line`, and everything that
  takes an account, stays with the maintainer.

## What it does not prove

What only the release check runs: the AppImages, their Fresh-install runs, and ya-line's tests on
GNOME, Xfce and KDE Plasma; and what that names as pending: LINE itself, a person's login, a call.
Four processors are few besides: a test that waits for a window may fail there that passes on
another machine. So each test that failed runs once more, alone, and one that passes then is a
warning on the run's page, and no failure (`docs/checks.md`).

## When a job fails

The job's log has what failed, with the end of its own log, 300 lines at most, and the run's page
runs the job again where the change was not at fault. The same check runs on your machine, and keeps
each log whole: `scripts/check-in-container` for the quick check, `scripts/check-in-container
scripts/check --test NAME` for a test.

Nothing is held up by a check that fails: a push to `master` is checked after it. A rule in the
repository's settings can ask a pull request to pass the quick check before it is merged.

## Changing the workflow

Look at a change with [actionlint](https://github.com/rhysd/actionlint) and
[zizmor](https://docs.zizmor.sh/), and run a job without GitHub with
[act](https://github.com/nektos/act), on a machine that is thrown away after, as a job installs and
removes what it likes:

```bash
act push -W .github/workflows/check.yml -j quick -P ubuntu-24.04=-self-hosted
```
