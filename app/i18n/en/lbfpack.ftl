app-title = LBF Pack
open = Open…
new = New archive…
extract-here = Extract here
extract-to = Extract to…
test = Test
format = Format:
create = Create…
cancel = Cancel
password-cue = Password (if any)
password-not = Only for zip and 7z
show-password = Show
empty-title = Drop an archive to open it, or files to pack them.
empty-hint = Opens zip, 7z, tar, gz, xz, zst, cab and lzh. Creates zip, 7z and tar.gz / tar.xz / tar.zst (zip and 7z with AES-256 password).
new-title = New archive — drop more files to add them
create-hint = Choose a format, optionally a password (zip, 7z), then Create.
reading = Reading…
contents = { $n ->
    [one] 1 file
   *[other] { $count } files
}
col-name = Name
col-size = Size
col-packed = Packed
col-to-add = Items to pack
col-folder = Folder
filter-archives = Archives
filter-all = All files
folder = folder
extracting = Extracting…
testing = Testing…
creating = Creating…
extracted = { $n ->
    [one] Extracted 1 file to “{ $folder }”
   *[other] Extracted { $count } files to “{ $folder }”
}
kept = what was there already was kept
left-out = { $n ->
    [one] 1 link or unsafe path was left out
   *[other] { $count } links or unsafe paths were left out
}
links-out = { $n ->
    [one] 1 link was left out
   *[other] { $count } links were left out
}
tested = { $n ->
    [one] OK — the file is intact.
   *[other] OK — all { $count } files are intact.
}
created = Created { $file } ({ $size })
need-password = This archive is protected: type the password and press Enter.
wrong-password = The password is not correct.
cancelled = Cancelled.
failed = Failed: { $detail }
damaged = The archive is damaged: { $detail }
unsupported = Not supported: { $detail }
save-as = Save archive as
open-folder = Open folder
open-verb = Open with LBF Pack
extract-verb = Extract here (LBF Pack)
compress-verb = Compress with LBF Pack…
integrate = Add “Extract here”, “Open with LBF Pack” and “Compress with LBF Pack” to Explorer
