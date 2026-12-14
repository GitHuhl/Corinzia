Corinzia for macOS (Apple silicon)
==================================

Unzip and move Corinzia.app to Applications. The app is not signed or
notarized yet: the first time, right-click it and choose Open (or run
`xattr -dr com.apple.quarantine /Applications/Corinzia.app`).

* Audio goes to the default output device (CoreAudio).
* MIDI keyboards are read through CoreMIDI.
* CLAP and VST3 instruments are found in the standard places:
  ~/Library/Audio/Plug-Ins/CLAP, /Library/Audio/Plug-Ins/CLAP and the
  matching VST3 folders (and in CLAP_PATH / VST3_PATH).
* Needs macOS 11 or later.

Report problems at https://github.com/GitHuhl/Corinzia/issues

Corinzia is free software under the GNU Affero General Public License,
version 3 or later (see LICENSE). The bundled DejaVu fonts are free fonts under the
DejaVu Fonts License: https://dejavu-fonts.github.io/License.html
