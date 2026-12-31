# Draws the four Store screenshots in the four languages with Edge, over the ones in design/store.
$ErrorActionPreference = "Stop"
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$store = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$folders = @{ es = "es-mx"; en = "en-us"; fil = "fil-ph"; hi = "hi-in" }
$names = "1-portada", "2-formulario", "3-barra-rapida", "4-a-tu-manera"
$browser = Join-Path $env:TEMP "khipu-store-render"
foreach ($lang in $folders.Keys) {
    foreach ($i in 0..3) {
        $page = ([uri](Join-Path $PSScriptRoot "p$($i + 1).html")).AbsoluteUri + "?lang=$lang"
        $out = Join-Path $store "$($folders[$lang])\$($names[$i]).png"
        Start-Process $edge -Wait -ArgumentList "--headless", "--user-data-dir=`"$browser`"", "--hide-scrollbars", "--force-device-scale-factor=1", "--window-size=3840,2160", "--virtual-time-budget=5000", "--screenshot=`"$out`"", $page
    }
}
Remove-Item $browser -Recurse -Force
