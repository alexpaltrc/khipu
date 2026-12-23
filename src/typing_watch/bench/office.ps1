# Word, Excel, PowerPoint or a message in Outlook, to nobody, with an empty document of their own. The bench asks through files:
# «.clear» empties it, «.quit» closes without saving. What the document says goes to $File.
param([string]$Kind, [string]$File)
$utf8 = New-Object System.Text.UTF8Encoding $false
$title = "KhipuBench $Kind"
switch ($Kind) {
    'word' {
        $app = New-Object -ComObject Word.Application
        $app.Visible = $true
        $document = $app.Documents.Add()
        $app.ActiveWindow.Caption = $title
        $read = { $document.Content.Text -replace "`r$", '' }
        $clear = { $document.Content.Text = '' }
        $quit = { $document.Close(0); $app.Quit() }
    }
    'outlook' {
        $app = New-Object -ComObject Outlook.Application
        $document = $app.CreateItem(0)
        $document.Subject = $title
        $document.Display()
        $body = $document.GetInspector.WordEditor
        $read = { $body.Content.Text -replace "`r$", '' }
        $clear = { $body.Content.Text = '' }
        $quit = { $document.Close(1); $app.Quit() }
    }
    'excel' {
        $app = New-Object -ComObject Excel.Application
        $app.Visible = $true
        $document = $app.Workbooks.Add()
        $app.Caption = $title
        $app.ActiveWindow.Caption = ''
        $cell = $app.ActiveSheet.Range('A1')
        # In a cell that is not being edited, a date becomes one.
        $read = { if ($cell.Value() -is [datetime]) { $cell.Value().ToString('dd\/MM\/yyyy') } else { [string]$cell.Value2 } }
        $clear = { $cell.ClearContents(); $cell.Select() }
        $quit = { $document.Close($false); $app.Quit() }
    }
    'powerpoint' {
        $app = New-Object -ComObject PowerPoint.Application
        $app.Visible = -1
        $document = $app.Presentations.Add()
        $app.Caption = $title
        # The body of a slide with a title. A text box of its own goes away when it is left empty,
        # and a range taken while it was empty never sees what comes later.
        $frame = $document.Slides.Add(1, 2).Shapes.Item(2).TextFrame
        $app.ActiveWindow.View.GotoSlide(1)
        $read = { $frame.TextRange.Text }
        $clear = { $frame.TextRange.Text = ''; $frame.TextRange.Select() }
        $quit = { $document.Saved = -1; $document.Close(); $app.Quit() }
    }
}
[IO.File]::WriteAllText($File, '', $utf8)
$last = ''
while (-not (Test-Path "$File.quit")) {
    # Office refuses calls while it is busy, a cell being edited for one: ask again.
    try {
        if (Test-Path "$File.clear") { [void](& $clear); Remove-Item "$File.clear" }
        $now = & $read
        if ($now -cne $last) { [IO.File]::WriteAllText($File, $now, $utf8); $last = $now }
    } catch { }
    Start-Sleep -Milliseconds 40
}
for ($i = 0; $i -lt 50; $i++) { try { [void](& $quit); break } catch { Start-Sleep -Milliseconds 100 } }
Remove-Item "$File.quit"
