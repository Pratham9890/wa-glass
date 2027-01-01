# Layout: where things go, and why

- [The picture in one look](#the-picture-in-one-look)
- [Sizes](#sizes)
- [Which bar for what](#which-bar-for-what)
- [Which kind of page](#which-kind-of-page)
- [Opening something](#opening-something)
- [Text on glass](#text-on-glass)
- [Large and small windows](#large-and-small-windows)
- [Behavior people expect](#behavior-people-expect)
- [Plans for common apps](#plans-for-common-apps)
- [Do and don't](#do-and-dont)

## The picture in one look

```text
+----------------------------------------------------------------------+
| (views, sorting)                       (search)  (gear  -  []  x)    |  bars, 44 high, EDGE from the sheet
| (second row, only if needed)                                         |
|                                                                      |
|   content, directly on the one sheet of glass,                       |
|   sharp and flat, scrolls below all bars                             |
|                                                                      |
|                                                                      |
| (selection, progress)      ( tab  tab  tab )      (main action)      |
+----------------------------------------------------------------------+
```

- The **window is one sheet of glass**. There is no title bar, no side bar made of another color, no box around
  the content. Any empty spot moves the window.
- **Content** lies on the sheet: pictures, cards with a thin smoked plate, text.
- **Bars float** above it, are capsules of clear glass, and what scrolls below them bends. That is the effect
  people notice, so let content pass below the bars (`TOP` and `BOTTOM` insets) and never stop it above them.
- **Tabs at the bottom center** are the main places of the app. They are always there.
- **One main action** at the bottom right, blue (`small_button(.., true)`). Everything else is quiet.

## Sizes

All in points (1 point is 1.5 pixels on a screen set to 150 percent).

| What | Size |
|---|---|
| Window at first start, smallest | 1240 x 820, 900 x 600 |
| Corner of the sheet | 34 |
| From the sheet to a bar | 18 (`EDGE`) |
| Height of a bar, of the tabs | 44, 58 |
| Buttons in bars | 27 to 32 high |
| Space for one row of bars, for two, at the bottom | 78 (`TOP`), 124 (`TOP_TWO`), 112 (`BOTTOM`) |
| Side of the content | 28 |
| Gap between pictures, between text cards | 8, 12 |
| Corner of pictures, of text cards | 12, 16 to 18 |
| Menus | 236 to 264 wide |
| Bubble with choices or a form | 300 to 380 wide |
| Editor or details (`Unfold`) | 520 to 560 wide. As high as its content: 220 for a field and a row of buttons, 340 with a text of ten lines, 480 with a list. Look at the picture, empty glass at the bottom means too high |
| Panel beside a viewer | 356 wide |
| Column of settings or reading text | at most 620 wide, centered |
| Smallest target for a click | 26 x 26 |

Text: heading 24, section title 16 to 17 semibold, card title 14.5 to 15 semibold, body 13 to 14, small 12.
Nothing below 11.5. Two weights are enough: regular and semibold.

## Which bar for what

| Content | Place | How |
|---|---|---|
| Main places of the app, 2 to 5 | bottom center | `shell.tabs`, icon and one word |
| Views, sorting, filter of one page | top left | `shell.views`, 2 to 4 words |
| Search | top right | `shell.search(ctx, "find", Place::TopRight, ..)` |
| Main action of the page | bottom right | `shell.bar(ctx, "new", Place::BottomRight, ..)` with a strong `small_button` |
| What can be done with the selection | bottom left | `shell.bar` with `on = !selected.is_empty()`: a count, then icon buttons, a cross at the end |
| Progress of work | bottom left | the same place, as it is never there together with a selection, or bottom right |
| Player, timer controls | bottom center, above the tabs | `Place::BottomCenter` |
| A second row of filters | below the first | `Place::LeftBelow` and `TOP_TWO` |

Bars that belong to a page get `on = self.tab == 0`, and come and go with it. Keep the same kind of thing in
the same place on all pages. If a bar at the bottom does not fit beside the tabs, the kit moves it up by itself.

## Which kind of page

- **Pictures**: `CardStyle::pictures(110.0, 1.44)`. Many small ones, 8 to 12 in a row. No text on them, the
  details are in the viewer.
- **Things with a title and a text**: `CardStyle::tiles(240.0, 150.0)`.
- **Things with a state or many columns**: `CardStyle::list(56.0)`. Title and one quiet line below. The
  state is at the left (check) or at the right.
- **Steps or states next to each other**: kanban, see the recipe.
- **Something with a date**: sections named by `day.words()` ("Today", "Yesterday"), a week in every row, or a
  month to click. See the recipe "Days".
- **One thing fills the page** (timer, player, chart): `region(ctx, "page", shell.inside(), ..)`, centered,
  a lot of empty space.
- **Settings of the app**: not a page. They go into `fn settings`, in the window behind the gear.

An empty page says in one line what goes there and how: "Drop a folder here" and one button. In the middle, no
picture needed: `region(ctx, "empty", shell.inside(), |ui| empty(ui, "No notes yet", "Make one with New note"))`.

## Opening something

| What | With | Why |
|---|---|---|
| Details, an editor, a form | `Unfold` | grows out of the card that was clicked, flows back |
| A picture | `Viewer` | the picture itself flies to its large place |
| 2 to 8 actions for one thing | `popup` with `MenuItem` on a right click | the same actions are in the editor too |
| A choice with fields | `popup` on a button | grows out of the button |
| A question that can't be undone | `alert` | rare, see Undo |

Everything opens from where the user clicked, closes with Escape and with a click beside it. Never two of
these on top of each other. Never open a second window.

## Text on glass

The desktop below can be white, black or a photo. So:

- Colors for text come from `ui.surface.text_color()` and `secondary_color()`. They fit the glass they are on.
- Text in the content gets a plate (`state.plate`, `section`) if it is more than a heading. Text directly on
  the sheet is for headings and single lines of 14 or larger.
- Never red or colored text. A colored dot, icon or fill beside white text says the same and can be read. White
  text on `look::WARN` for errors.
- Never lower the opacity of text below about 0.6.
- An app that is mostly for reading can start with a darker sheet: `shell.tune.dim = 0.55` in `new`, when
  `shell.settings.get("glass").is_none()`.

## Large and small windows

- A larger window shows **more** things, not larger ones. `Cards` does that.
- Test 900 x 600 too. What has no room there: text of buttons becomes an icon with a name (`quiet`), the
  search gets narrower, a panel scrolls.
- Places are always made from `shell.body`, `shell.inside()` or `ui.max_rect`, never from fixed numbers.
- Text that comes from the user is cut with dots (`text_line`, `text_block`), never allowed to run over.

## Behavior people expect

- **Undo instead of a question**: do it at once, `shell.say_undo("Deleted")`, keep the old data, bring it back
  when `shell.undone()`. Only what is hard to bring back (leaving a group, deleting a whole chat, reporting,
  blocking) asks first, and its button has to be held: `sure.rs`.
- **Everything is saved by itself.** There is no Save button, except in a form that sends something.
- **It comes back as it was**: tab, view, sorting in `shell.settings`. Window place and glass are done.
- **Keys**: Escape closes, Delete deletes the selection (with Undo), Ctrl+A, Ctrl+F, Ctrl+N, arrows in a viewer.
- **A right click** on a card has a menu.
- **Files can be dropped** on the window (`dropped`), if the app has to do with files.
- **Words**: short, plain, the same word for the same thing everywhere. "Delete", not "Remove item". Errors
  say what to do: "The folder is gone. Choose another one".
- **Numbers that count** (selected, uploaded) are where the eye already is: in the button ("Upload 12").

## Plans for common apps

**Notes**: tabs Board and List. Search top right. New bottom right. A card opens an `Unfold` with title and
text. Right click: open, color, delete. (This is the starter.)

**Pictures**: tabs All and Favorites. Sorting top left. Selection bottom left with heart, compare, export.
`Viewer` with a panel. Drop a folder. (This is the gallery.)

**Tasks**: tabs Today, All, Done. `CardStyle::list(52.0).reorder()` with sections. A round check at the left that
bounces, the done ones move to their section by themselves, because the list is another one now. A bar with a
`TextEdit::bare` at the bottom right to add one with Enter.

**Timer or focus**: one page, no tabs. A ring in the middle with the time, `Place::BottomCenter` with start and
pause, chips for the lengths. `request_repaint_after`, taskbar progress, a Windows message at the end.

**Music**: tabs Songs, Albums, Playing. List with a cover at the left. The player is a bar at `BottomCenter` with
cover, title, play, next, and a thin `ProgressBar`. A click on it opens an `Unfold` with a large cover.

**Money or habits**: tabs Month and Entries. The month is `region` with a chart, a large number and `Gauge`s.
Entries are a list with sections for days (`day.words()`). Habits: a week in every row and a month to click, both are in
the recipe "Days". New entry is a `popup` from the button at the bottom right.

**Tool that does one thing** (converter, uploader, renamer): one page. The files are cards. Choices in a `popup`
on the main button or `views` on top. The main button says what it will do ("Convert 12"). Progress in its place.

## Do and don't

| Do | Don't |
|---|---|
| Content straight on the sheet | A panel around the content, a panel around a list |
| Two or three bars | A bar on every side, bars that touch each other |
| One blue button | Several blue buttons, colored bars |
| Many small pictures | Three huge ones |
| Quiet plates | Cards made of glass, borders everywhere |
| Icons with a word, or with a name on hover | Icons nobody understands |
| Things that move out of the way | Things that disappear and appear elsewhere |
| Same margins everywhere: 18 and 28 | A new number for every thing |
