<div align="center">

<img src="resources/netmap.svg" width="96" alt="">

# NetMap

**See where in the world your PC connects, live.**

A free, open-source map of your internet traffic, in a window or as your desktop background.

[![Latest release](https://img.shields.io/github/v/release/SynoSoftware/NetMap)](https://github.com/SynoSoftware/NetMap/releases/latest)
[![CI](https://github.com/SynoSoftware/NetMap/actions/workflows/ci.yml/badge.svg)](https://github.com/SynoSoftware/NetMap/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL%202.0-blue.svg)](LICENSE)

### [Download NetMap for Windows](https://github.com/SynoSoftware/NetMap/releases/latest)

Windows 10 (version 1809 or later) and Windows 11 · Intel or AMD, 64-bit

![The NetMap window: lines lead from one PC to cities around the world, with the speeds and the number of connections and countries in the corner](docs/images/map.png)

</div>

## Why you'll like it

- **See who your PC talks to.** Lines lead from your PC to the cities it connects to. Point at a city for its details.
- **Spot heavy traffic at a glance.** A thicker line carries more traffic. Its color shows whether you mostly receive or send.
- **Keep it in sight.** Put the map behind your desktop icons, on any of your screens. Your icons and clicks work as always.
- **Know your speed.** The corner shows your download and upload speed, and how many connections and countries there are now.
- **Make it yours.** Let dots move along the lines, and choose a light or dark theme.

## Install

1. Download the **Setup.exe** file from the [latest release](https://github.com/SynoSoftware/NetMap/releases/latest).
2. Run it. The installer isn't signed yet, so Windows may warn you. To continue, select **More info**, then **Run anyway**.
3. Make two choices, then select **Install**:

| Choice in Setup | What it does |
| --- | --- |
| **Use as desktop background** | Shows the map behind your icons, each time you sign in. |
| **Show traffic for each connection** | Runs as administrator to measure each connection. Without it, you still see your total speed. |

The map shows countries at once. Cities follow when the city data (about 60 MB) has downloaded by itself.

## Use the map

| To | Do this |
| --- | --- |
| Zoom | Scroll, or hold <kbd>Ctrl</kbd> for small steps |
| Move around the map | Drag while zoomed in |
| Move the window | <kbd>Shift</kbd> + drag |
| See the whole world | <kbd>Ctrl</kbd> + <kbd>0</kbd> |
| Close the window | <kbd>Esc</kbd> |
| Open the map again | Double-click the NetMap icon on the taskbar |
| Change anything else | Right-click the NetMap icon on the taskbar |

## Your privacy

NetMap looks up locations on your PC and doesn't upload your connections. It contacts two services: [ipify](https://www.ipify.org) to learn your public address, which places your PC on the map, and [DB-IP](https://db-ip.com) to download the city data.

## More

[What's new](docs/WHATS-NEW.md) · [Report a problem](https://github.com/SynoSoftware/NetMap/issues) · [Build from source](docs/BUILDING.md)

NetMap is under the [Mozilla Public License 2.0](LICENSE). IP geolocation by [DB-IP](https://db-ip.com), and map data from [Natural Earth](https://www.naturalearthdata.com). See all [notices](installer/notices).
