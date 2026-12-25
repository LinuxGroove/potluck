# Potluck on Android

A first build to try on a phone or tablet. Its app id is its own (`com.linuxgroove.potluck.test`), so it never gets in the way of one from a store later.

## Installing it

You need a phone with a 64-bit ARM processor (nearly all since 2017), Android 8 or newer and Vulkan 1.1. It takes about 300 MB.

1. On the phone, open [the releases](https://github.com/LinuxGroove/potluck/releases) in a browser.
2. Under the newest one, open **Assets** and tap the file ending in `-arm64.apk`. It's added about ten minutes after the release comes out.
3. Open the download. The first time, Android says your browser isn't allowed to install apps: tap **Settings**, turn on **Allow from this source**, and go back.
4. Tap **Install**. If Play Protect says it doesn't know the app, choose **More details**, then **Install anyway**. It's right not to know it: this build is signed with a test key, not a store's.
5. Open **Potluck**. The first start takes longest, while the phone gets its shaders ready.

A newer build installs over the last one the same way and keeps your worlds. Uninstalling deletes them.

For a build newer than the last release, open [the Android workflow's runs](https://github.com/LinuxGroove/potluck/actions/workflows/android.yml) signed in to GitHub, pick the newest with a green check and tap the `-arm64.apk` under **Artifacts**.

With a computer instead: turn on USB debugging on the phone, then `adb install -r potluck-VERSION-arm64.apk`.

## Playing

| To | Do |
|---|---|
| Walk | The stick on the left, or a drag anywhere on that side |
| Look | The stick on the right, or a drag anywhere clear of it |
| Break, dig, hit | Hold the button at the top of the ring round the right stick; it says **Break**, **Mine**, **Chop** or **Hit**, and dragging from it aims. Pushing the stick out onto it works too |
| Put down, use, ride, open | The button beside it, which says what it would do; with nothing to use or put down it isn't there |
| Use something with a block in hand | **Use**, beside the thing's name |
| Jump; fly up in creative | **Jump**; tap twice to start or stop flying, hold to rise |
| Sneak; fly down | Tap **Sneak** to stay down and **Stand** to get up, or hold it; hold it to fly down |
| Run | Tap **Run**, or push the stick out onto it |
| Change what's in hand | Tap the hotbar |
| Backpack | **Bag**, at the end of the hotbar |
| Map | Tap the minimap |
| Menu, chat | The two buttons at the top left |
| See how a creature was made | **Look inside**, beside its name |
| Make the buttons fainter | Settings, Controls, **Buttons on the screen**: Faint, Clear or Bold |
| In menus | Tap to choose, drag to scroll; **Back** at the top left, or Android's own |
| Settings | Drag a slider, or tap where you want it; tap ‹ and › to change a choice |
| Backpack and chests | Drag things where you want them, or tap one and then a square. Hold a finger on a stack to take half; with something picked up, hold on a square to put down one |
| On the map | Drag to move, two fingers to zoom, tap to pick a spot |

A Bluetooth or USB gamepad works too, as on the desktop.

## What isn't there yet

- Creations' own buttons (the balloon's burner, a mini game's moves) need a gamepad.
- Copying and pasting, and filming.
- Sharing a world from home hasn't been tried on a phone. Servers and codes are the way to play together.

## If something goes wrong

If a lighting setting stops the game, close the page that says so with **Play again** and it starts on Low. Phones have Low and Medium; Medium sees further, with longer shadows and fuller grass.

If the game stops by itself, open it again: it shows what happened, with **Share** and **Copy** to pass it on. It has the phone's model, Android's reason and the game's log. If it stays on the loading screen for more than a couple of minutes, close it from the recent apps and open it again for the same.

The log is also at `Android/data/com.linuxgroove.potluck.test/files/logs`, where a computer can read it over USB. With `adb`, `adb logcat` has the same and more.

A file called `args.txt` in that `files` folder stands in for the command line, so `--play --lighting=low` there starts straight in a world.

## Building it

`tools/android.sh` does it all; its first lines say what it needs. `tools/android-smoke.sh APK` starts a build on a phone or emulator that `adb` sees and takes pictures. The Android workflow does both: the APK for phones, and an x86_64 one it plays in an emulator.

| Path | What |
|---|---|
| `crates/potluck-android/` | The game's own `main.rs` as the library the app loads, and Android's way in (`android_main`) |
| `crates/potluck/src/touch.rs` | The sticks, the buttons and menus by touch. `cargo run --bin potluck -- --touch` tries it at a desk, the mouse being one finger |
| `mobile/android/` | The app round it: the loading screen and the report after a crash (`StartActivity`), the game's window in a process of its own (`MainActivity`), and the Gradle build |
| `mobile/android/test.keystore` | A key for test builds that anyone can read, so a new build installs over the last. The APK on releases uses it too while Android is an early build, so get it only from this repository. A store's build needs a key of its own, kept secret |
