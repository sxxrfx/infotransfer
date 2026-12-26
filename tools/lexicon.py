"""Merge Misaki's two American dictionaries into one plain list.

usage: python lexicon.py us_gold.json us_silver.json lexicon.txt

Words with a second reading get extra lines: `record#v` is the verb, `use#n` the
noun and `read#p` the past.
"""
import json, sys

EXTRA = {
    "json": "ʤˈAsən", "gui": "ɡˈui", "wifi": "wˈIfˌI", "wi-fi": "wˈIfˌI", "github": "ɡˈɪthˌʌb", "linux": "lˈɪnəks",
    "kubernetes": "kˌubəɹnˈɛtiz", "repo": "ɹˈipO", "repos": "ɹˈipOz", "async": "ˈAsˌɪŋk", "nginx": "ˌɛnʤənˈɛks",
    "xcode": "ˈɛkskˌOd", "macos": "mˌækOˈɛs", "ios": "ˌIOˈɛs", "claude": "klˈɔd", "anthropic": "ænθɹˈɑpɪk",
    "openai": "ˌOpᵊnAˈI", "postgres": "pˈOstɡɹɛs", "regex": "ɹˈɛʤˌɛks", "config": "kˈɑnfɪɡ", "configs": "kˈɑnfɪɡz",
    "localhost": "lˈOkᵊlhˌOst", "sakura": "sˈɑkʊɹə", "kokoro": "kˈOkəɹO", "misaki": "mɪsˈɑki", "vs": "vˈɜɹsəs",
    "yaml": "jˈæmᵊl", "emoji": "ɪmˈOʤi", "javascript": "ʤˈɑvəskɹˌɪpt", "typescript": "tˈIpskɹˌɪpt",
}


def main(gold, silver, target):
    words = {}
    for name in (silver, gold):
        source = json.load(open(name, encoding="utf8"))
        for word, said in source.items():
            lower = word.lower()
            if lower != word and lower in source:
                continue
            if not isinstance(said, dict):
                said = {"DEFAULT": said}
            usual = said["DEFAULT"]
            if not usual:
                continue
            words[lower] = usual
            for tag, mark in (("NOUN", "n"), ("VERB", "v"), ("VBN", "p")):
                if said.get(tag) and said[tag] != usual:
                    words[f"{lower}#{mark}"] = said[tag]
    # "Used" is only different before "to", which the reader handles itself.
    for word in ("used#p", "close#n"):
        words.pop(word, None)
    words.update(EXTRA)
    with open(target, "w", encoding="utf8") as out:
        for word in sorted(words):
            out.write(word + " " + " ".join(words[word]) + "\n")


main(*sys.argv[1:])
