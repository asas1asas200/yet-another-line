# Long-lived processes run from the data directory, not from the AppImage

An AppImage's mount disappears when the process that opened it exits, and a Session must survive
closing the Launcher window and replacing the AppImage file. So on start ya-line copies its static
binary, and unpacks the Managed runtime, into the user's data directory, and runs the Supervisor
and Wine from there.

## Consequences

The copy costs disk space and must be kept in step with the AppImage's version: a newer AppImage
finding an older Supervisor still running has to say so and offer a restart instead of replacing it
underneath a live Session.
