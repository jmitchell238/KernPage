# Bundled open fonts

Besides Noto Sans (see `noto-sans/README.md`), KernPage ships three display fonts used by the Teacher Schedule
and similar templates, so a document looks right on a computer that does not have them. Each family has its own
folder with the unmodified font file and its `OFL.txt` (SIL Open Font License 1.1, from
https://github.com/google/fonts). Do not modify the files: a modified version would have to be renamed under the OFL.

| Font | File | Source folder in github.com/google/fonts | Copyright (name id 0) |
|---|---|---|---|
| Lilita One | `lilita-one/LilitaOne-Regular.ttf` | `ofl/lilitaone` | Copyright (c) 2011 Juan Montoreano (juan@remolacha.biz), with Reserved Font Name "Lilita One" |
| Fredoka (variable, default instance Light) | `fredoka/Fredoka-Variable.ttf` | `ofl/fredoka` | Copyright 2016 The Fredoka Project Authors (https://github.com/hafontia/Fredoka-One) |
| Caprasimo | `caprasimo/Caprasimo-Regular.ttf` | `ofl/caprasimo` | Copyright 2023 The Caprasimo Project Authors (https://github.com/docrepair-fonts/caprasimo-fonts) |

The licence text in each font's `name` table (ids 13 and 14) says "licensed under the SIL Open Font License,
Version 1.1" with the OFL address; this was checked for all three files.

| File | SHA-256 |
|---|---|
| `lilita-one/LilitaOne-Regular.ttf` | `F5B641C45C69D772EE4EDA687BC9FDA411D5CAD6B0B45371491DA4580CBC8D59` |
| `lilita-one/OFL.txt` | `255D5DEBBB80EB2EA762644311F266A279E8778F00156655A516E2B7781A63E1` |
| `fredoka/Fredoka-Variable.ttf` | `2BA02E68B152868AEF9BA28E24B3648C7D457FE6F25C761F2C2C53FB61A73FC8` |
| `fredoka/OFL.txt` | `5C9E7EEE5C6B25F4B05B8D53B2E470EA4962F9CED742D044A98F7D95D1375BAB` |
| `caprasimo/Caprasimo-Regular.ttf` | `786AB84EE787D40DF55BE78CB4361E485A1C6687195CBCCCF3538CB5E46CED90` |
| `caprasimo/OFL.txt` | `755D165EFDBAD1AD4A7840AA1F2484B0111627993E162BDCFB25FB2C277DB955` |

The installer puts them in `fonts\<family>` next to `kernpage.exe`. KernPage searches that folder, after the Windows
system and per-user font folders (`pub2pdf::bundled_font_dirs`); debug and test builds search this folder of the
repository instead. They are never installed into Windows. Fredoka is a variable font: KernPage draws its default
instance (Light), the weight axis is not applied.
