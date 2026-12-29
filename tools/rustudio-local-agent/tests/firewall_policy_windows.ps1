# Runs the actual PowerShell firewall predicate against purely synthetic
# NetSecurity cmdlet results. No real rule is queried or modified.
# Run: powershell.exe -NoProfile -File tools/rustudio-local-agent/tests/firewall_policy_windows.ps1
$ErrorActionPreference='Stop'
$source=Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\src\firewall.ps1') -Raw
$ps=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$cases=[ordered]@{
 'ordinary-null'=0; 'extended-null'=0; 'empty-package'=0; 'any-package'=0; 'case-insensitive-program'=0
 'package-sid'=3; 'package-missing'=3; 'package-space'=3; 'package-nonstring'=3
 'wrong-program'=3; 'any-program'=3; 'missing-program'=3; 'no-app'=3
 'relative'=2; 'unc'=2; 'extended-unc'=2; 'device'=2; 'wildcard'=2
 'profile-disabled'=2; 'profile-count'=2; 'rule-disabled'=3; 'inbound'=3; 'allow'=3; 'rule-profile'=3
 'address'=3; 'protocol'=3; 'port'=3; 'service'=3; 'interface'=3; 'interface-type'=3; 'user'=3; 'machine'=3
}
$mocks=@'
$normal='D:\Fixture\offline-test\rustudio.exe'
$env:RUSTUDIO_EXPECT_EXE=$normal
switch($case){
 'extended-null' {$env:RUSTUDIO_EXPECT_EXE='\\?\'+$normal}
 'relative' {$env:RUSTUDIO_EXPECT_EXE='D:Fixture\offline-test\rustudio.exe'}
 'unc' {$env:RUSTUDIO_EXPECT_EXE='\\server\share\rustudio.exe'}
 'extended-unc' {$env:RUSTUDIO_EXPECT_EXE='\\?\UNC\server\share\rustudio.exe'}
 'device' {$env:RUSTUDIO_EXPECT_EXE='\\.\D:\Fixture\offline-test\rustudio.exe'}
 'wildcard' {$env:RUSTUDIO_EXPECT_EXE='D:\Fixture\*\rustudio.exe'}
}
function Get-NetFirewallProfile {
 param($PolicyStore)
 if($PolicyStore -ne 'ActiveStore'){throw 'wrong profile store'}
 $names=@('Domain','Private','Public')
 if($case -eq 'profile-count'){$names=@('Domain','Private')}
 foreach($n in $names){[pscustomobject]@{Name=$n;Enabled= -not ($case -eq 'profile-disabled' -and $n -eq 'Public')}}
}
function Get-NetFirewallApplicationFilter {
 param($PolicyStore,$Program)
 if($PolicyStore -ne 'ActiveStore' -or $Program -cne $normal){throw 'lookup did not use an exact ordinary DOS path'}
 if($case -eq 'no-app'){return}
 $app=[ordered]@{Program=$normal;Package=$null}
 switch($case){
  'empty-package' {$app.Package=''}
  'any-package' {$app.Package='Any'}
  'package-sid' {$app.Package='S-1-15-2-12345'}
  'package-missing' {$app.Remove('Package')}
  'package-space' {$app.Package=' '}
  'package-nonstring' {$app.Package=@('Any')}
  'wrong-program' {$app.Program='D:\Other\offline-test\rustudio.exe'}
  'any-program' {$app.Program='Any'}
  'missing-program' {$app.Remove('Program')}
  'case-insensitive-program' {$app.Program=$normal.ToLowerInvariant()}
 }
 [pscustomobject]$app
}
function Get-NetFirewallRule {
 param($AssociatedNetFirewallApplicationFilter)
 $e='True';$d='Outbound';$a='Block';$p='Any'
 if($case -eq 'rule-disabled'){$e='False'}
 if($case -eq 'inbound'){$d='Inbound'}
 if($case -eq 'allow'){$a='Allow'}
 if($case -eq 'rule-profile'){$p='Private'}
 [pscustomobject]@{Enabled=$e;Direction=$d;Action=$a;Profile=$p}
}
function Get-NetFirewallAddressFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$v='Any';if($case -eq 'address'){$v='127.0.0.1'};[pscustomobject]@{LocalAddress='Any';RemoteAddress=$v}}
}
function Get-NetFirewallPortFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$protocol='Any';$port='Any';if($case -eq 'protocol'){$protocol='TCP'};if($case -eq 'port'){$port='443'};[pscustomobject]@{Protocol=$protocol;LocalPort='Any';RemotePort=$port}}
}
function Get-NetFirewallServiceFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$v='Any';if($case -eq 'service'){$v='SomeService'};[pscustomobject]@{Service=$v}}
}
function Get-NetFirewallInterfaceFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$v='Any';if($case -eq 'interface'){$v='Ethernet'};[pscustomobject]@{InterfaceAlias=$v}}
}
function Get-NetFirewallInterfaceTypeFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$v='Any';if($case -eq 'interface-type'){$v='Wireless'};[pscustomobject]@{InterfaceType=$v}}
}
function Get-NetFirewallSecurityFilter {
 param([Parameter(ValueFromPipeline=$true)]$Rule)
 process{$u='Any';$m='Any';if($case -eq 'user'){$u='S-1-5-21-1'};if($case -eq 'machine'){$m='S-1-5-21-2'};[pscustomobject]@{LocalUser=$u;RemoteUser='Any';RemoteMachine=$m}}
}
'@
foreach($entry in $cases.GetEnumerator()){
 $payload='$case='+[char]39+$entry.Key+[char]39+[Environment]::NewLine+$mocks+[Environment]::NewLine+$source
 $coded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($payload))
 & $ps -NoLogo -NoProfile -NonInteractive -EncodedCommand $coded
 $actual=$LASTEXITCODE
 if($actual -ne $entry.Value){throw "FAIL $($entry.Key): expected $($entry.Value), got $actual"}
 Write-Output "PASS $($entry.Key): $actual"
}
Write-Output "PASS $($cases.Count)/$($cases.Count) synthetic cases"
