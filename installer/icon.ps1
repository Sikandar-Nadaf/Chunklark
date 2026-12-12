param([string]$Path)
Add-Type -AssemblyName System.Drawing
$bitmap = [Drawing.Bitmap]::new(64,64)
$canvas = [Drawing.Graphics]::FromImage($bitmap)
$canvas.SmoothingMode = 'AntiAlias'
$green = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(0,103,54))
$canvas.FillEllipse($green,0,0,63,63)
$pen = [Drawing.Pen]::new([Drawing.Color]::White,5)
$pen.StartCap = $pen.EndCap = 'Round'
$canvas.DrawLine($pen,32,14,32,37)
$canvas.DrawLine($pen,20,26,32,38)
$canvas.DrawLine($pen,44,26,32,38)
$canvas.DrawLine($pen,18,47,46,47)
$icon = [Drawing.Icon]::FromHandle($bitmap.GetHicon())
$file = [IO.File]::Create($Path)
try { $icon.Save($file) }
finally {
    $file.Dispose()
    $icon.Dispose()
    $pen.Dispose()
    $green.Dispose()
    $canvas.Dispose()
    $bitmap.Dispose()
}
