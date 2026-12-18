# ya-line runs LINE on a pinned Wine build of its own

LINE updates itself on every launch and has stopped working on particular Wine versions within a
day of a release, while each distribution ships whatever Wine it has. So ya-line downloads a pinned,
checksummed Wine build (the Managed runtime) into the user's data directory, and the Compatibility
list names the build to use. The System runtime stays available as an opt-in.

## Consequences

A first install downloads a few hundred megabytes. The project takes on the duty of moving the pin
when Wine fixes security or compatibility bugs.
