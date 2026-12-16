# GamePadTester

A desktop gamepad tester written in Rust

## Features

- Live controller drawing with PlayStation or Xbox labels, chosen automatically
- Button test that remembers which buttons you have pressed
- Stick position, 3-second drift test and circularity error
- Trigger travel and peak values
- Raw axis data
- Touchpad and gyroscope (on controllers that have them, such as DualShock 4 and DualSense)
- Rumble test for both motors
- Connection type and battery level
- Approximate polling rate
- Text report export (`padtest-report.txt`)

## Requirements

- [Rust](https://rustup.rs/) (stable)
- [CMake](https://cmake.org/) and a C/C++ compiler (on Windows: Visual Studio Build Tools). SDL2 is built from source and linked statically.

Developed for Windows. Other platforms have not been tested.

## Build and run

```sh
cargo run --release
```

If CMake fails with a `cmake_minimum_required` error, set this first (PowerShell):

```powershell
$env:CMAKE_POLICY_VERSION_MINIMUM="3.5"
```

## Usage

1. Connect a controller over USB or Bluetooth.
2. Press buttons and move the sticks and triggers.
3. For the drift test, let go of the sticks and click **Test drift**. Put the controller on a table to check the gyroscope at rest.
4. For the polling rate, click **Measure polling rate** and keep rotating the left stick.

Close DS4Windows (and disable HidHide) to test a PlayStation controller directly.

## Limitations

- Polling rate is an estimate measured in software.
- Battery is reported as a level, not a percentage, and may be unknown.
- A stick is flagged for drift when its resting offset is above 0.10.

## License

[MIT](LICENSE)

## Author

This program was written by Claude, an AI assistant made by Anthropic.
