<# Check the real packaging script without compiling, signing or installing: both MSIs, policy-checked before it is signed. #>
$ErrorActionPreference = 'Stop'
$tokens = $null; $errors = $null
$script = Join-Path $PSScriptRoot 'package.ps1'
$ast = [Management.Automation.Language.Parser]::ParseFile($script, [ref]$tokens, [ref]$errors)
if ($errors.Count) { throw 'The packaging script does not parse.' }
# Tinta Texto ships two MSIs (per-machine, and the dual-purpose one for people without administrator
# rights); both go through the one build loop below, so both are policy-checked before they are signed.
if ($ast.Extent.Text -notmatch 'perMachine' -or $ast.Extent.Text -notmatch 'perUserOrMachine') {
  throw 'The packaging script must build the per-machine and the per-user MSI.'
}
$commands = @($ast.FindAll({ param($node) $node -is [Management.Automation.Language.CommandAst] }, $true))
$checks = @($commands | Where-Object {
  $_.InvocationOperator.ToString() -eq 'Ampersand' -and
    @($_.CommandElements | Where-Object { $_.Extent.Text -match 'check-install-policy.ps1' }).Count -gt 0
})
if ($checks.Count -ne 1) { throw 'Expected exactly one policy check in the packaging script.' }
$elements = $checks[0].CommandElements
$index = 0
while ($index -lt $elements.Count -and $elements[$index].Extent.Text -ne '-MsiPath') { $index++ }
if ($index + 1 -ge $elements.Count -or $elements[$index + 1].Extent.Text -ne '$out') {
  throw 'The policy check must inspect the MSI being packaged ($out).'
}
$signs = @($commands | Where-Object {
  $_.InvocationOperator.ToString() -eq 'Ampersand' -and
    @($_.CommandElements | Where-Object { $_.Extent.Text -match 'sign.ps1' }).Count -gt 0 -and
    $_.CommandElements[-1].Extent.Text -eq '$out'
})
if ($signs.Count -ne 1) { throw 'Expected the build loop to sign the MSI exactly once.' }
if ($checks[0].Extent.StartOffset -ge $signs[0].Extent.StartOffset) { throw 'The MSI must pass the policy check before it is signed.' }
Write-Output 'PASS both Tinta Texto MSIs are policy-checked before it is signed.'
