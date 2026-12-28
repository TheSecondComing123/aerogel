<p align="center">
  <img src="bundle/icon.svg" width="160" alt="Aerogel's icon: a pale block with two eyes and a top hat">
</p>

<h1 align="center">Aerogel</h1>

<p align="center">
  The world's fastest and lightest video call platform.<br>
  Open it and you're in. Your guests only need the link.
</p>

<p align="center">
  <a href="https://aerogel.alanthebagel.com">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#everything-it-does">Features</a> ·
  <a href="#nobody-listens-in">Privacy</a> ·
  <a href="deploy/README.md">Run your own server</a>
</p>

<p align="center">
  <a href="https://github.com/TheSecondComing123/aerogel/releases/latest"><img src="https://img.shields.io/github/v/release/TheSecondComing123/aerogel?label=release&color=3d7fb8" alt="Latest release"></a>
  <a href="https://github.com/TheSecondComing123/aerogel/actions/workflows/ci.yml"><img src="https://github.com/TheSecondComing123/aerogel/actions/workflows/ci.yml/badge.svg?branch=main&event=push" alt="CI status"></a>
  <a href="#install"><img src="https://img.shields.io/badge/macOS-15%2B%20Apple%20silicon-27475e" alt="macOS 15 and newer, Apple silicon"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-3d7fb8" alt="License GPL 3.0"></a>
</p>

<p align="center">
  <img src=".github/readme/share.png" width="820" alt="A call where Maya shares a map of a cabin weekend and two others draw on it, with everyone in a column on the right">
</p>

A video call app for the Mac, for friends, clubs and small teams. No account, no install for your guests, and nobody can listen in, not even the server.

## Fast to open, easy to forget

On an M5 MacBook the window is there 0.20 seconds after you open the app. FaceTime takes 0.50 and Zoom 2.12, and [the benchmark](scripts/bench.swift) is here to try on yours.

In a call it stays out of the way. Switch to another app and the window folds into small floating bubbles, so the people stay in view.

<p align="center">
  <img src=".github/readme/bubbles.png" width="240" alt="The folded window: Maya and Theo in two small pictures, with buttons for the microphone, the camera and how many people to show">
</p>

## Everything it does

### Getting people in

- **Guests by link.** Anyone joins from Safari or Chrome, on a computer or a phone. They can start calls there too.
- **A link of your own.** It stays the same, so people can keep it, until you get a new one.
- **Someone's here.** When someone waits at your link, they show at the edge of your screen.
- **Look before you join.** See how many people are in a call first.
- **Calendar.** Put a call in your calendar, with its link inside.
- **Spaces.** Calls that come back, each with its own link and time. People can wait there until you let them in.

<p align="center">
  <img src=".github/readme/home.png" width="820" alt="The home screen: start a new call, paste a link, or go back to a space or a recent call">
</p>

<p align="center">
  <img src=".github/readme/phone-door.png" width="250" alt="Joining from a phone: the three people already in the call stand on your picture as blocks, above a sound check, your name and a join button">
  <img src=".github/readme/phone-share.png" width="250" alt="The same call on a phone, with the shared map on top and everyone in a row below">
</p>

### Seeing and hearing each other

- **Whoever talks is what you see.** Everyone at once is one button away.
- **Names that speak.** A name gets heavier as its owner talks, instead of a ring around their face.
- **Backgrounds.** Blur or change what's behind you with macOS's own effects.
- **Made for bad Wi-Fi.** When someone's sound has gaps it waits a little longer for what got lost, and it tells you when the weak connection is yours.
- **Original sound.** For music, without the voice cleanup.

<p align="center">
  <img src=".github/readme/call.png" width="820" alt="A call of six with cameras off: everyone is a colored block with eyes, and whoever talked last is the largest">
</p>

### Showing things

- **Share a screen or a window.** Sharp enough to read, with a small bar over your other apps to mute, change it or stop.
- **Draw on it together.** Pen, highlighter, arrows and boxes that stay until you clear them, and a laser that fades by itself.
- **Sound and pause.** Share what a window sounds like too, or pause what others see.

### Saying things without talking

- **Chat.** Write with bold, italics, code, lists, links and LaTeX. Share files up to 10 MB, which only transfer when someone asks to download them.
- **Raise a hand.** Everyone sees who was first. Or send a thumb, a heart or a laugh.
- **Live captions.** Your Mac writes down only your own microphone, and only if you turn it on. The sound goes nowhere to do it. Needs macOS 26; guests in a browser can read along.

<p align="center">
  <img src=".github/readme/chat.png" width="820" alt="Chat next to the shared map, with a formula that works out how long the walk takes">
</p>

### Running a call

- **Lock it or remove people.** Whoever starts a call can do both, from a browser too.
- **Co-hosts.** Pick someone to help, and say who may share a screen.
- **Recording.** To a folder on the host's Mac, and only once everyone has said yes. One no ends it.

### Making it yours

- **Twelve color themes, or your own from two colors.** Pick one in the settings, or write a config file that counts the moment you save it.
- **Keys you can change.** Mute, draw, raise your hand, all without the mouse.
- **A bar the way you want it.** Drag anything in it to where you like, put away what you never use, and have it at the bottom or on top, with words or only icons.

<p align="center">
  <img src=".github/readme/theme-dusk.png" width="400" alt="The home screen in dusk">
  <img src=".github/readme/theme-moss.png" width="400" alt="The home screen in moss">
  <img src=".github/readme/theme-ember.png" width="400" alt="The home screen in ember">
  <img src=".github/readme/theme-mocha.png" width="400" alt="The home screen in mocha">
</p>

It leaves out whiteboards, and recording anyone who hasn't said yes.

## Install

Download the disk image from the [releases page](https://github.com/TheSecondComing123/aerogel/releases/latest) and drag Aerogel into Applications. It needs a Mac with Apple silicon and macOS 15 or newer.

Apple hasn't checked this build, so macOS stops it the first time. Try to open it once, then go to System Settings, Privacy & Security, and choose Open Anyway.

No Mac? [Start a call in your browser](https://aerogel.alanthebagel.com).

## Nobody listens in

Sound, video, shared screens, drawings, chat, attachments and captions are encrypted between the people in the call. The key is the part of the link after `#`, which the app and browsers never send. So the whole link is the key: share it only with people you want in the call.

The server still knows who is in which call and when. [What the server can see](PRIVACY.md) has the full list, and the limits.

## Build it yourself

The app is Rust on [GPUI](https://github.com/zed-industries/gpui), calls go through [LiveKit](https://livekit.io), and guests get a small SvelteKit site. [Building Aerogel](CONTRIBUTING.md) takes you from a clone to a call on your own Mac. To run it for other people, see [deploy](deploy/README.md).

## License

[GPL 3.0](LICENSE).
