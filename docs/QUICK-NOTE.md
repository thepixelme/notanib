# Quick Note

⌃⇧Space, in any program (Ctrl+Shift+Space on Windows), brings a small card for what can't wait. notanib's window needn't be open.

- ⌘↩ or *Save* saves it. With *Return* chosen in **Settings, Editing**, Return saves it and ⌘↩ starts a new line. ⇧↩ always starts one. A Return that ends a word of an input method never saves.
- Esc puts it away, and so does going on with something else.
- What was written on one that was put away is still there the next time, even after quitting.
- It becomes a note at the top of the Timeline, named after its first words.
- If it can't be saved, it stays with the words on it and says why. It also stays, instead of closing, while its words can't be kept for the next time. Quitting stops for it too.
- The two arrows at its top right save it and open it in notanib, to go on there.

## Its template

Each Quick Note starts with the template chosen in **Settings, Templates**, under *Default template for Quick Note*. That is *Blank* until another is chosen. If that template is deleted, it is Blank again.

The name in the top line says what this one starts from. Pressing it, or ⇧⌘N, chooses another for this note alone, and Settings stay as they are.

- Before anything is written, the new template takes the place of the old one.
- What was written always stays. The new template goes after it, without its title. Changing again only replaces what the template put there and nobody changed.
- ⌘Z takes a choice back.

A template that nothing was added to is not saved, and isn't kept for the next time.

## The nib in the menu bar

Closing the window leaves notanib ready: it is gone from the Dock, and the nib in the menu bar says it is still there. Its menu has *Quick Note*, *Open notanib*, *Settings* and *Quit notanib*. ⌘Q quits, as before. ⌘W only closes the window.

If the nib can't be put there, closing the window ends the app. notanib never runs where nobody can see it.

At rest it does nothing at all: the system calls it when the shortcut or the menu is pressed.

## Beside the clock, on Windows

There the nib is beside the clock, or behind the small arrow there: Windows decides, and the owner of the computer can drag it out. A press opens notanib. A right-click has *Quick Note*, *Open notanib*, *Settings* and *Exit*. The first time the window is closed a Windows notice says that notanib is still there, once, and can turn it off.

*Keep Quick Note ready*, in **Settings, General**, is on to begin with (the owner, 2026-12-30). With it off, closing the window ends notanib. *Exit* and Ctrl+Q always end it, once everything is saved. If the nib can't be put there, closing the window ends it too.

*Open when Windows starts*, beside it, starts notanib with its window, as on a Mac. It is Windows' own list of programs, so it can be switched off in Windows' settings as well, and notanib then says so.

`ready/windows.rs` and `at_login.rs` ask Windows themselves, without a new library.

## The shortcut

It can be changed in **Settings, Shortcuts**, under *Quick Note*. If another program has the same keys and won't share them, notanib says so.

Checked on 2026-12-29 against the system shortcuts of macOS 27, the keys of its text fields, and Zed and VS Code 1.151. A shortcut that works everywhere takes its keys from every other program, so it has to be one that hardly any uses.

| Keys | Why not |
| --- | --- |
| ⌃⇧N, in the first drawing | Selects down in every Mac text field, notanib's too. A new window in Windows and Linux programs |
| ⌃⌥ with anything | What VoiceOver is worked with |
| ⌃⌘N, ⌥⌘N | Finder's new folder with the selection, and its smart folder. ⌥⌘N is our numbered list |
| ⌃Space, ⌃⌥Space | Change the keyboard's language |
| ⌥Space | Writes a space that doesn't break, and other quick panels use it |

⌃⇧Space is free on a Mac. Zed uses it on a Mac for a list of words to finish with.

## Not yet

Linux: there a Quick Note opens from inside the app only, and the app ends with its window. Opening notanib when the computer starts isn't built either.
