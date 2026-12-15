Wavey Studio alpha test build
===========================

Thanks for testing! This is a build straight from CI. The Windows and Linux
builds are unsigned, and the macOS one is signed with Wavey Studio's own
certificate but not notarized by Apple, so your OS will be suspicious of it
the first time. On Windows and Linux it is a single program, nothing to
install: put it in any folder and run it from there.

Opening it
----------

Windows
  Double-click Wavey Studio.exe. If SmartScreen says "Windows protected your
  PC", click "More info", then "Run anyway". Keep WinDivert.dll and
  WinDivert64.sys next to it: Play's network simulator needs them
  (WinDivert is LGPLv3, see WinDivert-LICENSE.txt).

macOS (Apple Silicon)
  Open the .dmg and drag Wavey Studio onto Applications, replacing the one
  already there. macOS quarantines downloads that Apple hasn't notarized,
  so the first time, right-click Wavey Studio in Applications, choose Open,
  then Open again. Or, in a Terminal:
    xattr -dr com.apple.quarantine /Applications/Wavey Studio.app
    open /Applications/Wavey Studio.app

Linux (x86_64, X11)
  It needs the X11/xkbcommon/fontconfig libraries and a Vulkan driver.
  On Debian/Ubuntu:
    sudo apt install libxkbcommon-x11-0 libx11-xcb1 libfontconfig1 libvulkan1 mesa-vulkan-drivers
  Then:
    chmod +x rbxnative
    ./rbxnative
  Open/Save As dialogs go through xdg-desktop-portal; most desktops
  already run it.

First launch
------------

Wavey Studio never asks for a Roblox account or API key: it opens straight
to Home. `rbxnative --help` lists the options.

Feedback
--------

Bugs, crashes and ideas: https://github.com/chteau/rbx-native/issues
Please say which OS you are on and include the line below.
