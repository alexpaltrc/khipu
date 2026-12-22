# The two text boxes of .NET programs. F8 empties them; their text goes to a file as it changes.
param([string]$Kind, [string]$File)
$utf8 = New-Object System.Text.UTF8Encoding $false
$title = "KhipuBench $Kind"
[IO.File]::WriteAllText($File, '', $utf8)
if ($Kind -eq 'wpf') {
    Add-Type -AssemblyName PresentationFramework
    $window = New-Object Windows.Window -Property @{ Title = $title; Width = 420; Height = 180; Left = 60; Top = 60; Topmost = $true }
    $box = New-Object Windows.Controls.TextBox -Property @{ AcceptsReturn = $true }
    $box.Add_TextChanged({ [IO.File]::WriteAllText($File, $box.Text, $utf8) })
    $window.Add_PreviewKeyDown({ if ($_.Key -eq 'F8') { $box.Clear() } })
    $window.Add_Activated({ [void]$box.Focus() })
    $window.Content = $box
    [void]$window.ShowDialog()
} else {
    Add-Type -AssemblyName System.Windows.Forms
    $form = New-Object Windows.Forms.Form -Property @{ Text = $title; Width = 420; Height = 180; TopMost = $true; KeyPreview = $true }
    $box = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill' }
    $box.Add_TextChanged({ [IO.File]::WriteAllText($File, $box.Text, $utf8) })
    $form.Add_KeyDown({ if ($_.KeyCode -eq 'F8') { $box.Clear() } })
    $form.Controls.Add($box)
    [void]$form.ShowDialog()
}
