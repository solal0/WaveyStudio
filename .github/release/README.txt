Wavey Studio
============

An independent game editor for Windows, built on the open-source
rbx-native. It opens and saves Roblox place and model files, and plays
and builds games on its own runtime. This folder is the portable copy:
unpack it anywhere you can write to and run the program from there. It
keeps itself up to date (Settings > Files & recovery > Updates): a new
release downloads in the background, is checked against its signed
checksums and runs from the next launch.

Rather install it? In PowerShell:
  irm https://github.com/solal0/WaveyStudio/releases/latest/download/install.ps1 | iex

Running it
  Double-click Wavey Studio.exe. The build isn't signed with a paid
  certificate, so SmartScreen may say "Windows protected your PC": click
  "More info", then "Run anyway". Keep WinDivert.dll and WinDivert64.sys
  next to it: Play's network simulator needs them.

Roblox content
  Wavey ships none of Roblox's files. On first launch it asks whether it
  may download Roblox's built-in content and the public assets your places
  use, for you, from Roblox. Say no and it never contacts Roblox and uses
  its own stand-ins. Change it any time in Settings > Account.

LICENSE.txt is Wavey Studio's license, THIRD-PARTY-LICENSES.html covers the
Rust crates built into it, and THIRD-PARTY-EMBEDDED.txt the programs it
carries inside (luau-lsp). CREDITS.md lists the fonts, icons, 3D models and
ideas it uses and who made them, and licenses/ holds the licence texts that
travel with them. WinDivert-LICENSE.txt covers WinDivert (LGPLv3), shipped
unmodified from https://github.com/basil00/WinDivert.

Wavey is not affiliated with or endorsed by Roblox Corporation. "Roblox"
is their trademark.

Bugs and ideas: https://github.com/solal0/WaveyStudio/issues
