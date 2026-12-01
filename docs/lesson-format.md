# Lesson format

A lesson is one textbook unit: a folder holding `lesson.json` and the
pictures and recordings it names. My Pocket Vocabulary reads every lesson
below its library folder, up to six folders deep: the units it ships with in
`assets/library`, and those on the TF2 card wherever it is mounted. A lesson
on the card with the same `id` as a built-in one is skipped.

```
lessons/cn-pep-english-3a-2012/u04/
  lesson.json
  audio/duck.mp3
  audio/duck-sentence.mp3
  images/duck.jpg
books/cn-pep-english-3a-2012.json
```

## lesson.json

```json
{
  "schema_version": 1,
  "id": "cn-pep-english-3a-2012/u04",
  "book_id": "cn-pep-english-3a-2012",
  "title": "We love animals",
  "target_language": "en",
  "prompt_language": "zh-Hans",
  "entries": [
    {
      "id": "en.duck.animal",
      "headword": "duck",
      "meaning": "鸭子",
      "example": {"text": "The duck is in the pond.", "translation": "鸭子在池塘里。", "audio": "audio/duck-sentence.mp3"},
      "audio": "audio/duck.mp3",
      "image": "images/duck.jpg"
    }
  ]
}
```

| Field | Rules |
| --- | --- |
| `schema_version` | `1` |
| `id` | The lesson's stable ID. A last part of `u4`, `u04` or `unit4` is shown as `Unit 4` |
| `book_id` | The book: its title is read from `books/<book_id>.json` in a folder above the lesson, when there is one |
| `title` | The unit's title |
| `target_language`, `prompt_language` | Language tags of the words and of their meanings |
| `entries[].id` | The sense's stable ID. Progress is kept under it, so keep it when fixing a picture or a recording |
| `entries[].headword` | The word or phrase |
| `entries[].meaning` | Its meaning in the prompt language |
| `entries[].example` | Optional: `text`, its `translation` and its `audio` |
| `entries[].audio`, `entries[].image` | Optional paths inside the lesson folder, `/`-separated, never leaving it. MP3 or Ogg; JPEG or PNG |

Questions use what a word has: a picture for picking it by picture, a
recording for listening, an example containing the word for filling the
gap, and 2 to 14 letters for spelling.

## books/<book_id>.json

```json
{"id": "cn-pep-english-3a-2012", "title": "人教版 PEP 英语 三年级上册"}
```

Other fields are ignored.
