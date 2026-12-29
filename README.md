<div align="center">

<img src="assets/khipu/app/Khipu-256.png" alt="" width="96" height="96">

# Khipu

**Text expansions for Windows: type a short trigger, get the whole text.**

![Windows](https://img.shields.io/badge/Windows-0078D4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-CE422B?logo=rust&logoColor=white)
![GPUI](https://img.shields.io/badge/GPUI-0.3-7B68EE)
![Version](https://img.shields.io/badge/version-0.0.13-blue)
![License](https://img.shields.io/badge/license-GPL--3.0-blue)
![Microsoft Store](https://img.shields.io/badge/Microsoft%20Store-or%20portable-0078D4)
![Free](https://img.shields.io/badge/free-forever-2EA043)
![Offline](https://img.shields.io/badge/no%20internet-required-6E7681)

**Free forever. No account, nothing sent anywhere.**

<a href="https://apps.microsoft.com/detail/9NXXV15RJ94T?mode=direct"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Get it from Microsoft" width="200"></a>

<sub>Signed by Microsoft · no administrator password · updates itself</sub>

**or**

### [⬇️ Download the portable ZIP](https://github.com/alexpaltrc/khipu/releases/download/v0.0.13/Khipu-Portable-0.0.13.zip)

<sub>5 MB · nothing gets installed · unzip and open `Khipu.exe`</sub>

<sub>The ZIP is not signed, so its first run shows *"Windows protected your PC"* → **More info** → **Run anyway**.</sub>

</div>

<table>
<tr>
<td width="50%"><img src="docs/screenshot-light.png" alt="Light theme"></td>
<td width="50%"><img src="docs/screenshot-dark.png" alt="Dark theme"></td>
</tr>
<tr>
<td align="center"><sub>☀️ Light</sub></td>
<td align="center"><sub>🌙 Dark</sub></td>
</tr>
</table>

---

## ✨ What it does

You type `;sig`, and your whole signature appears. You type `;today`, and today's date
appears. It works everywhere you type — email, chat, a document, the browser.

Setting them up takes no file and no syntax: you write the short thing, you write the long
thing, and it is ready. Install it from the Microsoft Store, or take the portable ZIP: unzip it
and open the one `.exe` inside. The two keep their data apart; Export and Import move your
expansions from one to the other.

> 💡 Nothing is hidden away, though. Your expansions are a plain, readable file
> (`.khipu/library/expansions.yml`), and you can still edit it by hand.

---

## 🎈 A few things it can do

|  |  |
|---|---|
| 🚀 | Press **Alt+Space** in any program, type a few letters, and the expansion you pick is written where your cursor was. |
| ✏️ | Create and edit expansions without ever opening a file. |
| 📁 | Keep them tidy in folders, and find any of them as you type. |
| ⌨️ | Work from the keyboard: new, search, the list, delete and save all have a shortcut. |
| ⏸️ | Pause for ten minutes when they are in the way — or until you say otherwise. |
| 🙈 | Stay off in the programs you choose, and never in a password field. |
| ↩️ | Come out as one step of the program's own Undo, with your clipboard handed back as it was. |
| 🎨 | Look like Windows 11: its own light and dark colours, your accent colour, contrast themes, and Windows' animation switch. |
| 📅 | Insert today's date in the format you like, without learning any syntax. |
| 📝 | Ask for the blanks before writing — a name, a choice from a list — in a small window of its own. |
| ⭐ | Star the ones you use most, and see them as cards, as a list, or one line each. |
| 🔔 | Live quietly in the tray, and start with Windows, unless you tell Windows not to. |
| 📤 | Export the folders you choose and send them to a colleague. |
| 🌍 | Speak English, Spanish, Filipino or Hindi. |
| 💾 | Keep a backup of every save, in case you change your mind. |

There is more than this in there. It is meant to be found by using it.

<details>
<summary>🤫 Can't wait? Open this for a hint.</summary>

<br>

There is a theme hidden in Khipu. It is not in Settings until you find it, and you find it
in **Tips**, with the arrow keys, the way an old game would ask for a cheat code.

<details>
<summary>🎤 Still nothing? Open this for the answer.</summary>

<br>

Open **Tips** and press <kbd>↑</kbd> <kbd>↑</kbd> <kbd>↓</kbd> <kbd>↓</kbd> <kbd>←</kbd>
<kbd>→</kbd> <kbd>←</kbd> <kbd>→</kbd>. Settings opens by itself on **I got chiiills**, in
Khipu's own violet, title bar included. Once found, it stays there for good.

</details>
</details>

---

## 🔒 Free, and yours

|  |  |
|---|---|
| 💚 | **Free forever.** No price, no trial, no paid version waiting further down the road. |
| 🔌 | **No internet.** There is no networking code in it at all: `Khipu.exe` does not even load the parts of Windows that open a connection, and every build is checked for it. |
| 🏠 | **Your text never leaves your computer.** No account, no sync, no telemetry, no analytics. What you type is read only to spot a trigger and is never saved or logged. Your expansions are a plain file on your own disk, and that is the only place they are. |

---

## 🧭 How it works

Up to 0.0.11, Khipu was a window for [espanso](https://espanso.org), which it shipped and
started for you. Since 0.0.12 it has an engine of its own, and the package holds a single
program, `Khipu.exe`:

- A keyboard hook recognizes a trigger on its last key, with your layout, accents and dead keys,
  and remembers no more than the few characters a trigger needs. A typo put right with Backspace
  still counts.
- Before anything is replaced, the window and the field are checked, and wherever Windows can read
  the text (UI Automation or the standard edit-box messages), the trigger itself. If something
  else is there, nothing is touched. Terminals and programs that draw their own text work too.
- What you type while an expansion goes in waits for it and lands after it, in order.
- Password fields, paused expansions, the programs you excluded and Khipu's own windows are
  skipped before anything is read.

The library file keeps the format espanso defined, so a 0.0.11 library opens as it was, and a
copy of it is kept aside the first time 0.0.12 starts. Thanks to
[Federico Terzi](https://federicoterzi.com) and espanso's contributors for the years Khipu ran
on top of their work. Khipu contains no espanso code.

---

## 🙏 Credits

- 🤖 **[Claude Code](https://claude.com/claude-code)**, which wrote this program.

> ⚠️ The author, **Alex Palacios**, has **no programming knowledge whatsoever**. Every line
> here was written by Claude Code, at his direction and against his testing: he decided what
> the app should do, used it every day, and said what was wrong until it was right. He cannot
> review this code, and does not claim to.
>
> That is worth stating plainly rather than leaving to be discovered. If you are considering
> running this, read it, or build it yourself from source — do not take its correctness on
> anyone's word here.

---

## 📦 Repository scope

This repository is the **source only**. It deliberately does not contain:

| Not here | Why |
|---|---|
| 🏗️ `Khipu.exe`, the distribution ZIP, the MSIX | Build outputs. The ZIP lives in [Releases](https://github.com/alexpaltrc/khipu/releases), the MSIX in the [Microsoft Store](https://apps.microsoft.com/detail/9NXXV15RJ94T); `packaging/build-msix.ps1` builds it. |
| 🔒 `.khipu/` | The user's real expansions and settings. |
| 🗑️ `target/` | Build cache; regenerates in a few minutes. |

> 🔏 The screenshots above are drawn by one of the tests, from invented expansions, never from a
> real library.

---

## 🔨 Building

Requires `rustup` on Windows; it installs the version of Rust in `rust-toolchain.toml` by itself.

```sh
cargo build --release
```

The binary lands at `target/release/Khipu.exe`, the name it ships under, with the C runtime
linked in. In the portable ZIP it stands alone at the top level, with the licence texts and
your data one level down in `Program Files`, so that unzipping leaves exactly one thing to
double-click. `install.rs` finds that subfolder — and still opens a folder from an older
release where the data sat beside the executable.

```sh
cargo test --workspace
cargo clippy --release --workspace --all-targets
```

Both are expected to be clean. `profile.release` uses `panic = "abort"`; the panic hook in
`crash.rs` still runs, and starts Khipu again — see the comment in `Cargo.toml` before
changing it.

---

## 🗺️ Finding your way around

**Every file in `src/` opens with a `//!` header** stating what that file decides, what
invariant it holds, and what does not belong in it. Read that header before editing the
file — it is the real documentation, and it is kept true.

| File | What it owns |
|---|---|
| `main.rs` | Startup order. |
| `shell.rs` | The loop: it collects what the threads of the engine leave, and opens and closes the windows. |
| `app/state.rs` | Everything that changes: every change and every write goes through `AppState`. |
| `yaml/` | The shape of `expansions.yml`, and the promise that anything the interface cannot display is preserved untouched. |
| `typing_watch.rs` · `crates/typing` | Spotting a trigger as you type, and replacing it only once everything is checked again. |
| `screens/` · `crates/kit` | The screens, and the controls they share. Nothing here ever touches the disk. |

---

## 📌 Status

In daily use by the author and his colleagues, and in the
[Microsoft Store](https://apps.microsoft.com/detail/9NXXV15RJ94T) since 0.0.6. The interface is
finished and approved; changes that make it uglier are not wanted. The Filipino and Hindi
translations have not been reviewed by a native speaker.

---

## 📄 License

Khipu was created by **Alex Palacios** and is licensed under the [GPL-3.0 license](LICENSE).

Use it, study it, change it, share it. If you pass on a changed version, it travels with its
source and the same licence, so whoever receives it keeps every freedom you had.
