$inv = [Globalization.CultureInfo]::InvariantCulture
$lhm = $null; $hwt = ''
try {
  [void][Reflection.Assembly]::LoadFrom('{{LHM_DIR}}\LibreHardwareMonitorLib.dll')
  $lhm = New-Object LibreHardwareMonitor.Hardware.Computer
  $lhm.IsCpuEnabled = $true; $lhm.IsGpuEnabled = $true; $lhm.IsMotherboardEnabled = $true; $lhm.IsStorageEnabled = $true
  $lhm.Open()
  $hwt = (@($lhm.Hardware) | ForEach-Object { "$($_.HardwareType)" }) -join ','
} catch { $lhm = $null }
$nv = '{{NVSMI}}'; $hasNv = Test-Path $nv
while ($true) {
  $rows = $null
  if ($lhm) {
    $sb = New-Object Text.StringBuilder
    try {
      foreach ($h in $lhm.Hardware) {
        $h.Update(); foreach ($sh in $h.SubHardware) { $sh.Update() }
        foreach ($s in (@($h.Sensors) + @($h.SubHardware | ForEach-Object { $_.Sensors }))) {
          $st = "$($s.SensorType)"
          if (($st -eq 'Temperature' -or $st -eq 'Power') -and $s.Value -ne $null) {
            [void]$sb.Append($st).Append("`t").Append("$($h.HardwareType)").Append("`t").Append($s.Name).Append("`t").Append(([double]$s.Value).ToString('0.##', $inv)).Append("`n")
          }
        }
      }
    } catch {}
    $rows = $sb.ToString()
  }
  $nvo = $null; if ($hasNv) { $nvo = & $nv --query-gpu=temperature.gpu,power.draw --format=csv,noheader,nounits 2>$null | Select-Object -First 1 }
  $o = [pscustomobject]@{ lhm = if ($lhm) { $rows } else { 'OFF' }; hw = $hwt; nv = $nvo }
  [Console]::Out.WriteLine(($o | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
  Start-Sleep -Milliseconds 800
}
