---
status: live
last-verified: 2026-12-05
verified-by: >-
  Measured on this box (Fedora Workstation 45, `niri` session, Wayland, PipeWire 1.6.12) on
  2026-12-05, NOT copied from the plan or from ADR 0133. §1–§9 as originally written came from the
  `notify-send`/`dbus-monitor` probe; §3a and the §4 note on the ignored check were added later the
  same day by sending real alerts through `session_bus_delivery` itself with the sink watcher
  attached, one send per watcher window. The notification server was identified
  live, not assumed: `gdbus call --session --dest org.freedesktop.Notifications --object-path
  /org/freedesktop/Notifications --method
  org.freedesktop.Notifications.GetServerInformation` answers
  `('quickshell', 'quickshell', '', '1.2')`, and the owner of that bus name is pid 2441, whose
  cmdline is `qs -p /run/user/1000/dms-shell/13e2e34644f9af14` (quickshell, launched by
  `dms run --session`). Every hint row below was captured with `dbus-monitor` on the WHOLE
  session bus — no match rule, because a match rule filters signals only and would have dropped
  the `Notify` method calls themselves — and each row was confirmed present on the bus by its
  `dict entry` before any conclusion was drawn from it. The audio half was read from
  `pactl list sink-inputs` (`media.name`), with `ffplay` on a shipped clip as the positive
  control that the instrument sees a client stream at all. Read in full in this tree:
  `src-tauri/src/attention/delivery/bus.rs` (`alert_payload`, `alert_hints`,
  `session_bus_delivery`, `production`), `src-tauri/src/attention/delivery/plugin.rs` (the cue
  emit and the comment on the absent `.sound()`), `src-tauri/src/attention/delivery/mod.rs`
  (`cue_for`, `cue_trace`), `src-tauri/tests/attention_alert_click.rs` (the `alert_hints` data
  pin and the `a{sv}` signature pin), `src-tauri/tests/attention_alert_survives.rs` (the three
  ignored manual checks), `src/lib/alertSound.ts`, `src/hooks/useAttentionAlertSound.ts`,
  `src/components/settings/GeneralSection.tsx` (`ALERT_SOUNDS`, the `Alert sound` row),
  `src/lib/ipc/events.ts` (`attentionAlertSound`), `public/sounds/README.md`, ADR 0133, and the
  sibling `docs/features/attention-alert-click-known-gaps.md`. In the pinned crate:
  `tauri-utils` 2.10.1 at
  `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tauri-utils-2.10.1/src/mime_type.rs`.
  The magic bytes were read with `xxd -p -l 3` on the three shipped files, and the clip durations
  were re-read with `ffprobe` at 0.132 / 0.999 / 0.162 s (the §4 table's numbers, so that note is
  no longer stale). §5a's renderer probe ran a `WebKit2.WebView` under Python introspection against
  `libwebkit2gtk-4.1.so.0` — the same `.so` `ldd target/debug/archimedes` resolves — with
  `pactl list sink-inputs` polled every 20 ms, and its engine claims were re-read from the pinned
  `wry` 0.57.0 / `tauri-runtime-wry` 2.12.1 sources named in that section. NO packaged build was
  launched, NO `pnpm tauri dev` session was driven, and
  there is no macOS or Windows host on this machine — everything below that says "not measured"
  means exactly that.
---

# Attention alert sound — known gaps

Accepted, unfixed limits and deliberately-unverified scope in the **alert cue**: the
`attentionAlertSound` setting, the `suppress-sound` hint that goes out with every alert but
`"system"`, the `attention-alert-sound` event Rust emits after a non-refused delivery,
`src/lib/alertSound.ts` playing `/sounds/<id>.mp3` with `new Audio()`, and the three CC0 clips in
`public/sounds/`. They live here because the roadmap file that recorded them is deleted on ship and
`docs/roadmap/` is gitignored, so nothing in it is recoverable afterwards. The decision is
[ADR 0133](../decisions/0133-the-attention-cue-is-played-by-the-app-not-the-notification-server.md);
the click route that shares this notification has its own file,
`docs/features/attention-alert-click-known-gaps.md`, and this one says nothing about it.

Read this before concluding that the cue is audible, that `None` is silent, or that anything here
works on macOS or Windows. **The bar for this feature is not "the sound was heard" — it is "what
could not be heard from this box is written down instead of claimed."**

## 1. The cue depends on a live renderer, and on macOS that is an open question

The sound is played by the webview (`playAlertCue` → `new Audio(url).play()`), because ADR 0133
decided the app plays the clip rather than the notification server. That makes an audible alert
contingent on a renderer that is awake enough to run a callback and decode an MP3. A suspended or
dead web process means **no cue at all even though the banner appeared** — the banner is the
server's, the cue is the renderer's, and they fail independently.

**Windows is documented-safe.** Audible pages are exempt from background and intensive throttling in
Chromium, and `WebviewWindow::hide()` does not set `ICoreWebView2Controller.IsVisible` (tauri
#16618), so a hidden window is still a visible page as far as the engine is concerned. That is a
reading of documentation, not a run — see §6.

**macOS is unverified, and the risk is specific.** WebKit enables RunningBoard throttling and, on
macOS 14+, `WKInactiveSchedulingPolicySuspend`, which can suspend the WebContent process outright.
**Whether a native→web event (`app.emit`) resumes a suspended WebContent process is not documented
anywhere** — not in WebKit's docs, not in tauri's, and there is no macOS host in this repository to
ask. If it does not resume, then on macOS 14+ an Attention alert whose window has been idle long
enough to be suspended shows a banner and makes no sound, which is precisely the failure ADR 0133
exists to prevent.

**One half of this is settled, and it is not the half above.** The prior question — may a webview
play a sound nobody gestured for, which is exactly what every cue is — is answered *yes* on all three
platforms by the pinned wry 0.57.0, which sets the engine's autoplay policy to allow-without-gesture
whenever its `autoplay` attribute holds, and that attribute **defaults to `true`** and is never
cleared anywhere in the Tauri stack. See §5a for the measurement on Linux and the exact source
readings for macOS and Windows. What remains open here is suspension, which is a different mechanism:
an engine that is *allowed* to play and a process that is *asleep* are separate questions.

*Mitigation if nobody can test it:* set `backgroundThrottling: "none"` in the window config. Tauri
documents that setting as **macOS/iOS-only** (tauri #5250) — it is a no-op on Linux and Windows, so
it is a targeted fix for the one platform that is unverified rather than a global change. Not
applied here: it would be a shipped configuration change bought with an untested premise in the
other direction, on a platform nobody on this project has run.

## 2. Linux was verified on ONE server, and that server ignores two of the three hints

Everything measured here ran against one notification daemon: **quickshell 1.2** (the DMS shell, on
`niri`, Wayland). Identified live, not assumed — `GetServerInformation` answers
`('quickshell', 'quickshell', '', '1.2')` and the bus name's owner is the `qs` process.

The Desktop Notifications Specification names `sound-file`, `sound-name` and `suppress-sound` and
**declines to say what a server must do with any of them**. A server that honours `sound-file` is
conformant; a server that ignores it is conformant. So the rows below are a property of this daemon,
and the sentence has to stay in the file.

What was measured, on that server, with the hint's arrival on the bus confirmed for each row. The
instrument is `pactl list sink-inputs` polled in a tight loop, timestamped, so each window is
attributable to the send that caused it (one poll is one `pactl` round trip, ~10 ms here, so a
"visible" length is the window in which the sink input was present, accurate to about that):

| Send (`notify-send -a archimedes-probe`) | Hint reached the bus | Sink input |
|---|---|---|
| no hints | — (`urgency`, `sender-pid` only) | `media.name = "quickshell"`, visible 376 ms |
| `--hint=boolean:suppress-sound:true` | yes: `string "suppress-sound"` / `variant boolean true` | **none — silence** |
| `--hint=boolean:suppress-sound:true --hint=string:sound-file:…/pop.mp3` | both, as dict entries | **none — silence** |
| `--hint=string:sound-file:…/pop.mp3` | yes: `string "sound-file"` / `variant string "/home/daniel/…/pop.mp3"` | `media.name = "quickshell"`, visible 383 ms |
| positive control: `ffplay` plays `pop.mp3` directly | n/a | `media.name = "ffplay"`, visible 121 ms — the instrument sees a client stream, and 121 ms against the clip's recorded 0.132 s says the clock is honest |

Verbatim from the capture, the two rows that decide the design:

```text
method call … interface=org.freedesktop.Notifications; member=Notify
   string "archimedes-probe"
   uint32 0
   string ""
   string "probe2 suppress true"
   string "body2"
   array [
   ]
   array [
      dict entry(
         string "suppress-sound"
         variant             boolean true
      )
      dict entry(
         string "urgency"
         variant             byte 1
      )
      dict entry(
         string "sender-pid"
         variant             int64 1894928
      )
   ]
   int32 -1
method return … reply_serial=9
   uint32 82
```

```text
   array [
      dict entry(
         string "sound-file"
         variant             string "/home/daniel/Coding/Fulcrum/archimedes/public/sounds/pop.mp3"
      )
      …
   ]
```

So on this daemon: **`suppress-sound` is honoured and `sound-file` is ignored** — the same
server-owned stream appears with `sound-file` as without it, at essentially the same length, and
adding it to a suppressed alert changes nothing. `sound-name` was measured the same way when ADR 0133
was written (its table: `sound-name:bell` → the same ~310 ms stream as no hints at all) and is not
re-measured in the table above; treat that row as the ADR's, not as this file's. Another server may
behave differently in either direction, and on a server that honours `sound-file` the behaviour of
`suppress-sound` alongside it is that server's choice.

**`notify-send` on this box wants `string:`, not `str:`.** `--hint=str:suppress-sound:true` exits 1
with `Invalid hint type "str". Valid types are int, double, string and byte.` and sends nothing —
observed directly, and the capture for that send contains no `Notify` call at all. ADR 0133 records
the same trap costing a whole probe run: a pass that used `str:` throughout reported silence for
every row, which reads as "the server ignored the hint" when in fact **no hint ever arrived**.
Confirm the hint is in your own `dbus-monitor` capture — as a `dict entry` inside the `Notify` call —
before believing any result about it. Also note the daemon's own stream is attributed
`media.name = "quickshell"`, not to the sending app id, so a stream's label does not identify its
sender; its *presence* does mean something played.

## 3. `suppress-sound` for the five presets is proven at the data level, not by an app run

§2 proves what **a hand-sent hint** does to the server. It does **not** prove what the app sends,
because driving the app into a real Attention alert was not done here (§4). The claim
"`system` sends no hint and the other four send `suppress-sound: true`" rests on the merged
data-level pin in `src-tauri/tests/attention_alert_click.rs`:

- `only_system_sends_no_hint_and_every_other_id_suppresses_the_server_sound` calls `alert_hints`
  directly and asserts the empty map for `"system"` and exactly one key,
  `suppress-sound → Bool(true)`, for `"none"`, `"pop"`, `""` and `"PoP"` — so `"none"` is
  suppressed and is NOT folded into `"system"`, which ADR 0133 requires.
- `the_hint_map_serialises_as_a_dictionary_and_not_a_pair_array` pins the signature to `a{sv}`,
  because a `Vec<(&str, Value)>` would serialise as `a(sv)`, make the whole `Notify` body
  `(susssasa(sv)i)`, and get the call rejected — no alert at all, on every Linux desktop, with no
  other test in the file noticing.

Both are ordinary passing tests, so this claim is as strong as a unit test gets. What is **not**
proven is the last hop: that a real alert emitted by the running app carries that map. The three
pieces are separately true and were never observed end-to-end from the app.

### 3a. The transport half of that hop HAS been observed — through the production function

Added 2026-12-05. §3 was written as though the map Rust builds had only ever been asserted inside a
unit test. It has since been sent for real, on this box, through `session_bus_delivery` — the same
function the app calls — with the sink-input watcher of §2 running alongside (50 ms polls, one
`pactl` round trip each). Two runs, and every send below is timestamped from the shell so a stream
is attributable to the send that caused it rather than to whichever row the reader expects:

- **Run 1** — one watcher window, four sends ~5 s apart at `07:20:52.467`, `07:20:57.563`,
  `07:21:02.620`, `07:21:12.517`. Streams appeared at `07:20:52.622` (399 ms, `quickshell`) and
  `07:21:13.196` (112 ms, `ffplay`) and **nowhere else in the window**. The production `pop` alert
  was sent inside the ~20 s gap between those two streams (the timestamp is the shell's, printed
  before the send, so the send itself lands a second or two later — still well inside the gap).
- **Run 2** — one send per watcher window, `system` then `none`, to remove even the ordering
  argument. Same result: a `quickshell` stream for `system`, nothing for `none`.

| Send | How it was sent | `alert_hints` returned | Sink input |
|---|---|---|---|
| `sound: "system"` | `session_bus_delivery` (run 2, isolated) | `{}` — no key at all | **`media.name = "quickshell"`**, ~0.42 s |
| `sound: "none"` | `session_bus_delivery` (run 2, isolated) | `{suppress-sound: Bool(true)}` | **none — silence** |
| `sound: "pop"` (the shipped default) | `session_bus_delivery` (run 1, row 3) | `{suppress-sound: Bool(true)}` | **none — silence** |
| no hints at all | `notify-send` (run 1, row 1) | — | `media.name = "quickshell"`, ~0.40 s |
| `suppress-sound:true` | `notify-send` (run 1, row 2) | — | **none — silence** |
| control: `ffplay public/sounds/pop.mp3` | run 1, row 4 | n/a | `media.name = "ffplay"`, ~0.11 s |

The control row is what makes the two silent rows mean anything: the instrument sees a short client
stream when one exists, and 0.11 s against the clip's 0.132 s says the clock resolves this cue's own
length. The `system` row is the positive control *for the send* — an alert with no hint does make the
server play, so silence on the other two rows is the hint working and not a notification that never
reached anyone. Every send was `Accepted` (run 2 answered `id` 143 and 144; run 1's `pop` send goes
through a check that panics on a non-`Accepted` outcome, so its acceptance is asserted, not
assumed). The
watcher polls every 50 ms, so a "visible" length here is the presence window ±~50 ms, which is why
the `system` row reads ~0.42 s against §2's 376–383 ms for the same server cue: the same stream,
measured the same way, and both longer than the 0.311 s file because of when the polls land.

This closes the transport half of §3 and the server half of §4's table. It says **nothing** about the
renderer: a test binary has no webview, so whether `new Audio("/sounds/pop.mp3")` audibly plays is
still unobserved (§1, §4, §5). What is now measured rather than pinned is the half that was the
design's actual risk — that the suppression rides the real payload and that the server obeys it.

Two facts that fell out of the `system` row and are worth having in writing:

- **`System default` is audibly NOT silent on this box**, through the production path, not just
  through `notify-send`. That is the measurement behind ADR 0133's "omitting the hint is not the
  silent option", now confirmed against our own payload.
- **The shipped `"pop"` default therefore changes what an existing user hears on upgrade**: from
  quickshell's own `message.oga` (~0.31 s) to this app's 0.132 s clip. The `serde` default is
  `"pop"` by decision (`config/settings_types.rs`, `default_attention_sound`), and this row is the
  evidence that the decision has an audible consequence rather than a nominal one.

## 4. The end-to-end desktop check was NOT run — the recipe is for a human

What cannot be done unattended is driving the app into a real Attention alert: that needs a live
`pnpm tauri dev` window and a Session genuinely paused past the delay. **No such run happened on
this machine, so nothing here claims the cue was audible in the app.** Recorded verbatim instead:

```sh
# Terminal A: watch what the notification server is actually sent.
dbus-monitor "interface='org.freedesktop.Notifications'" > /tmp/attention-sound.dbus.log &
# Terminal B: watch for the cue's own stream, WITH timestamps so a stream can be attributed to a
# send. A cue played by the renderer shows up as media.name = "Playback Stream"; the server's own
# cue shows as media.name = "quickshell". Poll fast — the `pop` cue is ~0.16 s, so `watch -n 0.2`
# is at the edge of resolving it.
while :; do date +%H:%M:%S.%3N; pactl list sink-inputs | grep media.name; sleep 0.05; done
# Then: `pnpm tauri dev`, unfocus the window, let a Session pause past the delay.
```

The `media.name` split separates "our clip played" from "the server played its own thing" — **but on
its own it is not enough, and §5a proves why**: a `Playback Stream` appears from merely constructing
an `Audio` element, and even when `play()` is *refused*. Presence alone can read as success when
nothing was heard. **Confirm the length too** — the numbers in the table below are the corrected
ones from §5a (the clip's `ffprobe` length plus the decoder's ~2-frame padding), and an idle element
sits far above all three.

Try all five settings, one alert each, window unfocused:

| Alert sound | Expect in the bus log | Expect in the sink log |
|---|---|---|
| `System default` | **no** `suppress-sound` key in the `Notify` hints | the server's own stream (`media.name = "quickshell"` here) — nothing of ours |
| `None` | `suppress-sound = true` | **nothing at all** — this is the row that must be silent |
| `Message pop` | `suppress-sound = true` | `media.name = "Playback Stream"`, **~0.16 s** |
| `Chime` | `suppress-sound = true` | `media.name = "Playback Stream"`, **~1.07 s** |
| `Alert` | `suppress-sound = true` | `media.name = "Playback Stream"`, **~0.22 s** |

The three durations are §5a's measured WebKit figures, **not** `public/sounds/README.md`'s
0.132 / 0.999 / 0.162 s: WebKit reports each clip ~46–51 ms (about two MP3 frames) longer than
`ffprobe`, so comparing what you see against the README numbers would have you looking for a stream
~30 ms shorter than the one that actually arrives. The README values are correct as `ffprobe` values
— they were re-read with `ffprobe` on 2026-12-05 and still match exactly — they are just not the
number this probe sees.

A `quickshell` stream on any row but `System default` means the server ignored the suppression and
the user hears two sounds. A `Playback Stream` on `None` means the cue is playing when it must not.
The Settings row's **Play preview** button plays the same file through the same lookup, so it is a
faster check of "can this machine decode this clip at all" — but it proves nothing about the alert
path, which is the one with the focus drop and the event in it.

Three `#[ignore]`d manual checks in `src-tauri/tests/attention_alert_survives.rs` cover what a
person can drive from a terminal without the app: `one_alert_on_the_long_lived_connection_survives_three_seconds`
(the connection half), `a_body_click_arrives_as_an_action_invoked_we_act_on` (the click half), and
`a_production_alert_leaves_the_notification_server_silent` (**the server-silence half** — one alert
with the shipped default id, plus the sink watcher, so a human can see whether the server obeyed the
hint). They are `#[ignore]`d and stay `#[ignore]`d: `cargo test --test attention_alert_survives`
reports `3 ignored; 0 passed`, which is the honest result for a check whose witness is a screen and
an audio stream. A test that "passed" without a desktop would be asserting nothing.

**The server-silence half of that list HAS now been run**, on 2026-12-05, with the watcher of §2
attached: it printed `hints {"suppress-sound": Bool(true)}`, the send was `Accepted`, and **no sink
input appeared** — the §3a result, reached through the shipped check rather than a hand-written one.
That closes nothing in the table above (the table's rows are about the *app*), and it does not make
the check non-ignored: the witness is still a person's ears and a `pactl` output, neither of which
the binary can read. What it establishes is that the check itself runs and says the expected thing on
this desktop.

## 5. The preview plays our file — with no PipeWire/Pulse or a stripped GStreamer there is no decoder

`playAlertCue` hands the URL to `new Audio()` and swallows the rejection at `debug` level
(`src/lib/alertSound.ts`). That is the right behaviour for a cosmetic miss and the wrong behaviour
for verification: on a machine with no PipeWire/Pulse, or a WebKitGTK built without an MP3 decoder,
**the cue is silently absent** — no error the user sees, no log line that says more than
`attention cue playback failed:`.

What was present on this box, confirmed installed: PipeWire **1.6.12** with `pipewire-pulse`
(`pactl info` reports `PulseAudio (on PipeWire 1.6.12)`), WebKitGTK
(`libwebkit2gtk-4.1.so.0.24.6`), and the GStreamer plugins `libgstlibav.so`, `libgstmpg123.so`,
`libgstvorbis.so` in `/usr/lib64/gstreamer-1.0/`. `ffplay`/`ffmpeg`/`ffprobe` are present;
**`mpg123` is not installed as a CLI** — the `mpg123` above is the GStreamer plugin. That list says
the decoders exist here; **§5a is the measurement that the engine actually uses one**, on the same
`libwebkit2gtk-4.1` the app links.

## 5a. The renderer half HAS been probed on this box's own WebKit — and §4's discriminator is wrong

Added 2026-12-05. §5 said the decoders are installed but nothing showed the webview **using** one,
and §4's table tells a person to look for `media.name = "Playback Stream"` as the sign our clip
played. A probe against the same library the app links settles the first and **invalidates the
second**.

The instrument: a `WebKit2.WebView` under Python introspection, loading a page that runs the same
`new Audio(url).play()` `playAlertCue` runs, with `pactl list sink-inputs` polled every 20 ms. It is
the right library and not a look-alike: `ldd target/debug/archimedes` resolves
**`libwebkit2gtk-4.1.so.0`**, the same `.so` this probe loads, and `cargo tree` shows the GTK 3 /
WebKit2GTK 4.1 stack (`gtk 0.18.2`, `wry 0.57.0`), so this is the app's engine, minus Tauri.

### The discriminator in §4 produces a false positive

| Page | `play()` outcome | Sink streams seen |
|---|---|---|
| no `Audio` object at all | not attempted | none |
| `new Audio(url)` constructed, **`play()` never called** | — | `pulsesink probe` ~19 ms + **`Playback Stream` ~2200 ms** |
| `play()` under WebKit's DEFAULT policy (`ALLOW_WITHOUT_SOUND`) | **`NotAllowedError`** | `pulsesink probe` + `Playback Stream` (same pair) |
| `play()` with `autoplay = ALLOW` | **`RESOLVED`** | `pulsesink probe` + `Playback Stream` ~164 ms |

A `Playback Stream` appears from **constructing the element alone**, and it appears when `play()` was
**refused**. So the §4 table's "Expect `Playback Stream`" cannot distinguish "our clip played" from
"the page opened an audio element", and a run that reads that row as success can be fooled. The
`pulsesink probe` stream is WebKit's GStreamer sink probe and is a second such artefact. **The
discriminator that does work is the stream's visible length**, because only a real decode runs for
the clip's own duration:

| Clip | `ffprobe` | `HTMLAudioElement.duration` | sink visible |
|---|---|---|---|
| `pop.mp3` | 0.132 s | 0.183 s | ~164 ms |
| `chime.mp3` | 0.999 s | 1.045 s | ~1066 ms |
| `alert.mp3` | 0.162 s | 0.209 s | ~220 ms |

The idle element's stream sat at ~2200 ms in the runs where it appeared and is unrelated to clip
length, so any of the three lengths above is a real cue. **WebKit reports each duration ~46–51 ms
longer than `ffprobe`** — about two MP3 frames at 44.1 kHz (2 × 26.1 ms), which is the decoder's
padding, and the `Xing` frame count is what `ffprobe` uses here. So §4's expected durations must be
read as **~0.16 s / ~1.07 s / ~0.22 s**, not the README's 0.132 / 0.999 / 0.162; a person comparing
against the README numbers would be looking for a stream ~30 ms shorter than the one that arrives.

### Autoplay is allowed by the pinned stack, on all three platforms

Under WebKit's own default policy (`autoplay = ALLOW_WITHOUT_SOUND`) the call **rejects with
`NotAllowedError`** — which matters because `playAlertCue` calls `play()` with no user gesture, and
the alert fires precisely when nobody is touching the window. What makes the cue work anyway:

- **Linux/BSD:** wry 0.57.0 sets `WebsitePolicies::autoplay(AutoplayPolicy::Allow)` whenever
  `WebViewAttributes.autoplay`, and `autoplay` **defaults to `true`** in wry's own `Default` impl.
  With that policy set, the same page resolves. Three links in that chain were checked rather than
  assumed: `WebViewBuilder::new_with_web_context` starts from `..Default::default()` (wry `src/lib.rs`,
  the `PendingWebview` path Tauri uses); `tauri-runtime-wry` 2.12.1's builder chain calls
  `.with_focused`/`.with_transparent`/`.with_background_throttling` and **never `.with_autoplay`**;
  and `tauri-runtime` 2.12.1's own `WebviewAttributes` has **no `autoplay` field at all**, so there is
  nothing for a Tauri config to set it from. `grep -rn autoplay` across `tauri`, `tauri-runtime` and
  `tauri-utils` finds only a display-name `Permission` variant. So the default survives into the app
  and no user-facing setting can turn it off — which is worth knowing, because it means the cue has
  no engine-side failure mode on Linux.
- **Windows:** `--autoplay-policy=no-user-gesture-required` is appended under the same flag.
- **macOS:** `setMediaTypesRequiringUserActionForPlayback(None)` under the same flag.

That is a source reading for macOS/Windows (no host for either, §7) and a **run** for Linux. So the
gesture question — "can a webview play a sound nobody asked for?" — is answered yes on this engine,
and it is the reason the cue is not silently dead on arrival.

### What this still does not prove

The probe loaded the clip over `file://`. The app loads it from the embedded frontend's custom
protocol, so **§6's bundle MIME-sniffing risk is untouched by this**, and the app's real path also
runs the focus drop, the `attention-alert-sound` event, and the listener — none of which the probe
exercised. This closes "can this engine decode and play our shipped MP3 at all", which is §5's
question. §4's app run remains the open one.

## 6. The bundle serves the clip by content sniffing, not by extension

In a packaged build the asset comes from the embedded frontend, not from disk, and Tauri derives its
MIME type **from the bytes** (`tauri_utils::mime_type::MimeType::parse`, pinned at tauri-utils
2.10.1), falling back to `text/html` when the sniffer does not recognise the file. A clip whose magic
the sniffer does not know is therefore **served as HTML and never decodes** — while working
correctly under `tauri dev`, where Vite serves `public/` from real disk with a real `audio/mpeg`.
That is the one failure mode here that is unique to shipping, and it is invisible to every dev-mode
check.

The first three bytes of each shipped clip, read with `xxd -p -l 3`:

| Clip | First 3 bytes | Size | Recognised as |
|---|---|---|---|
| `public/sounds/pop.mp3` | `494433` (`ID3`) | 2 233 B | MP3 — an `ID3` tag is a recognised magic |
| `public/sounds/chime.mp3` | `494433` (`ID3`) | 12 341 B | MP3 |
| `public/sounds/alert.mp3` | `494433` (`ID3`) | 3 487 B | MP3 |

All three carry an `ID3` header, which the sniffer's MP3 matcher recognises explicitly: `infer`
0.22.0 (`src/matchers/audio.rs`, reached through `tauri-utils`) accepts
`buf[0] == 0x49 && buf[1] == 0x44 && buf[2] == 0x33` (`ID3v2`, i.e. exactly the `494433` above) or
the frame-sync heads `FF FB` / `FF F3` / `FF F2`. **This was checked by magic-byte inspection and by
reading the pinned sniffer — NOT by launching a packaged build**, because no packaged build was run
on this machine. A re-encode that drops the `ID3` tag and lands on an unrecognised head would
silently break the cue in the shipped app only.

## 7. macOS and Windows notifications are silent by design, and the plugin cannot express a custom sound

On both non-Linux routes the alert goes out through `tauri-plugin-notification`, and
`src-tauri/src/attention/delivery/plugin.rs` **deliberately never calls `.sound()`** — it reads like
an omission and is not one:

- **Windows:** `winrt_notification::Sound` has five values a name can parse to
  (`Default|IM|Mail|Reminder|SMS`, plus the loopable `Alarm*`/`Call*` set). Anything else —
  `"Chime"` among them — is a parse error that `.ok()` turns into `None`, which the XML writer
  renders as `<audio silent="true"/>`. **Passing a nice sound name on Windows does not pick a
  different sound, it mutes the toast.**
- **macOS:** no `.sound()` call means `notify-rust` passes `None` to `mac-notification-sys`'s
  `maybe_sound`, which writes `""`, which fails `notify.m`'s
  `if (options[@"sound"] && ![options[@"sound"] isEqualToString:@""])` guard, leaving `soundName`
  `nil` = no sound.

So on both platforms the notification is silent, and **the app's cue is the only sound an Attention
alert makes there** — which makes §1's macOS suspension question the highest-value open item in this
file. **No macOS or Windows run was performed on this machine.** There is no macOS host, and the
mingw target only type-checks the plugin half; it does not run a toast. Every sentence in this
section is a source reading of the pinned crates, and must be cited as one.

## 8. Blind spots inherited from ADR 0038 / ADR 0040, now with a sound attached

These were recorded for the banner; the cue inherits each of them, and a wrong one of these is now
audible rather than merely invisible.

- **The focus drop is window-level while a pause is session-level.** ADR 0038's own words: the
  common case is the dropped one. If the app window holds focus when the countdown expires the alert
  is dropped silently — no banner, no cue — even though the user may be looking at another Space,
  another monitor, or the wrong half of the same window.
- **Exactly one alert app-wide** (ADR 0040): with several Spaces waiting, only the highest-ranked is
  announced, and the rest are displaced rather than queued. With the cue, "displaced" now also means
  "never heard", which is easier to miss than an unseen banner.
- **A reload wipes the renderer's announced set**, so a Session that already alerted can alert
  again after a reload — and now makes noise doing it. Rust's de-duplication is not the renderer's
  memory, and ADR 0039 already accepts the reload case; the cue sharpens it from "a second banner" to
  "a second sound".

## 8a. The NEW-MAIL banner is deliberately soundless, so `system` makes no sound for mail

The mail arrival banner (`mail/sync.rs`, `notify_new_inbox_messages`) hands the delivery seam
`sound: ""`. That is a change, and it closes a defect: the id used to be hardcoded `"pop"`, and the
delivery seam reads that id twice — `alert_hints` to decide whether to mute the notification server,
`sound::play_native` to decide whether to play a clip — so every arrival played a clip the person
never chose, **including when Settings said `none`**. `none` was unreachable for mail: the banner
made its own noise no matter what the dropdown said. The pin is
`src-tauri/src/mail/tests/new_mail_alert.rs`, and it asserts the ABSENCE of a playable id rather
than the presence of a particular one, because "the banner is not the app's sound" is the property
that must not regress.

Two consequences a reader should not have to rediscover:

- **`system` now makes NO sound at all for a mail arrival.** It asks for the notification server's
  own cue, and the banner's `""` sends `suppress-sound: true`, so the server is told to be quiet
  while the renderer — which only knows how to play one of the four shipped clips — has nothing to
  play. This is the same gap §7 describes for the Attention alert on macOS/Windows, arriving by a
  different route. `GeneralSection`'s row already says `system` previews nothing and why.
- **The mail cue is now owned by exactly one place**, the renderer: `useMailNewMailAlert`. It is
  gated on the mute switch AND on `document.hasFocus()` — ADR 0038's rule applied to mail, which the
  banner never respected, so mail landing while the person was reading Fulcrum used to make a noise
  in their face.

⚠ **What was NOT verified.** The Rust half is pinned at the delivery seam and the renderer half is
pinned in `useMailNewMailAlert.test.ts`, but **no run of the whole path was performed**: no real
arrival was watched end to end, and `document.hasFocus()` was not exercised in a real webview — the
frontend tests stub it, as every DOM-focused test in this repo does. §4's recipe is still the
instrument for that, and §8's first bullet applies here too: focus is WINDOW-level, so mail arriving
while the window holds focus but the person is looking at another Space is silent, which is the
documented blind spot rather than a new one.

## 9. Licence, in one line

All three clips are **CC0 1.0** — Kenney *Interface Sounds (1.0)* (`pop.mp3` ← `drop_001`,
`alert.mp3` ← `error_001`) and Robin Lamb *UI Sound Effects* (`chime.mp3` ← `Ding`) — peak-matched to
about −1.5 dBFS and re-encoded from Ogg to MP3; full provenance, verbatim licence strings, the
transformations applied to each file, and the rejected sources are in
[`public/sounds/README.md`](../../public/sounds/README.md), and the summary rows are in
`LICENSES.md`.
