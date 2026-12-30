# Wärmebild-Studio – User Manual

Version 0.11.0 · As of December 2026 · [Deutsche Fassung](HANDBUCH.md)

Wärmebild-Studio (German for “thermal image studio”) shows the live image of a USB thermal camera (256 × 192 pixels),
measures temperatures at freely placed spots, lines and areas, records images, videos, raw data and temperature curves, and
re-analyzes saved recordings later. Measurements can be output over the network and the CAN bus.

Without a camera connected, the program starts with a **demo scene**. You can safely try out everything in this manual with it.

The pictures in this manual show the German interface; the buttons are in the same places in English. The English interface is
included from version 0.8.0 on.

> **What has not been checked on a real device yet:** reconnecting an unplugged camera, the notice when images stop arriving,
> the alarm sound on a loudspeaker, and the accuracy against a reference thermometer. These places are marked in the text. The
> program is not a calibrated measuring instrument.

## Contents

1. [Installing and starting](#1-installing-and-starting)
2. [The interface](#2-the-interface)
3. [Your first measurement step by step](#3-your-first-measurement-step-by-step)
4. [Measuring correctly](#4-measuring-correctly)
5. [Adjusting the live image](#5-adjusting-the-live-image)
6. [Measurement tools](#6-measurement-tools)
7. [Alarms](#7-alarms)
8. [Temperature chart and log](#8-temperature-chart-and-log)
9. [Recording](#9-recording)
10. [Analyzing](#10-analyzing)
11. [Network stream and remote control](#11-network-stream-and-remote-control)
12. [CAN bus](#12-can-bus)
13. [Common tasks](#13-common-tasks)
14. [Settings](#14-settings)
15. [Keyboard shortcuts](#15-keyboard-shortcuts)
16. [Troubleshooting](#16-troubleshooting)
17. [Frequently asked questions](#17-frequently-asked-questions)
18. [Files and formats](#18-files-and-formats)
19. [Glossary](#19-glossary)

---

## 1. Installing and starting

### 1.1 Program

Download `waermebild-studio.exe` (GitHub → Releases) and double-click it. No installation is needed. It runs on Windows 10
and 11.

### 1.2 Connecting the camera

1. Plug in the camera via USB. The program searches on its own at startup and connects the first thermal camera.
2. If the demo scene stays, press **Search** at the top.
3. If there are several cameras, choose the right one under **Source** and press **Connect**. Thermal cameras are marked with a
   thermometer symbol there.
4. The status bar at the bottom left now shows **LIVE**.

![Live image of a camera](images/live-kamera.png)

*Real camera image, taken with an earlier version; a few buttons and the “CAN” tab are still missing there,
and empty checkboxes are invisible.*

Suitable cameras deliver a picture made up of a thermal image half and a temperature half (256 × 384). The program finds them
through the Windows camera driver (UVC) or directly via USB (libusbK/WinUSB).

### 1.3 If the camera is unplugged

A red bar appears at the top, and the program looks for the same camera every few seconds. Running recordings stay open and
continue afterwards; the chart shows a gap. **Stop searching** or **Disconnect** ends the search. If no image arrives for 5
seconds, the status bar says so. *Not yet checked with a real camera.*

---

## 2. The interface

![Main window with toolbar, image, color scale, measurements and chart](images/hauptfenster.png)

| Area | Content |
|---|---|
| **Top** | Source, **Disconnect/Connect**, **Search**, **Open**, 🗂 overview of the recordings · **Photo**, **Video**, **Interval**, **Raw data**, **Log**, **Stream** · **Analysis** |
| **Left** | Tools: select, spot, area, line · markers for hottest point, coldest point and image center · freeze · rotate · flip · full screen · delete all tools · help |
| **Middle** | Thermal image and color scale; with opened recordings, the playback controls below |
| **Right** | Tabs **Measure**, **Image**, **Emissivity**, **Capture** and **CAN** |
| **Bottom** | Temperature chart, below it the status bar with source, frames per second, emissivity and save location |

The status bar tells you where the image comes from: **LIVE** (camera), **DEMO** (computed, not a measurement), **PLAYBACK**
(file) or **OFF**.

Rest the mouse on a button to get a short explanation. **F1** opens help and keyboard shortcuts. The language and the light or
dark theme are in the **Image** tab, see [14.1](#141-language-and-theme).

**Full screen** (*new in version 0.9.0*): **🖥** on the left or **F11** shows only the image and, large beside it, maximum,
minimum, image center and the main values of the measurement tools, readable from a distance. Values in alarm are red. The
markers ▲ ▼ ⊕ decide which of the first three appear. Measuring, alarms and recordings go on, messages appear at the top. The
button **Leave full screen** at the top right, **Esc** or **F11** lead back.

**Enlarging the image** (*new in version 0.9.0*): The **mouse wheel** over the image or the keys **+** and **−** enlarge it up to
16 times; with the wheel, the place under the pointer stays where it is. To move the image, drag with the **middle mouse
button**, or when selecting (☝) also with the left one beside the tools. The button **🔍 … ✕** at the top right of the image or
the key **0** shows everything again. Spots, handles and markers still hit exactly, also when the image is rotated or flipped.
Enlarging only changes the view: maximum, minimum and average still apply to the whole image, and photos, videos, report and
stream show all of it. It does not make the camera sharper, see [4.4](#44-distance-and-size-of-the-object).

![Image enlarged three times with the button to reset it](images/vergroessern.jpg)

### 2.1 Small windows

*Included from version 0.8.0 on.* The window can be reduced to 980 × 600 points and therefore fits on a 1024 × 768 screen.
If there is not enough room, the interface rearranges itself:

- The recording buttons from **Photo** to **Analysis** move to a second row.
- The toolbar on the left becomes two columns wide and can be scrolled if necessary.
- The names of the curves get their own rows above the chart; at most two are visible, more can be reached by scrolling.
- The save location in the status bar is shortened at the front. Hover over it to see the full path.

---

## 3. Your first measurement step by step

Example: how warm does a radiator get? It works the same way with the demo scene.

1. **Let the camera warm up** for a few minutes after plugging it in. After that, the values change less.
2. **Set the surface:** in the **Emissivity** tab, choose “Paint, light” under **Material** (ε 0.90).
3. **Set the environment:** set **Reflected temperature** and **Air temperature** to the room temperature, **Distance** to the
   distance from the camera.
4. **Remove old tools:** 🗑 on the left. **Ctrl+Z** brings them back.
5. **Place an area:** choose ⬜ on the left and drag a rectangle over the radiator in the image.
6. **Place a spot:** choose **+** on the left and click on the inlet.
7. **Read the values:** **Measure** tab. The area shows Max, Avg and Min, the spot its temperature.
8. **Set a limit:** tick **Alarm >** at the area and enter, for example, 65 °C.
9. **Watch the chart:** the curves of both tools run at the bottom. **2 min** or **10 min** selects the time range.
10. **Record raw data:** press **Raw data** at the top, wait a few minutes, press it again.
11. **Save a photo:** **Photo** at the top.
12. **Analyze later:** choose **Open** and the `.tcraw` file. Emissivity and tools can still be changed there.
13. **Report:** **Capture → Report …**, enter title and location, **Save and open**. Print it in the browser or save it as a
    PDF.

---

## 4. Measuring correctly

A thermal camera does not measure temperature but **thermal radiation**. The program calculates the temperature from it and
needs information about the surface and the environment. Wrong information gives wrong numbers, even if the image looks good.

### 4.1 Emissivity ε

Emissivity describes how well a surface radiates heat: 1.00 would be ideal, bare metal is close to 0.

![Emissivity tab](images/reiter-emission.jpg)

**Setting it:** in the **Emissivity** tab, drag the slider or choose under **Material**. The default is 0.95.

| Surface | ε | Suitability |
|---|---|---|
| Skin, water, matte black paint | 0.96–0.98 | very good |
| Electrical tape, chalk spray, rubber | 0.95 | very good |
| Wood, plaster, paper, concrete, brick, plastic, glass, tile | 0.90–0.93 | good |
| Oxidized steel, anodized aluminum | 0.77–0.79 | usable, watch out for reflections |
| Oxidized copper, oxidized cast iron | 0.64–0.65 | uncertain |
| Oxidized aluminum, stainless steel, polished aluminum | 0.30 / 0.16 / 0.05 | not usable without aids |

The list gives guide values. Age, roughness and dirt change them.

**What a wrong value does** (calculated with the program's formula: object 60 °C, environment 22 °C, distance 1 m, but ε is set
to 0.95):

| True emissivity | Displayed instead of 60 °C |
|---|---|
| 0.90 | 58.3 °C |
| 0.80 | 54.8 °C |
| 0.65 | 49.4 °C |
| 0.30 | 35.6 °C |
| 0.05 | 24.4 °C |

Rule of thumb: the further the object is from the ambient temperature, the more important the right value is.

### 4.2 Reflective surfaces

Bare metals, glass and glossy paint act like mirrors. In the image you then partly see the person in front of the camera, a
lamp or the cold sky.

**How to tell:** Move the camera a little to the side or hold your hand in front of the surface. If the warm patch moves or
changes, it is a reflection.

**What to do, in this order:**

1. **Create a measuring patch:** apply matte electrical tape or chalk spray (ε 0.95), wait a few minutes until the patch has the
   temperature of the surface, and measure exactly there.
2. **Measure at an angle:** not exactly perpendicular, so that you do not see yourself, but not flatter than about 45° either.
3. **Remove heat sources:** shield lamps, heaters and direct sunlight.
4. **Set the reflected temperature,** see below. With ε below 0.3, even that hardly helps.

> **Safety:** Never apply tape or spray to live, moving or very hot parts. Switch off first and observe the temperature limit
> of the tape.

The camera cannot measure behind **glass**: it sees the pane, not what is behind it.

### 4.3 Reflected temperature

This is the temperature of whatever is reflected in the surface. Indoors, the room temperature usually fits.

**Measuring it:** Crumple aluminum foil, smooth it out again and place it next to the object, shiny side towards the camera. Set
ε to 1.00 temporarily, read the average of an area on the foil, enter it as **Reflected temperature**, then set ε back.

**How important this is:** An object is at 60 °C, surroundings of 40 °C are reflected in it, but 22 °C is set. With ε 0.95 the
program shows 60.7 °C, with ε 0.30 already 88 °C.

**“–” instead of a temperature** (*added after version 0.11.0*): If the reflected temperature is set too high or the emissivity
too low, less radiation arrives at some spots than the reflection alone would give. No temperature fits then, and the program
shows “–” instead of, for example, −272 °C as before. The same applies to results below −150 °C. Such spots raise no alarm, do
not count towards max, average and min, and stay empty in the log and in the temperature table. In the image they have the
lowest color. The **Emissivity** tab states their share of the image.

### 4.4 Distance and size of the object

**The object must be large enough in the image.** A spot averages 3 × 3 pixels. If the component is smaller, the background mixes
in, and a hot part appears too cold. 10 × 10 pixels or more are better.

This is how large one pixel is on the object:

> Pixel size = 2 × distance × tan(half the field of view) ÷ 256

Example with a 56° field of view (see the data sheet of the camera for the real value):

| Distance | One pixel | 3 × 3 pixels | 10 × 10 pixels |
|---|---|---|---|
| 0.2 m | 0.8 mm | 2.5 mm | 8 mm |
| 0.5 m | 2 mm | 6 mm | 21 mm |
| 1 m | 4 mm | 12 mm | 42 mm |
| 3 m | 12 mm | 37 mm | 125 mm |

So get as close as you safely can while staying in focus. For small components, place an **area** over them and read **Max**
instead of having to hit a point exactly.

**The path through the air** makes little difference: at 50% humidity, the program assumes 99.5% transmission over 1 m and 95%
over 10 m. From a few meters on, it is worth entering **Distance**, **Air temperature** and **Humidity**. It is an approximation
for 8–14 µm; it does not cover fog, smoke and steam.

### 4.5 Correction (offset)

A fixed amount from −20 to +20 K added to all values. Only use it if a reference measurement with the right emissivity shows a
constant deviation. If the deviation changes with the temperature, use the
[calibration with several points](#49-calibration-with-several-points). It cannot fix a wrong emissivity, because that error changes with the temperature.

### 4.6 Determining the emissivity yourself

**With a contact thermometer** (*new in version 0.9.0*):

1. Heat or cool the object evenly, at least 20 K above or below the reflected temperature, and set that temperature in the
   **Emissivity** tab.
2. Measure the temperature at one place, put a spot or an area exactly there and click it. Without a selected tool, the image
   center counts.
3. **Emissivity** tab, section **ε from a known temperature**: enter the measured value at **True temperature**. The matching
   emissivity appears next to it at once.
4. **For the whole image** or **Only for …** applies it, rounded to two decimals.

Below it you see how much a measuring error of 1 K changes the result. If the difference to the surroundings is too small, a
warning appears. Below 4 K the program does not calculate any more, because then any emissivity fits. “Not possible” is
explained, too: either the spot radiates more than it can at the temperature entered, or the camera sees almost nothing but
reflection. *Not yet checked with a real camera.*

**With adhesive tape:**

1. Stick a piece of electrical tape on the object and heat everything evenly, at least 20 °C above room temperature.
2. Set the reflected temperature.
3. Place a spot on the tape and switch on **own ε** with 0.95 there. This is the true temperature.
4. Place a second spot right next to it on the surface and switch on **own ε** there, too.
5. Change the value of the second spot until both show the same temperature.
6. Set this value at the top of the **Emissivity** tab, enter a name and press **Save ε …**. It is now in the material list.

### 4.7 Different materials in the same image

Tick **own ε** at the measurement tool and set the value. It applies to this tool only. Colors, hottest and coldest point still
follow the value of the whole image.

### 4.8 Short checklist

- [ ] Camera has been running for a few minutes
- [ ] Emissivity matches the surface
- [ ] no reflection (camera moved, patch stays on the object)
- [ ] reflected temperature set
- [ ] object at least 3 × 3 pixels large, better 10 × 10
- [ ] image in focus
- [ ] raw data saved as well, so that everything can be corrected later

**Differences are more reliable than single values.** Two identical components with the same surface can be compared well, even
if the emissivity is not exactly right.

### 4.9 Calibration with several points

*Since version 0.11.0.* If the display is off by different amounts at different temperatures, a list of pairs corrects this:
displayed and true temperature. Without points, everything stays as it was.

![Calibration with three points in the Emissivity tab](images/abgleich.jpg)

1. First set emissivity, reflected temperature and air correctly. A wrong emissivity does not belong in the calibration, because
   its points apply to all surfaces.
2. Bring a matte surface to a temperature, wait until it no longer changes, and measure it with the contact thermometer.
3. **Emissivity → Calibration with several points:** the button **⌖ …: insert …** enters the value of the clicked measurement
   tool, otherwise of the image center, under **Displayed**. Enter the temperature of the thermometer as **True**, then **Add point**.
4. Repeat at other temperatures, ideally at the lower and upper end of the range you need. 12 points are possible.

**How it is calculated:** raw value → emissivity and air → offset → calibration. An existing offset therefore works as before, and
**Displayed** means the value with offset but without calibration.

| Where | What applies |
|---|---|
| at a point | exactly the true temperature |
| between two points | the deviation changes evenly from one to the other |
| below the lowest, above the highest point | the deviation of that point, unchanged. Far outside this is only an assumption |
| only one point | the same deviation everywhere, like an offset |

**Refused** are points that contradict each other: displayed values less than 1 K apart, a true temperature that stays the same or
falls although more is displayed, and pairs between which the true temperature would rise more than five times as fast or as slowly
as the one displayed. To change a point, delete the old one with 🗑; Ctrl+Z brings it back.

The calibration applies to everything: image, measurement tools (also with their own ε), alarms, chart, log, photos, videos,
report, web page and CAN. Raw data still contains the unchanged values of the camera.

**Recordings keep their calibration.** It is stored in the companion file and applies as soon as the recording is opened, without
asking; older recordings are shown without calibration. Points changed meanwhile apply only to the open recording, unless you
press **Use for the live image too**. With the live image, the camera's calibration comes back. If the companion file is missing,
the current one applies. A series uses the calibration of its first file. Measurement templates contain none, and
**Reset (ε 0.95 · 22 °C · 1 m)** leaves it in place. Program versions up to 0.10.1 do not know it and show the values without it.

*Only tested with the demo scene, not yet with a real camera and a reference thermometer. The calibration belongs to one camera:
if you change the camera, delete it or record it again.*

---

## 5. Adjusting the live image

![Image tab](images/reiter-bild.jpg)

Everything is in the **Image** tab. None of it changes saved raw data. The section **Interface** with
[language and theme](#141-language-and-theme) is at the very bottom.

| Setting | Default | Meaning |
|---|---|---|
| **Color palette** | Iron | 8 palettes. *White hot* shows shapes well, *Rainbow* and *High contrast* bring out small differences |
| **Temperature range of the colors** | Automatic | *Fixed* with **from/to** if several images are to be comparable |
| **Use current range** | – | turns the present range into a fixed one |
| **Spread colors by frequency** | off | many colors for frequent temperatures, see below |
| **Isotherm** | off | colors everything above, below or between two temperatures in one color, or everything up to the **Dew point** |
| **Smooth the image** | on | only smooths the display |
| **Noise filter** | Light | averages over time; for fast processes choose *Off* |
| **Rotation**, **Flip** | 0°, off | also on the left with ⟳ and ⇋; the measurement tools turn along, see [6.1](#61-changing-and-deleting) |
| **Unit** | °C | °C, °F or K |
| **Max marker, Min marker, Center** | on | also on the left with ▲ ▼ ⊕ |

All temperatures are displayed and entered in the chosen unit, including alarm limits and emissivity values. Differences are in
K, or in °F if °F is chosen.

![Automatic color range on the left, narrowed to 18 to 32 °C with the grips on the right](images/farbskala.jpg)

**Dragging the color range on the color scale** (*new in version 0.9.0*): The upper grip of the scale next to the image sets
the upper limit, the lower one the lower limit. Dragging in between moves both. The range is **Fixed** afterwards; a
double-click on the scale returns to **Automatic**. The smallest span is 1 K. Measured values do not change.

**Spread colors by frequency** (*new in version 0.9.0*) helps when something very hot or cold takes up the whole color range
and the rest looks uniform: frequent temperatures get many colors, rare ones few. Measured values do not change. Equal color
steps then no longer mean equal temperature steps; read the color on the color scale. The assignment follows every image anew,
so turn it off for comparing by color. Photos, videos, report and stream show the same colors.

![Isotherm Dew point: window and can are cold enough for water to condense](images/taupunkt.jpg)

**Dew point** (*new in version 0.9.0*): Water condenses on surfaces that are as cold as the dew point of the air or colder.
Choose **Dew point** for the isotherm, and these places light up. The field next to it also includes places up to 10 K above
it. The calculation uses **Air temperature** and **Humidity** from the **Emissivity** tab (Magnus formula, −45 to 60 °C); the
dew point is shown there, too. Example: 20 °C and 50 % give 9.3 °C. Both values must be measured in the same room. Mold can
already grow a few degrees above the dew point.

**Freeze** (⏸ on the left or the space bar) only stops the display so that you can measure calmly. Alarms, chart, log, all
recordings and the CAN output continue with the live image. **Photo**, report and network stream show the frozen image.

---

## 6. Measurement tools

![Areas as rectangle, circle and polygon](images/messbereiche.png)

| Tool | Placing it | Display |
|---|---|---|
| **Spot** | **+**, click in the image | average of 3 × 3 pixels |
| **Line** | ╱, drag in the image | Max, Avg, Min along the line; profile in the **Analysis** window |
| **Rectangle** | ⬜, drag in the image | Max, Avg, Min |
| **Circle** | set ⬜ to circle, drag from the center | Max, Avg, Min |
| **Polygon** | set ⬜ to polygon, click the corners one after another | Max, Avg, Min |
| **Difference ΔT** | choose two tools below the tool list, **Add** | first value minus second value |

- **Choosing the area shape:** press and hold ⬜ or right-click it.
- **Finishing a polygon:** click the first corner, double-click, press Enter or right-click. **Esc** cancels, Backspace takes
  back the last corner. 3 to 24 corners are possible.
- **16 tools** are possible in total.

### 6.1 Changing and deleting

1. Press ☝ (select) and click the tool.
2. Dragging moves it, the white handles change its size.
3. **Right-click**, **Del** or 🗑 in the list deletes it.
4. **Ctrl+Z** undoes, **Ctrl+Y** redoes. This applies to tools and emissivity values.

**Rotating and flipping** (*added after version 0.11.0*): When the live image is rotated or flipped, all tools stay on their
object; a spot on the cup stays on the cup. A frozen image ends when you do this. Opened recordings always appear the way they
were saved; nothing changes there.

*New in version 0.9.0:*

- **Moving by the pixel:** The **arrow keys** move the selected tool by 1 pixel, with **Shift** by 10. It stops at the image
  border and keeps its size.
- **Entering the position:** The card of the selected tool shows x and y as numbers, counted from 0 at the top left. A circle
  also has its radius, a rectangle and a line their second point.
- **Copying:** **Ctrl+C** and **Ctrl+V** or **📋** in the card. The copy lies a little beside the original and takes over shape,
  limits, delay, own emissivity and display, but gets its own color and a free name. This also works from one program window to
  another. A difference cannot be copied.

### 6.2 Details of a tool

In the **Measure** tab, every tool has a card:

| Item | Meaning |
|---|---|
| Name | can be changed freely, appears in image, chart and tables. The defaults are P, A, L, C, PG or D with a number, in German P, B, L, K, PG or D |
| **Display/chart:** Max, Avg, Min | what is shown for lines and areas; several are possible |
| **in chart** | show or hide the curve |
| **own ε** | separate emissivity, see [4.7](#47-different-materials-in-the-same-image) |
| **Alarm >**, **Alarm <** | upper and lower limit, see [Alarms](#7-alarms) |
| **Alarm when the value is** rising, falling | limit for the speed, see [7.3](#73-alarm-on-fast-change) |

For **Difference ΔT**, the main value counts. For lines and areas, this is the first one selected of Max, Avg, Min.

### 6.3 Measurement templates

A template remembers all tools, limits and emissivity values.

- **Saving:** **Measure → Measurement templates**, enter a name, **Save**.
- **Loading:** **Load** next to the name. This replaces the current tools; **Ctrl+Z** brings them back.
- **Deleting:** 🗑 and then **Really delete?**

---

## 7. Alarms

![Alarm with red tool and isotherm](images/alarm.jpg)

### 7.1 Setting a limit

1. Tick **Alarm >** (too warm) or **Alarm <** (too cold) at the tool and enter the temperature.
2. For lines and areas, choose next to it which value to **watch**: Max, Avg or Min. The default is Max.
   - No point may get too **hot**: “Alarm >” with **Max**.
   - No point may get too **cold**: “Alarm <” with **Min**.
3. During an alarm the card turns red, and **ALARM** appears at the top of the image.

**Delay** (*new in version 0.9.0*): Below the limits you find **Alarm only after**, separately for each limit switched on,
from 0 to 3600 s. The alarm only comes when the limit has been exceeded for this long without a break. Short outliers, such as
a hand in the image, then cause nothing. The default is 0 s: alarm at once. Start, duration and peak in the alarm log count
from the moment the limit was first exceeded, so they include the delay. If no image arrives for more than 5 s, it starts again.

### 7.2 What should happen

Under **Measure → Alarms**:

| Choice | Default | Effect |
|---|---|---|
| **Sound** | on | repeats every three seconds until the value is all right again or **Mute** is pressed. A new alarm can be heard again. **Test sound** plays it as a trial. *Not yet checked on a loudspeaker* |
| **Photo** | off | `alarm_….png` in the save location, at most one every ten seconds |
| **Log (CSV)** | off | `alarme_….csv` with one row per alarm: start, end, duration, tool, limit, peak, source and photo |
| **Raw data with lead time** | off | *new in version 0.9.0*: a recording of its own for every alarm, see [7.4](#74-raw-data-with-lead-time) |

- An alarm ends when the value has been back within the limits for one second.
- A running alarm is in the log immediately. The “Grenze” (limit) column names the value if it is not the maximum that counts,
  for example “Mittel über” (average above). The log is written in German in both languages. After 2000 alarms a new file
  begins; an alarm still running at that point is in both.
- If different values count for the two limits, both alarms can run at the same time.
- In opened recordings, alarms are only displayed, with the time and duration of the recording.

### 7.3 Alarm on fast change

*New in version 0.9.0.* A component that suddenly gets hot is noticed before a fixed limit is reached.

1. Click the tool. Its card shows **Alarm when the value is**: tick **rising**, **falling** or both.
2. Enter the limit in K per minute, 2 to 1000. The default is 10.
3. The measured speed is shown beside it. It helps to choose a suitable limit.

The main value of the tool is measured over 10 seconds, longer for limits below 9 K/min (30 s at 3 K/min, 45 s at 2 K/min). It
also takes this long after switching on. Noise and outliers shorter than about one sixth of this time do not count. The alarm
ends when the speed falls below 80 % of the limit.

**Shutter correction:** Many cameras adjust themselves regularly with a shutter (you hear a click), and all values jump a
little. The program notices when the whole image changes at once and starts the measurement anew; a running alarm goes on
meanwhile. The same applies when the camera is moved or the tool is shifted. If the camera corrects itself more often than the
measurement takes, there is no result: if **measuring …** stays, choose a higher limit. *Checked with simulated noise and
simulated corrections, not yet with a real camera.*

At least one frame per second is needed, so this alarm does not exist for interval series and slow time lapses. In the alarm
log, the “Grenze” (limit) column says “Anstieg” (rise) or “Abfall” (fall), and the unit is K/min.

### 7.4 Raw data with lead time

*New in version 0.9.0.* **Measure → Alarms → Raw data with lead time** saves every alarm as a recording of its own,
`alarm_….tcraw`, which begins before the alarm.

![Alarm with a running recording and its settings](images/alarm-vorlauf.jpg)

| Setting | Default | Meaning |
|---|---|---|
| **Before** | 30 s | 0 to 60 s before the alarm |
| **After** | 10 s | 1 to 600 s after the end of the last alarm |
| **at most** | 10 min | length after the alarm began, 1 to 240 min. Then the file ends; only a new alarm begins the next one |

- **Memory:** The time before the alarm is kept ready all the time. Below the settings you see how much memory it takes and how
  much it can become, about 70 MB for 30 s. The program never takes more than about 150 MB; with very large or fast images the
  lead time then becomes shorter.
- **Several alarms** during the recording or the time after it go into the same file. When you open it, each one is a mark in the
  chart.
- **A delay** set at the tool does not count as lead time. With a delay of 20 s, choose at least 20 s before the alarm.
- **A running raw recording** is independent of this, and so is its time lapse. The alarm file always contains every frame.
- **Little space:** Below 200 MB the file is closed properly and no new one begins. The alarm itself goes on.
- Rotating by 90°, **Disconnect** and closing the program end the file. Without a camera it ends after the time set.
- In the alarm log, an additional column “Rohdaten” (raw data) names the file.

> The program is not a safety system. It must not be the only monitoring for fire protection or personal safety.

---

## 8. Temperature chart and log

At the bottom, the curves of all tools with **in chart** are drawn, as well as max, min, average and center of the image. A
click on a name above the curves shows or hides it.

| Control | Effect |
|---|---|
| **1 min** to **1 h**, **all** | time range |
| Mouse wheel | zooms the time axis at the pointer |
| Drag | moves the range |
| Double-click or **🔍 ✕** | shows everything again |
| **0.2 s** (choices 0.1 to 10 s) | time between the values |
| **⏸** | only pauses the display |
| **📌** or key **M** | sets a mark with text |
| **Clear** | deletes the chart data and its marks |
| **CSV export** | saves the whole chart |

Differences have their own scale on the right.

**Long measurements** (*new in version 0.9.0*): the chart keeps its beginning. The last 200,000 values of each curve, a good
11 hours at an interval of 0.2 s, stay as they were measured. Once it is twice as long, the older ones are condensed: of every
time section the lowest and the highest value remain, accurate to that section. So peaks are not lost, but what lay in between
is. At an interval of 0.2 s, a section is 4 s after two days and 32 s after two weeks. When the pointer is on a condensed value,
this is stated. In the **CSV export**, the column “Verdichtet auf [s]” (condensed to) then gives the length of the section for
every row, 0 means unchanged. If you need every value, start the **Log**.

![Chart with four marks and the field for the text](images/marken.jpg)

**Marks** (*new in version 0.9.0*) record when something happened, for example “heating on”. **📌** or **M** sets a mark at
this moment, or at the image shown if a recording is open. A field for the text appears above the chart; **Enter** or **Done**
closes it. Clicking the label of a mark opens it again, **🗑** deletes the mark. 200 marks are possible. The **CSV export** has
them in the last column “Marke” at the next measured value, the report in its drawing and in a table. Log and raw data do not
contain them: when the chart is gone, so are the marks.

**Export or log?** The **CSV export** saves what has already been measured. The **Log** (at the top or key P) writes to a file
continuously from now on and is suited to long measurements. **Capture → Temperature log** sets the interval, the default is
1 s; it is never condensed. Columns, unit and number format in the log stay as they were at the start. Tools added later only appear in the next log.

---

## 9. Recording

![Capture tab](images/reiter-aufnahme.jpg)

### 9.1 What for what?

| Function | Result | Suited to |
|---|---|---|
| **Raw data** | `.tcraw` with all temperature values of every frame, about 2.4 MB per second | anything to be analyzed later. **If in doubt, choose this** |
| **Photo** | labeled PNG, plus raw data and CSV table if you like | single findings |
| **Interval photos** | photo series in its own folder | slow processes over hours |
| **Video** | AVI (MJPEG), plus measurements as CSV if you like | demonstrations |
| **Log** | CSV with the measurements | long measurements without images |
| **Raw data with lead time** | `alarm_….tcraw` for every alarm | rare events, see [7.4](#74-raw-data-with-lead-time) |

Videos and photos without raw data are only pictures. Emissivity and measurement tools can no longer be changed in them.

### 9.2 Settings in the “Capture” tab

| Setting | Default | Note |
|---|---|---|
| **Save location** | Documents\Wärmebild-Studio | **Change …** selects it, **Open in Explorer** shows it. The free space is given below |
| **CSV for German Excel** | on | semicolon and decimal comma; turn it off for other programs and for Excel in English |
| **Labels** | everything on | values, color scale, date and max/min/center can be turned off individually |
| **Photo: size** | 4× | 1024 × 768 pixels; this does not make the measurements more accurate |
| **Photo: also save raw data** | on | leave it on |
| **Photo: temperature table** | off | one value per pixel as CSV |
| **Interval** | every 10 s, count 0 | 0 means unlimited |
| **Video: size** | 3× | with measurements as CSV |
| **Raw data: time lapse** | 0 s | 0 records every frame, see below |
| **Compress raw data losslessly** | off | *since version 0.11.0*, see below |
| **Log: entry every** | 1 s | for measurements over days, 10 s or more |

**Time lapse for raw data** (*new in version 0.9.0*): **one frame every … s** records a frame only at this interval, the first
one at once. Everything is in a single file, each frame with its time. With 10 s a day needs about 850 MB, with 60 s about
140 MB. What happens between two frames is missing in the file; alarms, chart and log still work with every frame. The interval
can only be changed before recording. The speeds 60× and 600× help with playback.

**Compress raw data losslessly** (*since version 0.11.0*): new raw data needs less space, including that of photos, interval
series and alarms. Every value is kept to the bit. How much it saves depends on the noise of the camera, because noise cannot be
compressed:

| Noise (demo scene, artificial, 1 σ) | Saving |
|---|---|
| 0.04 K | 72% |
| 0.1 K | 66% |
| 0.2 K | 60% |
| 0.5 K | 53% |
| 1 K | 47% |

*This has not been measured with recordings of real cameras yet.* The files are still called `.tcraw` and are opened like any
other. **Program versions up to 0.10.1 cannot read them,** which is why the setting is off by default. Before recording, the
number of hours that fit is calculated without the saving. Every frame has a checksum: a damaged one is reported and left out,
the others stay readable. If the end of the file is missing, it is readable up to that point.

**Video: every frame** (*new in version 0.10.0*): The video contains every frame of the camera, even while the window is busy,
and the file with the measurements has one row for each frame. Time of day and speed follow the time the frame was taken, not
the time it was drawn.

- **Size and labels** stay as they were at the start. Palette, unit and tools can still be changed.
- **After stopping**, the program finishes writing the frames still waiting. If that takes longer than a moment, a note above
  the image shows how many are left; a new recording can already begin. When you close the program, it waits for them.
- **If the PC cannot keep up**, a good ten seconds of frames wait in memory, about 64 MB at most. After that, single frames are
  left out: the video keeps showing the previous one there, and the row with the measurements is still written. A message and
  the **● REC** display tell you. A smaller video size helps.

### 9.3 Companion file

Next to every raw data file there is `….tcraw.txt` with start time, emissivity values, measurement tools and the
[calibration](#49-calibration-with-several-points). Keep both files together. If it is missing, the recording opens with the current settings.

### 9.4 So that nothing gets lost

- **Saved continuously:** raw data and CSV files reach the drive about every second, videos about every two seconds. After a
  crash, only the last moment is missing at most.
- **After a crash**, the next start completes interrupted videos and compressed raw data so that they open normally, and names
  the files.
- **Little space:** below 2 GB the program warns you. Below 200 MB it closes all recordings and starts no new ones; single
  photos remain possible.
- **Write errors** end the affected recording with a message in the red bar. An interval series only ends when three photos in
  a row fail.
- **Long videos** continue in `…_teil2.avi`, `…_teil3.avi` before reaching 2 GB (*Teil* is German for part).
- **Nothing is overwritten:** if the name already exists, `_2`, `_3` … follows.
- **Opening a file while recordings are running:** they wait and go on with the next live picture. Values from the opened file
  do not get into them.

---

## 10. Analyzing

### 10.1 Opening recordings

**Open** (Ctrl+O), or drag files and folders into the window:

- **`.tcraw`**: raw data recording or photo. Several together or a whole interval folder become a series.
- **`.csv`**: temperature table. The program asks for the emissivity values it was saved with. If you do not know them, leave the
  defaults; exactly the values of the table are then displayed.

**Overview of the recordings** (*new in version 0.9.0*): **🗂** next to **Open** or **Capture → Save location → Overview** shows all
raw data in the save location with a small picture, newest first. Time, size, duration, lowest and highest temperature and the
number of alarms are given with it. A folder with raw data, such as an interval series, is one entry. The field at the top
searches the names, **Read again** adds files saved in the meantime. The picture is from the middle of the recording, for a
series from the first photo; it is calculated with the emissivity values of the companion file. For unreadable files, the reason
is shown. Videos and photos without raw data do not appear. As usual, **Open** ends the live image.

![Overview of the recordings with small pictures](images/uebersicht.jpg)

If the saved settings differ, a blue bar asks: **Apply** or **Keep current**.

**Playback:** the space bar plays and pauses, ⏮ ⏭ go from frame to frame, a click in the chart jumps to that position. Emissivity
values, palette and tools can be changed; temperatures and chart are recalculated.

**Back to the live image:** **Disconnect**, choose the camera under **Source** and **Connect**.

Damaged files are read as far as possible. An incomplete last frame is left out; unreadable files of a series are skipped and
named under **Events**.

**Large series** (*new in version 0.9.0*): up to 2 GB, a series is kept in memory. Larger ones can be opened just the same;
their frames are only read when they are shown. The files must therefore not be moved or deleted while the series is open. With
thousands of photos, the chart takes a few seconds after every change to tools or emissivity values.

### 10.2 Area analysis

![Analysis with key figures and histogram](images/auswertung.jpg)

**Analysis** at the top right, then choose the whole image or a tool under **Area**:

- maximum, minimum, average, median, standard deviation (σ), range, number of pixels
- **Share above** an adjustable temperature
- histogram: how often each temperature occurs
- for lines, the temperature profile

For circles and polygons, exactly the pixels inside the shape count. **Temperature table (CSV)** and **Save raw image** store the
displayed image.

### 10.3 Comparing

![Comparison of two images](images/vergleich.jpg)

1. **Analysis → Compare …**
2. Choose **Reference recording …**, or press **Remember this image** beforehand.
3. The window shows the current image minus the reference image: red is warmer, blue colder. The table lists both values of every
   tool.
4. **fixed ±** keeps the colors the same, **Save (image and table)** stores the result.

Both images are calculated with the current emissivity values, each with its own
[calibration](#49-calibration-with-several-points), and must be rotated the same way. Camera and object must not move
in between.

### 10.4 Report

![Report window](images/messbericht.jpg)

**Capture → Report …** or in the **Analysis** window. Title, object, name and notes are optional. The result is one HTML file with
image, measurements, limits, chart with marks and alarms. It opens in any browser without the internet and can be printed there or saved as
a PDF. The details you enter appear only in the report and are not saved anywhere else.

**Several images in one report** (*new in version 0.9.0*):

1. In the **Report** window press **➕ Add the image shown**. This keeps the image, measurements, limits and settings as they are.
2. Go on measuring or open another recording and add the next image, up to 40. The window may be closed in between.
3. Give every image a heading and a note, sort with ⬆ ⬇, take out with 🗑.
4. **Save and open**. An overview with highest and lowest value and the result of the limits comes first, then every image on a
   new sheet.

The report then contains only the images added, not the one on display. **Append chart and alarms** adds both as they are shown
when saving. The collection stays after saving but is lost when the program ends; **Remove all** empties it. Language and unit
stay as they were when adding.

### 10.5 Exporting as video or single images

With a recording open, the **Capture** tab contains the section **Export the opened recording**. Every frame or every nth frame is
exported with the current colors, tools and emissivity values. The time in the image is that of the recording.

### 10.6 Evaluating many recordings at once

*New in version 0.9.0.* **Capture → 📊 Evaluate many recordings …** measures all raw data in a folder with the same
measurement tools and shows one row per recording.

![Table with one row per recording, two files are not readable](images/mehrfach.jpg)

1. Choose the **Folder**; the default is the save location. **with subfolders** also takes interval series, every photo becomes a row.
2. **Measurement tools**: the current ones or a [measurement template](#63-measurement-templates), each with its emissivity
   values. **Use the emission values of each recording** takes the values from the companion files instead, where there are any. The
   [calibration](#49-calibration-with-several-points) always comes from the companion file.
3. **Evaluate**. Every frame is read; one hour of raw data usually takes less than a minute. You can close the window and go on
   working. **Cancel** keeps what is finished.
4. **Save as CSV** writes `auswertung_….csv` to the save location, in the unit selected.

**Max** and **Min** are the highest and lowest value of all frames, **Avg** is the average over all frames. **Limit exceeded** names
tools whose alarm limit was exceeded in at least one frame; the waiting time and the alarm on fast change do not count here.
Damaged files do not hold anything up: the reason is given in their row. If only the end of a recording is missing, the rest is
evaluated and this is noted. Clicking a name opens the recording.

---

## 11. Network stream and remote control

**Capture → Network stream**, or **Stream** at the top.

1. Choose **this PC only** or **on the network** (default: on the network, port 8080).
2. **Start stream**. Windows Firewall asks the first time.
3. Open the displayed address in a browser.

| Address | Content |
|---|---|
| `/` | live image with labels and measurements |
| `/stream.mjpg` | video stream, for example for VLC or OBS |
| `/bild.jpg` | single image |
| `/werte.json` | measurements for your own evaluations |
| `/steuerung` | remote control (with password) |

**Remote control:** tick **Allow remote control in the browser** and set a password of at least 4 characters. It changes palette,
temperature range, isotherm, display, emissivity values and tools and starts photo, interval, video, raw data and log. The
remote control page always takes alarm limits in °C.

**Language and colors** of both web pages follow the viewer's browser from version 0.8.0 on, not the program: German if the
browser is set to German, otherwise English, and light or dark.

> **Caution:** The transmission is not encrypted (HTTP), and any device on the same network can watch without a password. Use it
> only on networks you trust, do not forward it to the internet and do not use a password that is valid elsewhere.

At most 64 connections are possible at the same time. After five wrong passwords, every further attempt takes two seconds.

---

## 12. CAN bus

![CAN tab](images/can-bus.png)

Sends measurements cyclically via a PEAK PCAN-USB adapter, for example synchronized with vehicle measurement data. The PEAK driver
with PCAN-Basic is required.

1. First place and name all measurement tools.
2. **CAN** tab: set channel, bit rate (5 kbit/s to 1 Mbit/s, default 500), base ID (default 0x700), ID format and cycle time
   (default 100 ms). The bit rate must match the bus, and the IDs must not be in use there.
3. **Export DBC …** and load the file in the measurement system.
4. **Start CAN output**. The status bar counts the messages sent.

**Layout:** four values per message, signed 16 bit, Intel, factor 0.1 °C. First max, min, center and average of the image, then
each tool (areas and lines with Max, Avg, Min). `0x8000` means “no value”. A difference takes one value in K. If you add, delete
or rename tools, you must export the DBC file again; the program points this out.
Without a camera, or if it delivers no picture for 5 seconds, all values are `0x8000`.

---

## 13. Common tasks

### Monitoring a component on a circuit board

1. Move the camera close and mount it firmly, see [4.4](#44-distance-and-size-of-the-object).
2. Rectangle over the component, **Alarm >** with **Max** and the permitted temperature.
3. If the housing is shiny, apply a matte measuring patch while the device is switched off.
4. Start **Raw data** and **Log**, then switch on the assembly.
5. For permanent monitoring, switch on **Raw data with lead time** instead of recording all the time, see
   [7.4](#74-raw-data-with-lead-time).

### Showing how something warms up when switched on

1. Wait for the cold state, **Analysis → Compare … → Remember this image**.
2. Switch on the device. The comparison window shows the warming in K.
3. **Save (image and table)**.

### Finding cold spots on an outside wall

1. There should be a clear difference between inside and outside, ideally 10 °C or more.
2. Material **Plaster**, reflected and air temperature set to room temperature.
3. Set **Isotherm** to **everything below** and to a temperature slightly below the wall average. If moisture is the question,
   choose **Dew point** instead and enter the measured **Air temperature** and **Humidity** in the **Emissivity** tab.
4. Choose a fixed temperature range so that all rooms are colored the same, then take a photo of each spot.

### Long measurement overnight

1. Check the free space in the **Capture** tab. Raw data needs almost 9 GB per hour, considerably less with **Compress raw
   data losslessly**.
2. Usually raw data with a **time lapse** of 60 s (*new in version 0.9.0*) or **Interval photos** every
   60 s with raw data, plus the **Log** every 10 s are enough.
3. Turn off sleep mode in Windows.
4. The next day, drag the raw data file or the interval folder into the window.

### Comparing two identical parts

1. Place an area of the same size on each part.
2. Create a **Difference ΔT** from the two.
3. Set **Alarm >** and **Alarm <** at the difference, for example +5 K and −5 K.

---

## 14. Settings

Display, emissivity values, measurement tools with limits, save location and the options for recording, stream and CAN apply again
at the next start. They are stored in `%APPDATA%\Waermebild-Studio\einstellungen.txt` on this PC.

**Not saved** are the remote control password and whether stream, remote control or CAN output were switched on. They are off after
every start.

**Resetting:** **Capture → Settings → Reset everything …** restores the state of the first start, including the measurement tools,
language and theme. Your own materials are kept. The button is locked during a recording. Only the emissivity values are reset by
**Reset (ε 0.95 · 22 °C · 1 m)** in the **Emissivity** tab.

Unusable lines in the file are skipped. A completely unreadable file is set aside as `einstellungen_defekt.txt`.

### 14.1 Language and theme

*Included from version 0.8.0 on.* **Image** tab, at the very bottom in the section **Interface**:

| Setting | Choices | Default |
|---|---|---|
| **Sprache / Language** | Automatic, Deutsch, English | Automatic: German on a German Windows, otherwise English |
| **Theme** | System, Light, Dark | Dark; *System* follows the Windows setting |

![Image tab with the Interface section in the light theme](images/oberflaeche.jpg)

Both take effect immediately and also apply at the next start.

**What follows the language:** all texts in the window, messages, help, the report and the labels on photos and videos. Numbers
appear as 36.5 in English and as 36,5 in German; you can always enter either. The date is 2025-12-31 or 31.12.2025.

**What stays the same:** CSV files, alarm log, CAN signals and DBC file, `/werte.json`, the settings file, file names and the folder
“Wärmebild-Studio”. The number format of the CSV files depends only on **CSV for German Excel**. Names of existing tools and events
already listed do not change.

Overlays in the thermal image have dark boxes in both themes so that they are readable on any color.

---

## 15. Keyboard shortcuts

| Key | Effect |
|---|---|
| Space | freeze on/off; with opened recordings play/pause |
| F · V · I · R · P | photo · video · interval photos · raw data · log |
| M | set a mark with text in the chart |
| 1 · 2 · 3 · 4 | select · spot · area · line |
| Arrow keys | move the selected tool by 1 pixel, with Shift by 10 |
| Ctrl+C · Ctrl+V | copy · paste the selected tool |
| Del · Esc | delete the selected tool · back to selecting |
| Ctrl+Z · Ctrl+Y | undo · redo |
| Ctrl+O · F1 | open recording · help |
| F11 | full screen on and off, Esc also leaves it |
| Mouse wheel · + · − | enlarge the image and make it smaller |
| 0 | show the whole image |

The shortcuts are off while you type in an input field.

---

## 16. Troubleshooting

| Problem | Cause and solution |
|---|---|
| Only the demo scene, no camera | try another cable or port, press **Search**, choose under **Source**, **Connect** |
| Camera is not found | another program is using it: close it there. The camera must deliver 256 × 384 images |
| “no image from the camera for … s” | check the cable, **Disconnect** and **Connect** |
| Metal is displayed far too cold | emissivity too high or reflection, see [4.1](#41-emissivity-ε) and [4.2](#42-reflective-surfaces) |
| “–” is shown instead of a temperature | emissivity too low or reflected temperature too high, see [4.3](#43-reflected-temperature) |
| Small component too cold | smaller than 3 × 3 pixels: move closer, see [4.4](#44-distance-and-size-of-the-object) |
| Values drift after plugging in | let the camera warm up for a few minutes |
| Hot patch moves with the camera | reflection |
| Colors keep jumping | set **Temperature range of the colors** to **Fixed** |
| Numbers in Excel in one column or as text | switch **CSV for German Excel** and save again |
| No further tool possible | 16 are in use: delete one |
| No alarm at a spot that is too cold | choose **Min** instead of Max for “Alarm <” |
| Alarm comes with every short outlier | set **Alarm only after** to a few seconds, see [7.1](#71-setting-a-limit) |
| Alarm on fast change does not come | if **measuring …** is shown all the time, choose a higher limit, see [7.3](#73-alarm-on-fast-change) |
| Part of the image is missing | it is enlarged: key **0** or **🔍 … ✕** in the image |
| Alarm sound is annoying | **Measure → Alarms → Mute**, or untick **Sound** |
| A series says “has been changed meanwhile” or can no longer be read | files were moved, deleted or overwritten: open it again |
| Recording ends on its own | read the red bar: drive full or removed |
| “The images have different sizes” | rotate both recordings the same way |
| Stream cannot be reached | Firewall question confirmed? Both devices on the same network? **on the network** selected? Port free? |
| Remote control locked | set a password of at least 4 characters |
| The interface is in the wrong language | **Image** tab (German *Bild*), at the very bottom **Sprache / Language** |
| Recording buttons are in a second row | the window is narrow: make it larger, see [2.1](#21-small-windows) |
| CAN does not start | install the PEAK driver with PCAN-Basic, check the channel |
| CAN reports send errors | check bit rate, terminating resistors and wiring |
| Measurement system shows wrong CAN values | export the DBC again after changes to the tools |

---

## 17. Frequently asked questions

**How accurate is the display?**
That depends on the camera; its data sheet states the tolerance. Errors from emissivity, reflection and distance come on top. A
series of measurements with this program against a reference thermometer has not been done yet.

**Can I change the emissivity after the measurement?**
Yes, if raw data (`.tcraw`) was saved. Not in a plain PNG or video.

**Does the isotherm show me the cause?**
No, it only colors temperatures. A reflection can be colored, too.

**Does the measurement continue while I look at a frozen image?**
Yes, only the display stands still.

**Are measurements lost when the PC is busy?**
No (*new in version 0.9.0*). Frames that arrive in the meantime are caught up on and measured with their own time: for
alarms, chart, log and raw data, *new in version 0.10.0* also for videos and the file with their measurements
([9.2](#92-settings-in-the-capture-tab)). There are limits only if the window stands still for long, for example because a file
dialog is left open: after more than ten seconds frames can be missing in the video, after a good three minutes in everything
else, too. The program reports both.

**Does the program transfer data to the internet?**
No. There is no telemetry and no update check. Only stream and CAN pass values on, and both must be started by hand.

**Is my report tied to a name?**
Only if you enter one. Images and tables contain date and measurements, but no user name.

What might come next is described in the [ideas for later](IDEEN.md) and the [roadmap](../ABLAUFPLAN.md) (both in German).

---

## 18. Files and formats

The file names are German in both languages.

| File | Content |
|---|---|
| `foto_….png`, `intervall_…` | photos and folders of the interval series |
| `video_….avi`, `video_…_messwerte.csv` | video and measurements of every frame |
| `rohdaten_….tcraw`, `….tcraw.txt` | raw data and companion file |
| `temperaturverlauf_….csv` | continuous log |
| `verlauf_export_….csv` | CSV export of the chart |
| `temperaturen_….csv`, `rohbild_….tcraw` | single image from the analysis |
| `alarm_….png`, `alarme_….csv` | alarm photos and alarm log |
| `alarm_….tcraw`, `….tcraw.txt` | raw data of an alarm with lead time |
| `bericht_….html`, `vergleich_…` | report and comparison |
| `aufnahme_….avi`, `bilder_…` | exported recording |
| `auswertung_….csv` | table over many recordings |

**`.tcraw`** – header: `TCRAW001`, width and height (u32 each, little-endian), 8 bytes reserved. Then for each frame the time in ms
(f64) and the raw values (u16, kelvin × 64).

**`.tcraw`, compressed** (*since version 0.11.0*) – header as above, but `TCRAW002`. Then for each frame: length of the data
(u32), kind (u8: 0 = raw values as above, 1 = packed), `WBF`, time in ms (f64), CRC-32 over these 16 bytes and the data (u32), the
data. The directory is at the end: for each frame its position in the file (u64) and time (f64), then the start of the directory
(u64), the count (u32), CRC-32 (u32), `WBSINDEX`. Every frame is packed on its own; the method is in `src/pack.rs`.

**`.tcraw.txt`** – readable text: start time, emissivity values, measurement tools and calibration (`abgleich = displayed>true …`
in °C), for alarm recordings also the alarms.

**Temperature table `.csv`** – one row per image row, values in °C after all corrections.

**Chart/log `.csv`** – date/time to the millisecond, elapsed milliseconds, one column per measured value. The CSV export
adds “Verdichtet auf [s]” (condensed to) if older values are condensed, and “Marke” (mark) if marks are set.

**Building it yourself:** see the [README](../README.md#selbst-bauen) (in German).

---

## 19. Glossary

| Term | Meaning |
|---|---|
| **Calibration** | compensation of the camera's deviation at several temperatures |
| **DBC** | file that explains the CAN messages to a measurement system |
| **Dew point** | temperature at which water condenses from the air |
| **Emissivity ε** | how well a surface radiates heat, 0 to 1 |
| **Histogram** | bar chart showing how often each temperature occurs |
| **Isotherm** | temperature range highlighted in color in the image |
| **K (kelvin)** | unit for temperature differences; a difference of 1 K = a difference of 1 °C |
| **Median** | middle value when all pixels are sorted |
| **Message** | a data packet on the CAN bus |
| **MJPEG** | video made of individual JPG images |
| **Offset** | fixed amount added to all values |
| **Palette** | assignment of temperatures to colors |
| **Raw data** | unchanged measured values of the camera |
| **Reflected temperature** | temperature of whatever is reflected in the surface |
| **Standard deviation (σ)** | how much the values vary around the average |
| **UVC** | standard for USB cameras |
