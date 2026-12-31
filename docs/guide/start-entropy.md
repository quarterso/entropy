# Entropy: getting started

> Downloads, when there are any, are under Releases. How to install one is under Install in the [README](../../README.md). To build the app yourself, see [BUILD.md](../../BUILD.md).

Entropy is the app for data: tables of measurements, curve fits, SQL over files, and notebooks.

## Install: a plain folder
Nothing is installed and no administrator is needed. To remove Entropy, delete the folder. If you added it to the Start menu of Windows, delete that entry too: right-click it, **Open file location**. Your settings stay, [see where](settings.md#files). You need no account.

| System | Steps | The warning, because nothing is signed yet |
|---|---|---|
| Windows 10 or 11, 64 bit | Right-click the zip, **Properties**, tick **Unblock** if it is there. Unpack. Open `Entropy\Entropy.exe` | "Windows protected your PC": **More info**, **Run anyway** |
| macOS 12 or newer | Open the `.dmg`, drag the app to Applications. Open `Entropy.app` | macOS says it cannot check the app: **System Settings**, **Privacy & Security**, **Open Anyway** |
| Linux with a desktop | Unpack. In a terminal: `chmod +x Entropy/Entropy`, then `./Entropy/Entropy` | None |

Run only what you got from us. Check it first with `SHA256SUMS` from the same page ([how](start.md#check-the-download)).

## Your first task
1. On the start page click **Try fitting a curve**. The temperature of a block that cools opens. The data is made up.
2. Select **temperature** at the right, scroll to **Curve fit** and click **Exponential**. The time constant is about 14.2 min.
3. Click **Save report…** for a page, or **Export to Excel…** for a workbook.

## To see what changed between two lists
On the start page click **Try comparing example lists…** and choose a folder. Two versions of a made-up BOM are written there and compared: one value changed, one part added, one removed. Then **Save report…** or **Export to Excel…** at the left. For your own files click **Compare two lists…**.

## Next
[Entropy: how to](entropy.md) · [what it never checks](entropy-limits.md) · [every command](commands-entropy.md)

An answer looks wrong? [Tell us](report.md). Every check says PASS, FAIL or Not checked, and Not checked is never a pass.
