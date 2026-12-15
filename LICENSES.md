# Third-party asset licences

This file is **third-party *asset* provenance** — a record of where files bundled
into the app came from and under what terms. It is a fifth surface with a
different job from the project's own licence, and it neither states nor amends
that licence. The project's licensing decision is owned by
[ADR 0085](docs/decisions/0085-the-projects-licence-is-mit-in-spdx-form-and-the-text-ships-in-the-rpm-by-map.md),
which enumerates the four surfaces the MIT identifier lives on
(`bundle.license` in `src-tauri/tauri.conf.json`, `Cargo.toml`, `package.json`,
and the root [`LICENSE`](LICENSE)). Read that ADR for the decision; nothing here
changes it.

For the record, in one line and without restating ADR 0085: **the app itself is
MIT** — `bundle.license: "MIT"` in `src-tauri/tauri.conf.json`, with the licence
text in [`LICENSE`](LICENSE) at the repo root.

## Bundled assets

| Asset | Pack | Author | Licence |
| --- | --- | --- | --- |
| `public/sounds/pop.mp3` | [Interface Sounds (1.0)](https://opengameart.org/content/interface-sounds) | Kenney | [CC0 1.0](http://creativecommons.org/publicdomain/zero/1.0/) |
| `public/sounds/alert.mp3` | [Interface Sounds (1.0)](https://opengameart.org/content/interface-sounds) | Kenney | [CC0 1.0](http://creativecommons.org/publicdomain/zero/1.0/) |
| `public/sounds/chime.mp3` | [UI Sound Effects (Button Clicks, User Feedback, Notifications)](https://opengameart.org/content/ui-sound-effects-button-clicks-user-feedback-notifications) | Robin Lamb | [CC0 1.0](http://creativecommons.org/publicdomain/zero/1.0/) |

Per-file provenance — exact source URLs, upstream filenames, the transformations
applied, and the measured durations — lives next to the files in
[`public/sounds/README.md`](public/sounds/README.md). That file is the detail;
this one is the index.

## Packaging note — do not "fix" this

Only `LICENSE` is mapped into the rpm
(`bundle.linux.rpm.files` → `/usr/share/licenses/fulcrum/LICENSE`; see ADR
0085 for why that mapping exists). **`LICENSES.md` therefore ships in neither the
rpm nor any other bundle**, and neither does this file serve as a licence document
anywhere.

That is correct and should be left alone: both source packs are CC0, and **CC0
requires no attribution**, so no bundled product needs to carry this text for the
licence claim to hold. Please do not add these files to `bundle.linux.rpm.files`
or to any other bundle surface to make them "visible" — doing so would imply the
assets need attribution, which they do not.

(For completeness: `public/sounds/README.md` sits under `public/`, so Vite copies
it into `dist/sounds/` and it is embedded with the frontend assets. That is a
side effect of provenance living next to the files it describes, not a packaging
requirement — nothing reads it at runtime.)
