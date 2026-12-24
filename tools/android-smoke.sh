#!/bin/sh
# Installs an APK on the emulator (or a phone) adb sees, starts it, and takes
# pictures of the title and of a world, holding it to not having crashed.
#
#   tools/android-smoke.sh APK [out folder]
set -eu
apk=$1
out=${2:-build/android-smoke}
app=com.linuxgroove.potluck.test
files=/sdcard/Android/data/$app/files
mkdir -p "$out"

finish() {
	adb logcat -d >"$out/logcat.txt" || true
	adb pull "$files/logs" "$out/" >/dev/null 2>&1 || true
}
trap finish EXIT

# start NAME SECONDS ARGS...: a fresh start with these arguments, and a picture
start() {
	name=$1 wait=$2
	shift 2
	adb shell am force-stop $app
	adb shell mkdir -p "$files"
	# tests aren't players: no launch ping
	adb shell "echo '$* DO_NOT_TRACK=1' > $files/args.txt; chmod 666 $files/args.txt"
	adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n $app/com.linuxgroove.potluck.StartActivity
	n=0
	while [ $n -lt "$wait" ]; do
		sleep 15
		n=$((n + 15))
		if ! adb shell pidof $app:game >/dev/null; then
			echo "$name: the game stopped after about $n s" >&2
			adb logcat -d | grep -iE "potluck|RustStdout|panick|DEBUG  *:|AndroidRuntime" | tail -80 >&2
			exit 1
		fi
		adb exec-out screencap -p >"$out/$name-$(printf %03d $n).png"
	done
	# the loading screen isn't the game
	if ! adb shell ls "$files/drawn" >/dev/null 2>&1; then
		echo "$name: the game drew nothing in $wait s" >&2
		exit 1
	fi
	echo "$name: still running after $wait s"
}

# an emulator with no graphics card draws a phone's whole screen too slowly for
# Android to wait for (a second a frame), so it gets a small one
if adb shell getprop ro.kernel.qemu | grep -q 1 || adb shell getprop ro.boot.qemu | grep -q 1; then
	adb shell wm size 360x800
	adb shell wm density 160
fi
# Android's own note about full screen would cover the game
adb shell settings put secure immersive_mode_confirmations confirmed
adb install -r "$apk"
adb logcat -c
start title 120 --nosplash
adb shell cat "$files/logs/potluck.log" >"$out/title.log"
# the Pixel 11's graphics driver aborts on the shaders Bevy makes for this
if grep -q "GPU preprocessing is fully supported" "$out/title.log"; then
	echo "culling on the graphics chip is on, which phones can crash on" >&2
	exit 1
fi
start world 240 --play --lighting=low
adb shell cat "$files/logs/potluck.log" >"$out/world.log"
# walk, and put a finger on Break
size=$(adb shell wm size | tail -1 | sed 's/.*: //' | tr -d '\r')
a=${size%x*} b=${size#*x}
if [ "$a" -gt "$b" ]; then w=$a h=$b; else w=$b h=$a; fi
adb shell input swipe $((h / 4)) $((h * 3 / 4)) $((h / 4)) $((h / 2)) 4000
sleep 10
adb exec-out screencap -p >"$out/walked.png"
adb shell input tap $((w / 2 - h * 184 / 720)) $((h * 46 / 720))
sleep 20
adb exec-out screencap -p >"$out/paused.png"
adb shell pidof $app:game >/dev/null
# home and back, as a player leaves it
adb shell input keyevent KEYCODE_HOME
sleep 10
adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n $app/com.linuxgroove.potluck.StartActivity
# the emulator is slow to bring it back, so watch for the picture
back=
for i in 1 2 3 4 5 6 7 8; do
	sleep 15
	adb exec-out screencap -p >"$out/back.png"
	# a black picture packs down to next to nothing
	if [ "$(wc -c <"$out/back.png")" -gt 30000 ]; then
		back=$((i * 15))
		break
	fi
done
adb shell cat "$files/logs/potluck.log" >"$out/back.log"
adb shell pidof $app:game >/dev/null
if [ -z "$back" ]; then
	echo "the game came back from the background and drew nothing in 120 s" >&2
	exit 1
fi
# it pauses and saves as it goes, in case Android closes it
grep -q "Off the screen" "$out/back.log"
echo "came back from the background within $back s"
