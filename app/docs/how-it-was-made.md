# How the first app was made, and what it taught

The kit was taken out of a real app: a picture library that sorts a folder with 20,000 images into posts, uploads
them, and shows them in a viewer and a calendar. This page is the way it went, with the wrong turns, so that you
don't take them again.

- [In which order to build an app](#in-which-order-to-build-an-app)
- [The way it went](#the-way-it-went)
- [Decisions, and why](#decisions-and-why)
- [Wrong turns](#wrong-turns)
- [How to work with the user](#how-to-work-with-the-user)

## In which order to build an app

Each step ends with something that can be seen or tested. Don't start the next one with a broken one behind you.

1. **Understand the work, not the screens.** What does the user do today, step by step? Which steps are annoying?
   How many things are there: 20, 200 or 20,000? Three or four short questions, not twenty.
2. **The new project**, built and opened once. Now the tools are known to work.
3. **The data**: structs, load, save, and what can be done with them, as functions without any drawing, with tests.
4. **One page with made-up data**, the most important one. Pictures. Show them to the user. This is the cheapest
   moment to change the direction.
5. **The other pages and bars**, still with made-up data. A script that visits all of them.
6. **The real work**: files, internet, long jobs. With errors, progress and stopping.
7. **What opens**: editor, viewer, menus.
8. **Movement of your own**, if any. Most of it is there already.
9. **The rest**: keys, Undo, empty pages, errors in plain words, small window, light mode, very many things.
10. **The real window**, speed, icon, handing over.

Small apps do steps 3 to 5 at once.

## The way it went

- **A web page looked right in pictures and felt wrong.** The first tries were made with a browser inside of a window. A
  page can't see the desktop behind it, so its glass can only bend its own background. It was dropped.
- **Several libraries were compared.** Windows' own glass (Acrylic, Mica) only blurs. Most others paint a gray gradient and call
  it glass. rust-glass really bends what is behind, in a shader, is fast, and has a mode without a window for tests.
- **A small test window came before the app**: one sheet, a few pictures, two bars, sliders for every number of the glass. The
  user moved the sliders until it was right. These values are `Tune::default()`.
- **The live desktop** worked at once with desktop duplication, but **dragging trembled**, and a strip of the old picture showed
  around the corners. Both went away only when the real window stopped moving: a see-through window over the whole
  desktop, in which the app floats (`glass.md`).
- **The logic came next**, without drawing and with tests: reading metadata, grouping, limits, uploading, the database.
- **Then the pages**, then uploading against a pretended server that also refused, lost answers and reached limits.
- **Then speed** with 20,000 images: only visible cards, small pictures on other threads, work moved out of the frame. 240
  frames a second.
- **Then the movements**, one after the other, each looked at in a film of eight pictures. The table in
  `animation.md` is the result.
- **Then what users ask for** when the rest works: a window that can be resized and remembers its place, messages of Windows,
  going on without a window, finding duplicates, a calendar.

## Decisions, and why

| Decision | Why |
|---|---|
| Immediate mode (everything drawn anew in each frame) | No second copy of the state that can be wrong. Undo, filter and sorting are just other data |
| Movement belongs to the thing, not to the event | Whatever changes the list, the cards find their way. No "animate delete" code |
| One sheet instead of panels | Each panel is an edge. With many edges the glass becomes a pattern, and content is boxed in |
| Tabs at the bottom, clear bars | Content passes below, that is where glass shows what it can do |
| Nearly no blur | With blur it was "just a gray window". Bending makes it liquid |
| Undo instead of questions | Questions are clicked away unread. Undo helps |
| Settings with sliders for the glass | Every desktop picture is different, and people like to play with it |
| One exe, data in one folder | Nothing to install, nothing left behind |
| Copies of small pictures | Large files are unpacked once, the next start shows them at once |
| Files of the user are only read | Trust. Nothing the app does can damage them |
| A window that hides in the tray while it works | People close windows. The work shouldn't stop |
| Dark by default | White text on dimmed glass can be read over nearly everything |

## Wrong turns

- **Too much blur**, because text was hard to read. Right: dim the sheet, give text a plate.
- **A glass box around each group.** It looked like a form. Right: headings and distance.
- **Bars of different kinds** on different pages. People noticed at once that one page "didn't look as good".
- **Large buttons with text in the selection bar.** They ran into the tabs in a small window. Right: icons with names.
- **A larger window with larger pictures.** Right: more pictures.
- **Everything flies.** On zooming, cards flew across the whole window through each other. Right: far ones fade.
- **Lists of things the app guessed** (names found in texts). It guessed wrong too often. Right: the user picks from what is there.
- **Comparing two pictures by showing only what differs.** People want to see everything of both, with the differences marked.
- **A message for every little thing.** Right: only what can't be seen otherwise, or can be undone.
- **Testing only with a few nice things.** Real data has very long titles, broken files and
  thousands of entries.
- **Trusting that it works because it compiles.** A ring with a line width of 0 compiles. Look at the pictures.

## How to work with the user

- Show a picture early, of the real app, not a drawing of it.
- Ask when the answer changes what you build. Decide small things yourself and say what you chose.
- Say what was tested, how, and what was not. "Compiles" is not "works".
- Made-up data for tests, never the files or accounts of the user.
- Long commands: say what runs and how long it takes. The first build is the only long one.
- Plain words. The user cares about the app, not about the frame graph.
- When they say it feels wrong, they are right, also if every number is fine. Ask where, film it, look.
