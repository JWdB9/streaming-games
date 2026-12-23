Streaming Games
===============

Word games for live streams: viewers play by typing in your chat.
Reads Kick, Twitch, Chaturbate and Stripchat chat at the same time. Windows 64-bit, no installation.

Games
  Anagram      Find every word hidden in the scrambled letters.
  Word Guess   Guess the secret word; each guess shows which letters are right.
  Word Search  Spot the hidden words in a letter grid.

Start
  1. Unzip the folder anywhere and run StreamingGames.exe (keep the lists and extension folders next to it).
     Windows may say "Windows protected your PC": click More info, then Run anyway.
     The first time, it asks if you want a shortcut on your desktop.
  2. Click Controls (top right) and fill in your chat rooms:
       Kick        your channel name (the chatroom ID is found by itself)
       Twitch      your channel name
       Chaturbate  your Events API link: make a token with the "Events API" permission
                   at chaturbate.com/statsapi/authtoken/ and paste the link it shows
       Stripchat   read from your own room page in Chrome by the small extension in
                   the extension folder (it only reads, it never posts):
                   a. Chrome -> chrome://extensions -> turn on Developer mode ->
                      Load unpacked -> pick the extension folder
                   b. Copy key (in Controls) -> click the Streaming Games Bridge icon
                      in Chrome -> paste the key -> Save
                   c. keep your own room (stripchat.com/<you>) open in Chrome, logged in
     Click Connect. The K / T / C / S dots top right take the site's colour (green,
     purple, orange, red) when a chat is being read.
  3. Pick the game, the word list and the number of rounds, then press START.

Tips
  - Tick Play locally in Controls to play yourself, also without a stream.
  - Spin wheel: pick it in the game list, type your prizes, one per line, and Show wheel.
    Click SPIN under the wheel, or press Ctrl+Alt+S in any program; Ctrl+Alt+W shows or hides it, and !spin in
    chat works for the streamer only. Right-click the wheel to open the program again.
  - Tip menu: pick it in the game list and type one line per tip, such as 25 song request.
    Three tabs keep three menus. OBS shows only the text.
  - OBS: Copy link (in Controls, or below the wheel), then paste it in a Browser source of
    600 x 600. It shows the game, the wheel or the tip menu, whichever you picked (Also other PCs: for
    OBS on another computer in your network).
  - Untick Chat to hide the chat column and give the game more room.
  - Click ? (top right) for help: how to set up each chat room.
  - Settings are saved in settings.json next to the program.

Word list sources and licences: see CREDITS.txt.
