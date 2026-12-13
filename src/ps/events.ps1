$start = (Get-Date).AddDays(-{{DAYS}})
$disks = @{}; Get-PhysicalDisk | ForEach-Object { $disks["$($_.DeviceId)"] = $_.FriendlyName }
$pci = @{}; Get-CimInstance Win32_PnPEntity -Filter "PNPDeviceID LIKE 'PCI%'" | ForEach-Object { if ($_.PNPDeviceID -match 'VEN_([0-9A-F]{4})&DEV_([0-9A-F]{4})') { $k = "$($Matches[1]):$($Matches[2])"; if (-not $pci[$k]) { $pci[$k] = $_.Name } } }
$out = New-Object System.Collections.Generic.List[object]
foreach ($log in @({{LOGS}})) {
  try { $ev = Get-WinEvent -FilterHashtable @{ LogName = $log; Level = {{LEVELS}}; StartTime = $start } -MaxEvents {{MAX}} -ErrorAction Stop } catch { $ev = @() }
  foreach ($e in $ev) {
    $m = $e.Message
    if (-not $m) { $m = (@($e.Properties | Select-Object -First 8 | ForEach-Object { "$($_.Value)" }) -join ' | ') }
    if ($m.Length -gt 900) { $m = $m.Substring(0, 900) + '…' }
    $out.Add([pscustomobject]@{
      t = $e.TimeCreated.ToString('o'); log = $log; lvl = [int]$e.Level; p = $e.ProviderName; id = $e.Id; m = $m
      d = @($e.Properties | Select-Object -First 10 | ForEach-Object { "$($_.Value)" })
    })
  }
}
$boots = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-General'; Id = 12; StartTime = $start } -ErrorAction SilentlyContinue | ForEach-Object { $_.TimeCreated.ToString('o') })
[pscustomobject]@{ events = $out; disks = $disks; pci = $pci; boots = $boots }
