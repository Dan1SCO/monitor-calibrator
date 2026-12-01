# Grab one raw YUY2 frame from the Elgato 4K Pro with ffmpeg and print the Y/U/V code of each step of the 16-step
# wedge shown by wedge.ps1 on the loop display, next to the Y a correct full-range RGB -> BT.709 limited conversion gives.
# Usage: elgato-grab.ps1 -Name label
param([string]$Name = 'grab')
$t = $PSScriptRoot; $f = "$t\elgato-$Name.yuyv"
& ffmpeg -hide_banner -loglevel error -y -f dshow -video_size 2560x1440 -framerate 59.94 -pixel_format yuyv422 -i video="Elgato 4K Pro" -frames:v 1 -f rawvideo -pix_fmt yuyv422 $f
$b = [IO.File]::ReadAllBytes($f); $row = 720
for ($k = 0; $k -lt 16; $k++) {
    $x = [int](($k + 0.5) * 2560 / 16); $x -= $x % 2; $o = ($row * 2560 + $x) * 2
    "step {0,2} RGB {1,3} -> Y {2,3} (correct {3,3})  U {4,3} V {5,3}" -f $k, ($k * 17), $b[$o], [math]::Round(16 + $k * 17 * 219 / 255), $b[$o + 1], $b[$o + 3]
}
