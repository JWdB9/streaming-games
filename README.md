# Streaming Games

Word games for live streams, where viewers play by typing in your chat. It's a standalone Windows 64-bit program written in Rust (egui), with no installation needed.

**Download:** the latest ZIP is under [Releases](https://github.com/JWdB9/streaming-games/releases/latest). Unzip it and run `StreamingGames.exe`, keeping the `lists` and `extension` folders next to it.

## Games
- **Anagram:** find every word hidden in the scrambled letters. Longer words score more, and the full word scores double.
- **Word Guess:** guess the secret word. Each guess shows which letters are in the right place and which are in the word elsewhere.
- **Word Search:** spot the hidden words in a letter grid. The grid gets bigger, and the words run in more directions, as the levels go up.

Games run for 1 to 10 rounds, with a leaderboard showing points for this round and in total. Word lists cover English (all words, common words, CEFR A1/A2/B1 levels and a dirty list) and Spanish (common words and A1/A2/B1 levels by frequency).

## Spin wheel
Pick **Spin Wheel** in the game list in the top bar, type your prizes (one per line) and press *Show wheel*. The wheel is a see-through window of its own, on top of everything, so you can show only the wheel and minimize the program; right-click the wheel to open the program again.
- Spin it with the big *SPIN* button under it (can be hidden), with **Ctrl+Alt+S** (works in every program), or by typing `!spin` in your own chat. Only the streamer's `!spin` counts.
- **Ctrl+Alt+W** shows or hides it. Both shortcuts can be changed.
- Three tabs keep three separate lists, each with its own name.
- It can also hold the names of viewers who type `!join`, take each winner off, and use a green background.

## Tip menu
Pick **Tip Menu** in the game list and type one line per tip, the amount first: `25 song request`. Three tabs keep three separate menus, and *Text size* makes the text smaller or larger. In OBS only the text shows, without a background.

## OBS
*Copy link* (in Controls, or below the wheel and the tip menu) gives a link for a Browser source, 600 × 600. It shows the game, the wheel or the tip menu, whichever you picked, without buttons or settings, also while the program is minimized. Untick *Background* to make the word games see-through; the wheel and the tip menu always are. *Left / Middle / Right* chooses the side of the picture the tip menu is on. Tick *Also other PCs* to use the link from another computer in the same network. The page is read-only and needs the key in the link.

## Chat rooms
Open **Controls** and fill in:
- **Kick:** your channel name. The chatroom ID is found by itself.
- **Twitch:** your channel name. It reads chat anonymously, with no login.
- **Chaturbate:** your Events API link. Make a token with the *Events API* permission at chaturbate.com/statsapi/authtoken/ and paste the link it shows. The link is kept only in `settings.json` on your PC.
- **Stripchat:** Stripchat has no public chat feed, so the chat is read from your own room page in Chrome by a small extension that comes with the program (folder `extension`), the same way ChatAll does it. It only reads; it never posts anything.
  1. Chrome → `chrome://extensions` → turn on *Developer mode* → *Load unpacked* → pick the `extension` folder (the *Extension folder* button opens it).
  2. Press *Copy key* in Controls, click the *Streaming Games Bridge* icon in Chrome, paste the key and press *Save*.
  3. Press *Connect* next to Stripchat, and keep your own room (`stripchat.com/<you>`) open in Chrome while logged in.

  The extension talks only to Streaming Games on your own PC (127.0.0.1, port 47822), and the program refuses anything without the key.

## Build
```powershell
.\build.ps1     # raises the version, builds, copies StreamingGames.exe next to it
.\release.ps1   # makes release\StreamingGames-v<version>.zip
```

Word list sources and licences are in [CREDITS.txt](CREDITS.txt).
