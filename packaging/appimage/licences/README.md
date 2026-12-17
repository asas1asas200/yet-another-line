# Licence texts the AppImage's build cannot find in its sources

`packaging/appimage/components.mjs` puts these into the image beside the list of what it carries
(`docs/appimage.md`). The build has no network, so they are kept here, each as published at the
address given; a new pin of a tool brings its text along.

| Folder | What | From |
|---|---|---|
| `appimage-runtime/LICENSE` | The AppImage runtime appimagetool puts in front of the image, release `20251108` (`container/Dockerfile`), which names the libraries linked into it | `https://raw.githubusercontent.com/AppImage/type2-runtime/20251108/LICENSE` |
| `appimage-runtime/libfuse-LGPL2.txt` | libfuse, linked into the runtime | `https://raw.githubusercontent.com/libfuse/libfuse/master/LGPL2.txt` |
| `appimage-runtime/squashfuse-LICENSE` | squashfuse, linked into the runtime | `https://raw.githubusercontent.com/vasi/squashfuse/master/LICENSE` |
| `appimage-runtime/zstd-LICENSE` | zstd, linked into the runtime | `https://raw.githubusercontent.com/facebook/zstd/dev/LICENSE` |
| `appimage-runtime/zlib-LICENSE` | zlib, linked into the runtime | `https://raw.githubusercontent.com/madler/zlib/develop/LICENSE` |
| `linuxdeploy-plugin-gtk/LICENSE.txt` | The GTK plugin, whose hook the image carries, commit `dda522bce373` (`container/Dockerfile`) | `https://raw.githubusercontent.com/tauri-apps/linuxdeploy-plugin-gtk/dda522bce37387f1b853d9095713bfaa924c8423/LICENSE.txt` |
| `spdx/ID.txt` | The standard text of a licence, by its SPDX identifier, for a crate or package whose source ships none of its own | `https://raw.githubusercontent.com/spdx/license-list-data/main/text/ID.txt` |

musl's text, linked into the runtime and into the static `yal`, is the build container's
(`/usr/share/doc/musl/copyright`).
