# Textbooks and lessons

My Pocket Vocabulary learns from textbooks published by
[idy/lingo](https://github.com/idy/lingo) at
`https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json`. The app downloads them into
`$GIZLET_SHARED_DIR/library/lingo/` for offline use by all profiles on the device.
Custom catalogues and launchers without `GIZLET_SHARED_DIR` use `$GIZLET_SAVE_DIR/library/lingo/`.

## On the handheld

```
<library>/lingo/
  en/                          a language
    .pocket-dir.json
    cambridge/                 a series
      .pocket-dir.json
      super-minds/             a textbook
        .pocket-dir.json
        cover.jpg
        1/                     a book, the unit of download
          .pocket-dir.json
          u01/                 a unit
            .pocket-installed
            lesson.json
            ruler.mp3  ruler.example.mp3  ruler.jpg  …
```

The folders and their order come from the catalogue; the app shows them as
they are, skipping a level that holds a single folder. A folder whose
`.pocket-dir.json` lists `episodes` is a book; its units are the folders the
episodes name. A unit is in use once its `.pocket-installed` stamp is written, after
every file has been checked against the catalogue.

## .pocket-dir.json

```json
{"title": {"zh-Hans": "剑桥英语", "en": "Cambridge English"}, "order": 2, "color": "#2563EB"}
```

| Field | Rules |
| --- | --- |
| `title` | By interface language; `zh-Hans` at least |
| `order` | The place among its siblings, from 1 |
| `color` | `#RRGGBB`, the card's colour; a folder without one takes its parent's |
| `language` | On a language's folder: the language learned, such as `en` or `zh-Hans` |
| `id`, `edition`, `pack`, `episodes` | On a book: written by the app from the catalogue |

A textbook or book can supply `book_cover` with an HTTPS image URL, byte `size`, `sha256`, bibliographic `source` and optional `isbn`. The textbook card shows the representative edition. The book list shows the selected volume's jacket. The app downloads jackets on demand and caches them by digest in the library's `.book-covers/` folder for offline use. Covers retain their printed titles, colours and proportions. Older catalogues can supply a local `cover.jpg` tile.

## lesson.json

```json
{
  "schema_version": 1,
  "id": "cambridge-super-minds-1-2e/u01",
  "title": "At school",
  "target_language": "en",
  "prompt_language": "zh-Hans",
  "entries": [
    {
      "id": "en.ruler.measuring-tool",
      "headword": "ruler",
      "meaning": "尺子",
      "audio": "ruler.mp3",
      "image": "ruler.jpg",
      "example": {"text": "My ruler is blue.", "translation": "我的尺子是蓝色的。", "audio": "ruler.example.mp3"}
    }
  ]
}
```

| Field | Rules |
| --- | --- |
| `schema_version` | `1` |
| `id` | The book's ID and the unit's folder |
| `title` | The unit's title |
| `target_language`, `prompt_language` | Language tags of the words and of their meanings. A `zh` target is practised character by character |
| `entries[].id` | The sense's stable ID. What is learned is kept under it, so it survives a new edition of the book |
| `entries[].headword` | The word, phrase or character |
| `entries[].meaning` | Its meaning in the prompt language |
| `entries[].example` | Optional: `text`, its `translation` and its `audio` |
| `entries[].audio`, `entries[].image` | Optional file names in the unit's folder. MP3 or Ogg; JPEG or PNG |
| `entries[].phonics` | Optional object `{"syllables": [...], "tip": "..."}` overriding the automatic English phonics breakdown for irregular words |
| `entries[].pinyin` | Optional pinyin string shown above Chinese tianzige worksheets (falls back to a blanked meaning hint when absent) |
| `entries[].dictation` | Optional boolean (defaults to `true`) marking Chinese characters included by default on dictation worksheets; lessons with none fall back to all entries |

Entries with the same `id` as an earlier one are skipped. Practice asks the
entries whose headword has a letter (or, in Chinese, a Han character) to type.

## Progress

`history.jsonl` in the save folder keeps one record per spelled word and
round, by its sense ID: `s` is `spell`, `g` is `good` when it was spelt right
the first time and `again` otherwise, and `m` records the mode (`practice` or
`review`; 0.3 also wrote `mistakes`, which replays the same way). The app
replays `spell` records into a 5-box Leitner spaced-repetition schedule
(`1 / 2 / 4 / 7 / 15` days, at most one box a day). A miss sends a word back
to box 0, due the same day; a miss on the day the word was first spelled does
not count as a lapse. Each word has one level: mastered (box 4 or 5), mistake
(`lapses > 0` and `box < 2`, cleared after clean spelling on two separate
days), new (box 0 otherwise, including never spelled) or learning (the rest).
`seen.jsonl` lists the sense IDs shown in Learn. Both files are only ever
appended to.
