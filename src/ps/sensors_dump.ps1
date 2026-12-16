$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
function T($t) { ''; "==== $t ====" }
T 'Système'
$c = Get-CimInstance Win32_Processor | Select-Object -First 1
"Processeur : $($c.Name) [$($c.Manufacturer)]"
$os = Get-CimInstance Win32_OperatingSystem; "Windows : $($os.Caption) $($os.Version)"
$cs = Get-CimInstance Win32_ComputerSystem; "Machine : $($cs.Manufacturer) $($cs.Model)"
$adm = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator); "Administrateur : $adm"
try { $dg = Get-CimInstance -Namespace root/Microsoft/Windows/DeviceGuard Win32_DeviceGuard -ErrorAction Stop; "VBS : $($dg.VirtualizationBasedSecurityStatus) · services : $($dg.SecurityServicesRunning -join ',')" } catch {}
T 'PawnIO'
(sc.exe query PawnIO) -join [Environment]::NewLine
Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -like '*PawnIO*' } | ForEach-Object { "Installé : $($_.DisplayName) $($_.DisplayVersion)" }
T 'Zones thermiques ACPI'
Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name) : $([math]::Round($_.HighPrecisionTemperature/10 - 273.15,1)) °C" }
Get-CimInstance -Namespace root/wmi MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue | ForEach-Object { "$($_.InstanceName) : $([math]::Round($_.CurrentTemperature/10 - 273.15,1)) °C" }
T 'LibreHardwareMonitor'
try {
  $a = [Reflection.Assembly]::LoadFrom('{{DLL}}'); "Version : $($a.GetName().Version)"
  $pc = New-Object LibreHardwareMonitor.Hardware.Computer
  $pc.IsCpuEnabled = $true; $pc.IsGpuEnabled = $true; $pc.IsMotherboardEnabled = $true; $pc.IsStorageEnabled = $true; $pc.IsMemoryEnabled = $true
  $pc.Open()
  foreach ($h in $pc.Hardware) { $h.Update(); foreach ($s in $h.SubHardware) { $s.Update() } }
  Start-Sleep -Milliseconds 800
  foreach ($h in $pc.Hardware) { $h.Update(); foreach ($s in $h.SubHardware) { $s.Update() } }
  foreach ($h in $pc.Hardware) {
    ''; "[$($h.HardwareType)] $($h.Name)"
    foreach ($s in (@($h.Sensors) + @($h.SubHardware | ForEach-Object { $_.Sensors }))) { "  $($s.SensorType) · $($s.Name) = $($s.Value)" }
  }
  T 'Rapport LibreHardwareMonitor'
  $pc.GetReport()
  $pc.Close()
} catch { "ERREUR : $($_.Exception.ToString())" }
