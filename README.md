# Streaming Games

Word games for live streams, where viewers play by typing in your chat. It reads **Kick**, **Twitch** and **Chaturbate** chat at the same time. It's a standalone Windows 64-bit program written in Rust (egui), with no installation needed.

**Download:** the latest ZIP is under [Releases](https://github.com/JWdB9/streaming-games/releases/latest). Unzip it and run `StreamingGames.exe`, keeping the `lists` folder next to it.

## Games
- **Anagram:** find every word hidden in the scrambled letters. Longer words score more, and the full word scores double.
- **Word Guess:** guess the secret word. Each guess shows which letters are in the right place and which are in the word elsewhere.
- **Word Search:** spot the hidden words in a letter grid. The grid gets bigger, and the words run in more directions, as the levels go up.

Games run for 1 to 10 rounds, with a leaderboard showing points for this round and in total. Word lists cover English (all words, common words, CEFR A1/A2/B1 levels and a dirty list) and Spanish (common words and A1/A2/B1 levels by frequency).

## Chat rooms
Open **Controls** and fill in:
- **Kick:** your channel name. The chatroom ID is found by itself.
- **Twitch:** your channel name. It reads chat anonymously, with no login.
- **Chaturbate:** your Events API link. Make a token with the *Events API* permission at chaturbate.com/statsapi/authtoken/ and paste the link it shows. The link is kept only in `settings.json` on your PC.

## Build
```powershell
.\build.ps1     # raises the version, builds, copies StreamingGames.exe next to it
.\release.ps1   # makes release\StreamingGames-v<version>.zip
```

Word list sources and licences are in [CREDITS.txt](CREDITS.txt).
