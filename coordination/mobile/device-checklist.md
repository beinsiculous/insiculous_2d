# Checklist for a real phone (issues #155, #156 and insiculous_web#66)

Ten minutes a phone: Android Chrome, then iPhone Safari (iOS 26 or later, for WebGPU).
Open the staged site's `/games/<game>/`. Do 1 to 7 with Bratdog; then 8 with the other five.

1. The page loads, the game fills the width, and nothing overlaps the picture. The controls
   are clear of the home bar and the notch.
2. Drag and pinch on the game: the page neither scrolls nor zooms. Drag above or below it: it
   scrolls. Hold a finger still for two seconds: nothing is selected, no menu appears.
3. Tap "1 Player": the next screen opens and **stays**. One tap, one screen.
4. Play with two thumbs: hold a direction and press the button. Neither lets go of the other.
5. Menu pauses, Menu resumes. Pause, then tap Settings: drag a volume, and it follows the finger.
6. In a match, holding a direction: switch to another app and come back. The match is paused
   and nothing is still held. There is sound after the first tap, and none while away.
7. Turn the phone in a match: the picture is whole and the controls work. (iPhone: also with
   the address bar shown and hidden.)
8. The other five: start, steer, score, pause, restart. Tong's two pads, Food Pyramid's three
   buttons and Meatieroids' Thrust and Fire at once are the ones to be picky about.
9. In a browser, press a key bound only to P1 or a button on P1’s own controller. The touch
   controls go away. A finger brings them back. Try a shared key, an unbound key and a spare
   controller. The controls stay up. In solo Toast Busters, arrows and Enter still move and
   fire without dismissing the pad because they also serve P2. Start a two-player game. Use
   P2’s keys or assigned controller while P1 lifts both thumbs. P1’s pad stays visible and
   works on the first tap.
10. A party room still works: host on a computer, join with the phone.

Android app, if you want it: `scripts/build_android.sh ../games/snake`, `adb install` the APK,
then 3 to 7 again, with Back in place of Menu.
