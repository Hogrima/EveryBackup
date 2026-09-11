$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$taskRoot = Split-Path -Parent $PSScriptRoot
$resourceDirectory = Join-Path $taskRoot 'resources'
New-Item -ItemType Directory -Path $resourceDirectory -Force | Out-Null
$bitmap = New-Object System.Drawing.Bitmap 256,256
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.Clear([System.Drawing.Color]::FromArgb(31,61,41))
$fill = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(202,237,128))
$pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(202,237,128)),12
$pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
$points = [System.Drawing.PointF[]]@([System.Drawing.PointF]::new(128,53),[System.Drawing.PointF]::new(211,96),[System.Drawing.PointF]::new(128,139),[System.Drawing.PointF]::new(45,96))
$graphics.FillPolygon($fill,$points)
$graphics.DrawLines($pen,[System.Drawing.PointF[]]@([System.Drawing.PointF]::new(48,130),[System.Drawing.PointF]::new(128,173),[System.Drawing.PointF]::new(208,130)))
$graphics.DrawLines($pen,[System.Drawing.PointF[]]@([System.Drawing.PointF]::new(48,165),[System.Drawing.PointF]::new(128,208),[System.Drawing.PointF]::new(208,165)))
$pngPath = Join-Path $resourceDirectory 'icon.png'
$bitmap.Save($pngPath,[System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
$bitmap.Dispose()
$fill.Dispose()
$pen.Dispose()
$pngBytes = [System.IO.File]::ReadAllBytes($pngPath)
$stream = [System.IO.File]::Create((Join-Path $resourceDirectory 'icon.ico'))
$writer = New-Object System.IO.BinaryWriter $stream
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]1)
$writer.Write([byte]0)
$writer.Write([byte]0)
$writer.Write([byte]0)
$writer.Write([byte]0)
$writer.Write([uint16]1)
$writer.Write([uint16]32)
$writer.Write([uint32]$pngBytes.Length)
$writer.Write([uint32]22)
$writer.Write($pngBytes)
$writer.Dispose()
Write-Output 'Created resources/icon.png and resources/icon.ico'
