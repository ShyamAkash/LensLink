# LensLink

Turn your Android phone into a wireless webcam for Windows 11 x64. Open the phone's dashboard in any browser on the same Wi-Fi network to preview the feed, switch cameras, rotate or flip the picture, adjust zoom and aspect ratio, focus or toggle the flashlight.

[Download the Android app and Windows installer](https://github.com/ShyamAkash/LensLink/releases)

LensLink is an independent DroidCam alternative inspired by DroidCam from Dev47Apps. The projects are unaffiliated.

## Requirements

This is a test build. The Android app needs Android 9 or later, a camera, Wi-Fi and an IPv4 address. The phone handles capture and runs the HTTP server. The Windows receiver and camera source are written in Rust.

If you installed the Android test build from v0.1.0 or v0.1.1, uninstall it before installing v0.1.2. The APK uses a new test signing key. Keep your existing v0.1.1 Windows receiver.

## Start sharing

1. Install the APK using the phone's package installer. Android may ask you to allow installation from your file manager or browser. Developer options and USB debugging can stay off for normal use. If device policy blocks sideloading, this build has no Play Store listing.
2. Connect the phone and viewers to the same trusted network. Tap Start camera and allow camera access. Leave the app visible. The address appears at the top of the screen.
3. Open the entire displayed address in a browser on another device. Tap the preview to focus. Auto focus resumes the default focus mode. Controls reflect the selected camera's reported capabilities. A change from one viewer affects all viewers.
4. To use the webcam, extract the Windows ZIP, run LensLink-Setup.exe and approve the administrator prompt. The installer is unsigned. Open LensLink from Start, paste the phone address and click Connect. Keep the receiver running. Select LensLink in your calling app. Windows adds a virtual camera label to the name.
5. Stop sharing on the phone to close the server and disconnect all viewers. Switching away from the phone app also stops sharing when the activity becomes hidden. Stopping just the Windows receiver leaves web access active.

## Rotate or flip the camera

Use the controls on the phone or open the phone address in a browser. Choose 0°, 90°, 180° or 270° clockwise relative to the phone's automatic orientation. **Flip left/right** mirrors the displayed image horizontally. **Flip up/down** mirrors it vertically. You can use both together. **Reset** restores 0° and turns off both flips without changing the other settings.

The phone applies these changes to the live stream and still images. The Windows webcam receives the same picture. Tap the subject in the displayed preview to focus. Orientation settings carry over when you switch lenses and return to their defaults when you stop sharing.

## Access and video

Sharing uses unencrypted local HTTP without a password. Any device that can reach the phone's Wi-Fi address on TCP port 8080 can view and control it. The app accepts up to ten simultaneous MJPEG connections including the phone preview. Each viewer consumes bandwidth. Use a trusted private network. Guest Wi-Fi or client isolation may block connections between devices.

The phone requests a capture size near 1280 by 720. The phone crops to the selected aspect, rotates and flips the pixels, then encodes each frame once for all viewers. Portrait orientation inverts the wide ratios. Windows fits the picture inside a 1280 by 720 NV12 frame and targets 30 frames per second. It repeats the current image if needed and goes black after about 1.5 seconds without a fresh frame. Actual speed depends on camera hardware, encoding time and Wi-Fi. This version sends video only.

The installer first attempts to register a system-wide Media Foundation camera. If Windows rejects registration, setup tries a 64-bit DirectShow capture filter. In compatibility mode, choose LensLink in a DirectShow application such as OBS. Some browsers and Windows Camera may omit the compatibility device. The installer records both attempts in `C:\Program Files\LensLink\LensLink-Setup.log`. Use one receiver at a time on a PC. Interactive users of the same PC share the frame channel. The setup program installs a Start menu shortcut and an uninstaller in Windows Settings.

## Quick checks

- In the Windows app click Test camera, then select LensLink in OBS under Video Capture Device. Look for a moving white bar. Stop the pattern before connecting to the phone. This checks the Windows output independently of Wi-Fi.
- If the pattern works but the phone preview fails, check the displayed Wi-Fi address and try opening it directly in a browser. Reconnect using the new address after a network change.
- If version 0.1.0 failed with 0x80004003, close its setup window and run 0.1.1 directly. A completed installation must be uninstalled before reinstalling. If the camera is missing, check the Windows 11 version and the setup log. Restart the calling app after installing. Apps that filter virtual cameras may omit it.
- To remove LensLink, close the receiver and camera clients and uninstall from Windows Settings. Restart if prompted to release the camera DLL.

## HTTP API

Use the address printed on the phone as the base URL. Send a JSON object with application/json and a Content-Length for writes. Use the camera IDs returned by the first endpoint. State changes return the latest requested settings. The status field shows whether the camera has started delivering frames. Lens changes are asynchronous.

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /v1/cameras | Camera IDs, labels, torch support, focus modes, maximum zoom and capture size |
| GET | /v1/state | Active lens and current controls |
| PATCH | /v1/state | Any subset of camera, torch, zoom, aspect, focus, rotation, flipHorizontal and flipVertical |
| POST | /v1/focus | Normalized x and y from zero to one, measured from the top left of the displayed picture |
| GET | /v1/preview.mjpg | Multipart JPEG preview |
| GET | /v1/frame.jpg | Current still frame |

The torch value is a Boolean. Zoom ranges from one to the selected lens's maxZoom. Aspect accepts the three strings shown on the dashboard. The focus setting accepts auto. Switching lenses resets zoom, torch and focus unless included in the same update. A camera with autofocus but no focus regions refocuses at the centre. Fixed focus lenses disable the focus control.

The numeric `rotation` field accepts 0, 90, 180 or 270. The Boolean fields `flipHorizontal` and `flipVertical` act after rotation. Omitted fields keep their previous values. For example, send this JSON to `PATCH /v1/state` for a clockwise quarter turn followed by a left/right flip.

```json
{"rotation":90,"flipHorizontal":true,"flipVertical":false}
```

Example using Python with the requests package

```python
import requests

base = input("Phone URL ").strip().rstrip("/")
cameras = requests.get(base + "/v1/cameras", timeout=5).json()
print(cameras)
lens = cameras[0]
settings = dict(camera=lens["id"], zoom=min(1.5, lens["maxZoom"]), aspect="4:3")
if lens["torch"]:
    settings["torch"] = True
result = requests.patch(base + "/v1/state", json=settings, timeout=5)
result.raise_for_status()
print(result.json())
if lens["autofocus"]:
    requests.post(base + "/v1/focus", json=dict(x=0.5, y=0.5), timeout=5).raise_for_status()
```

## Build from source

### Android

Use Bash with JDK 21, Android SDK platform 35 and Build Tools 35.0.0. Set ANDROID_HOME to the SDK root. The script uses javac, D8, aapt2, zipalign and apksigner directly.

```bash
cd android
read -rs -p 'Local signing password ' LENSLINK_PASS
export LENSLINK_PASS
bash build.sh
unset LENSLINK_PASS
```

The first build creates a private test key in your home directory. Use at least six characters. Keep the key and password to sign your own updates. You can set LENSLINK_KEY to a different keystore path. The distributed test APK uses a separate local signing key. Uninstall that copy before installing your own signed build.

Test the frame transform and focus mapping without a phone or Android SDK. Run these commands from the android directory.

```bash
classes=$(mktemp -d)
javac -d "$classes" src/dev/lenslink/Transform.java tests/TransformTest.java
java -cp "$classes" dev.lenslink.TransformTest
```

### Windows

Use a 64-bit Rust toolchain, Visual Studio C++ Build Tools with the Windows 11 SDK and NSIS 3 on PATH. From the windows directory run

```powershell
cargo test --locked
cargo build --release --locked
makensis setup.nsi
```

The build produces the receiver, camera DLL and the installer. The supplied binaries were cross-compiled with Rust 1.89 for x86_64-pc-windows-gnu and packaged with NSIS 3.11. For cross-builds pass the target output directory to makensis with -DBIN=target/x86_64-pc-windows-gnu/release.

The Rust tests cover framing limits, address parsing and padding. The non-Windows command line build takes an IPv4 address and decodes 20 preview frames for a transport check. The browser and decoder were exercised against the Java server with simulated frames. On a Windows Server 2025 runner, setup fell back to DirectShow and FFmpeg captured the moving test pattern. Physical phone capture, Windows 11 Media Foundation registration and end-to-end performance still need device testing.
