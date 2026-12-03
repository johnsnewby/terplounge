#!/usr/bin/env python3
"""
Import resource bundles from resources/Corrected/assets into the repo assets/
directory so the server can serve them for practice.

The raw source set (resources/Corrected/assets) was prepared with docx->txt
conversions and slugs, but its metadata.json files have two problems:

  * `translations` is written as an array of objects ([{ "de": "de.txt" }]),
    which does not deserialize into the server's HashMap<String,String>
    (metadata.rs) and does not give the client's Object.keys() the language
    codes it needs. We rewrite it as a plain object ({ "de": "de.txt" }).
  * Some `audio` / `transcript` references point at files that don't exist or
    have spaces in the name (which breaks the unencoded client URLs). We copy
    the real files and, where needed, rename spaces to underscores.

Only resources that actually have an audio/video file AND a transcript are
imported. Duplicate sample resources (1, 2) and bundles with no media
(Interpreting_vs_Translating_Burmese, Lavinia_online_child_protection) are
excluded.
"""

import json
import os
import shutil
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(REPO, "resources", "Corrected", "assets")
DST = os.path.join(REPO, "assets")

# slug -> dict of what to copy in (dest_name -> src_name) and the metadata.
# Metadata is written fresh (not copied) so translations become a plain object
# and every referenced file is guaranteed present.
RESOURCES = {
    "George_W._Bush_first_inaugural_address,_January_20,_2001": {
        "files": {
            "George_W._Bush_first_inaugural_address,_January_20,_2001.ogg.mp3":
                "George_W._Bush_first_inaugural_address,_January_20,_2001.ogg.mp3",
            "President_George_W._Bush_s_Inaugural_Address_EN.txt":
                "President_George_W._Bush_s_Inaugural_Address_EN.txt",
            "President_George_W._Bush_s_Inaugural_Address_DE.txt":
                "President_George_W._Bush_s_Inaugural_Address_DE.txt",
            "President_George_W._Bush_s_Inaugural_Address_ES.txt":
                "President_George_W._Bush_s_Inaugural_Address_ES.txt",
            "President_George_W._Bush_s_Inaugural_Address_FR.txt":
                "President_George_W._Bush_s_Inaugural_Address_FR.txt",
            "President_George_W._Bush_s_Inaugural_Address_IT.txt":
                "President_George_W._Bush_s_Inaugural_Address_IT.txt",
        },
        "metadata": {
            "name": "President George W. Bush's Inaugural Address",
            "url": "https://commons.wikimedia.org/wiki/File:George_W._Bush_first_inaugural_address,_January_20,_2001.ogg",
            "license": "US Govt",
            "audio": "George_W._Bush_first_inaugural_address,_January_20,_2001.ogg.mp3",
            "native": "en",
            "transcript": "President_George_W._Bush_s_Inaugural_Address_EN.txt",
            "translations": {
                "de": "President_George_W._Bush_s_Inaugural_Address_DE.txt",
                "es": "President_George_W._Bush_s_Inaugural_Address_ES.txt",
                "fr": "President_George_W._Bush_s_Inaugural_Address_FR.txt",
                "it": "President_George_W._Bush_s_Inaugural_Address_IT.txt",
            },
        },
    },
    "Isabel_II_es": {
        "files": {
            "Isabel_II_es.mp4": "Isabel_II_es.mp4",
            "Isabel_II_es_final.txt": "Isabel_II_es_final.txt",
            "Isabel_II_en.txt": "Isabel_II_en.txt",
        },
        "metadata": {
            "name": "Isabel II",
            "url": "https://speech-repository.webcloud.ec.europa.eu/speech/isabel-ii",
            "license": "EU Speech Repository",
            "audio": "Isabel_II_es.mp4",
            "native": "es",
            "transcript": "Isabel_II_es_final.txt",
            "translations": {"en": "Isabel_II_en.txt"},
        },
    },
    "John_F_Kennedy_Berlin_1963": {
        "files": {
            "One_Day_in_Berlin_John_F._Kennedy_1963.webm":
                "One_Day_in_Berlin_John_F._Kennedy_1963.webm",
            "en.txt": "en.txt",
            "de.txt": "de.txt",
            "fr.txt": "fr.txt",
            "es.txt": "es.txt",
        },
        "metadata": {
            "name": "One Day in Berlin_John F. Kennedy 1963",
            "url": "https://commons.wikimedia.org/wiki/File:%22One_Day_in_Berlin%22_-_Visit_of_John_F._Kennedy,_president_of_the_United_States_in_Berlin,_1963.webm",
            "license": "US Govt",
            "audio": "One_Day_in_Berlin_John_F._Kennedy_1963.webm",
            "native": "en",
            "transcript": "en.txt",
            "translations": {"de": "de.txt", "fr": "fr.txt", "es": "es.txt"},
        },
    },
    "King_George_VI_s_VE_Day": {
        "files": {
            "King_George_VI_s_VE_Day_speech.ogg": "King_George_VI_s_VE_Day_speech.ogg",
            "en.txt": "en.txt",
            "de.txt": "de.txt",
            "it.txt": "it.txt",
            "es.txt": "es.txt",
        },
        "metadata": {
            "name": "King_George_VI's_VE_Day_speech",
            "url": "https://commons.wikimedia.org/wiki/File:King_George_VI%27s_VE_Day_speech.ogg",
            "license": "US Govt",
            "audio": "King_George_VI_s_VE_Day_speech.ogg",
            "native": "en",
            "transcript": "en.txt",
            "translations": {"de": "de.txt", "it": "it.txt", "es": "es.txt"},
        },
    },
    "Lavinia_France_s_new_prime_minister": {
        "files": {
            # audio is a German video -> rename spaces to underscores
            "AI-Gabriel_Attal_France_s_new_Prime_Minister_DE.mp4":
                "AI-Gabriel Attal France_s new Prime Minister_DE.mp4",
            "AI_Gabriel_Attal_France_s_new_Prime_Minister_DE.txt":
                "AI - Gabriel Attal, France_s new Prime Minister_DE.txt",
            "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_EN.txt":
                "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_EN.txt",
            "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_FR.txt":
                "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_FR.txt",
            "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_IT.txt":
                "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_IT.txt",
        },
        "metadata": {
            "name": "AI - Gabriel Attal, France's new Prime Minister",
            "url": "-",
            "license": "IPG member",
            "audio": "AI-Gabriel_Attal_France_s_new_Prime_Minister_DE.mp4",
            "native": "de",
            "transcript": "AI_Gabriel_Attal_France_s_new_Prime_Minister_DE.txt",
            "translations": {
                "en": "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_EN.txt",
                "fr": "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_FR.txt",
                "it": "AI_-_Gabriel_Attal,_France_s_new_Prime_Minister_IT.txt",
            },
        },
    },
    "Lavinia_ImportanceOfLearningAnewLanguage": {
        "files": {
            "IT_-_AI_-_the_importance_of_learning_a_new_language.mp4":
                "IT_-_AI_-_the_importance_of_learning_a_new_language.mp4",
            "it.txt": "it.txt",
            "fr.txt": "fr.txt",
        },
        "metadata": {
            "name": "the importance of learning a new language_AI",
            "url": "-",
            "license": "AI created",
            "audio": "IT_-_AI_-_the_importance_of_learning_a_new_language.mp4",
            "native": "it",
            "transcript": "it.txt",
            "translations": {"fr": "fr.txt"},
        },
    },
    "Lavinia_future_care_innovations": {
        "files": {
            # audio is a German video -> rename spaces to underscores
            "AI-Future_car_innovations_DE.mp4": "AI-Future car innovations_DE.mp4",
            "AI-Future_car_innovations_DE.txt": "AI-Future car innovations_DE.txt",
            "AI_-_Future_car_innovations_EN.txt": "AI_-_Future_car_innovations_EN.txt",
            "AI_-_Future_car_innovations_FR.txt": "AI_-_Future_car_innovations_FR.txt",
            "AI_-_Future_car_innovations_IT.txt": "AI_-_Future_car_innovations_IT.txt",
        },
        "metadata": {
            "name": "AI - Future car innovations",
            "url": "-",
            "license": "Creative Commons",
            "audio": "AI-Future_car_innovations_DE.mp4",
            "native": "de",
            "transcript": "AI-Future_car_innovations_DE.txt",
            "translations": {
                "en": "AI_-_Future_car_innovations_EN.txt",
                "fr": "AI_-_Future_car_innovations_FR.txt",
                "it": "AI_-_Future_car_innovations_IT.txt",
            },
        },
    },
    "Nixon_resignation": {
        "files": {
            "Nixon_resignation_audio_with_buzz_removed.ogg":
                "Nixon_resignation_audio_with_buzz_removed.ogg",
            "en.txt": "en.txt",
            "de.txt": "de.txt",
            "fr.txt": "fr.txt",
            "es.txt": "es.txt",
            "it.txt": "it.txt",
        },
        "metadata": {
            "name": "Nixon resignation",
            "url": "-",
            "license": "US Govt",
            "audio": "Nixon_resignation_audio_with_buzz_removed.ogg",
            "native": "en",
            "transcript": "en.txt",
            "translations": {"de": "de.txt", "fr": "fr.txt", "es": "es.txt", "it": "it.txt"},
        },
    },
    "Nixon_State_of_the_Union": {
        "files": {
            "President_Nixon_s_1974_State_of_the_Union.webm":
                "President_Nixon_s_1974_State_of_the_Union.webm",
            "en.txt": "en.txt",
            "de.txt": "de.txt",
            "es.txt": "es.txt",
        },
        "metadata": {
            "name": "President Nixon's 1974 State of the Union",
            "url": "https://commons.wikimedia.org/wiki/File:President_Nixon%27s_1974_State_of_the_Union.webm",
            "license": "US Govt",
            "audio": "President_Nixon_s_1974_State_of_the_Union.webm",
            "native": "en",
            "transcript": "en.txt",
            "translations": {"de": "de.txt", "es": "es.txt"},
        },
    },
    "Winter_sports_FR": {
        "files": {
            "French_Speech_-_Quel_avenir_pour_les_sports_d_hiver_-_14_min.mp4":
                "French_Speech_-_Quel_avenir_pour_les_sports_d_hiver_-_14_min.mp4",
            "fr.txt": "fr.txt",
            "de.txt": "de.txt",
            "en.txt": "en.txt",
            "es.txt": "es.txt",
        },
        "metadata": {
            "name": "What Future for Winter Sports",
            "url": "none",
            "license": "IPG member",
            "audio": "French_Speech_-_Quel_avenir_pour_les_sports_d_hiver_-_14_min.mp4",
            "native": "fr",
            "transcript": "fr.txt",
            "translations": {"de": "de.txt", "en": "en.txt", "es": "es.txt"},
        },
    },
}


def main() -> int:
    if not os.path.isdir(SRC):
        print(f"source not found: {SRC}", file=sys.stderr)
        return 1

    total = 0
    for slug, cfg in RESOURCES.items():
        src_dir = os.path.join(SRC, slug)
        dst_dir = os.path.join(DST, slug)
        os.makedirs(dst_dir, exist_ok=True)
        for dest_name, src_name in cfg["files"].items():
            src_file = os.path.join(src_dir, src_name)
            if not os.path.isfile(src_file):
                print(f"MISSING {src_file}", file=sys.stderr)
                return 1
            dst_file = os.path.join(dst_dir, dest_name)
            shutil.copyfile(src_file, dst_file)
            total += os.path.getsize(dst_file)
            print(f"  {slug}/{dest_name} ({os.path.getsize(dst_file)} B)")
        # write normalized metadata
        with open(os.path.join(dst_dir, "metadata.json"), "w") as f:
            json.dump(cfg["metadata"], f, indent=2, ensure_ascii=False)
            f.write("\n")
        print(f"  {slug}/metadata.json (rewritten, translations as object)")

    # assets.json: the list of resource directories the client iterates
    order = sorted(RESOURCES.keys())
    with open(os.path.join(DST, "assets.json"), "w") as f:
        json.dump(order, f, indent=2)
        f.write("\n")
    print(f"assets/assets.json ({len(order)} resources)")
    print(f"total copied: {total / 1024 / 1024:.1f} MiB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
