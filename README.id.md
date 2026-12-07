# reqsleuth (Bahasa Indonesia)

**Deteksi import Python mana yang berasal dari module luar (third-party), mana yang built-in, dan mana yang module lokal — lalu tulis module luar ke `requirements.txt`.**

`reqsleuth` memindai project Python secara rekursif, mengekstrak semua import dengan lexer yang toleran terhadap error (tidak butuh interpreter Python), mengklasifikasikannya menjadi **standard library (built-in)**, **lokal**, atau **third-party**, memetakan nama import ke nama paket PyPI (`import yaml` → `PyYAML`), lalu menulis hasilnya ke `requirements.txt` (atau file lain lewat `-o`).

## Instalasi

```bash
cargo install reqsleuth
```

## Pemakaian cepat

```bash
reqsleuth                       # scan ., tulis ./requirements.txt
reqsleuth src tests -o reqs.txt # beberapa path, output kustom
reqsleuth -o -                  # cetak ke stdout
reqsleuth --report              # tampilkan rincian built-in / lokal / eksternal
reqsleuth --check               # CI: gagal jika requirements.txt belum lengkap
reqsleuth --pin compatible      # tambahkan versi (~=X.Y) dari Python yang aktif
```

## Fitur utama

- Klasifikasi akurat: stdlib, modul lokal (termasuk layout `src/`), dan paket eksternal.
- Pemetaan nama import → nama PyPI (`PIL` → `Pillow`, `cv2` → `opencv-python`, ...), bisa ditambah dengan `--map`.
- Parser tahan banting: string, komentar, triple quote, baris lanjutan, `from x import (...)`, CRLF, BOM, bahkan syntax rusak tidak membuat crash.
- Sadar konteks: menandai import di dalam `try/except` (opsional) dan `if TYPE_CHECKING:`.
- Mendukung `__import__("x")`, `importlib.import_module("x")`, dan Jupyter Notebook (`--notebooks`).
- Cepat (paralel), menghormati `.gitignore`, melewati virtualenv dan `site-packages`.
- Mode CI: `--check` (exit code 1 jika requirements tidak lengkap), `--strict`.
- Penulisan file atomik, `--preserve` mempertahankan versi yang sudah ada.
- Format output: `requirements`, `json`, `pyproject`.
- File konfigurasi: `.reqsleuth.toml` atau `[tool.reqsleuth]` di `pyproject.toml`.

Dokumentasi lengkap (bahasa Inggris): [README.md](README.md), [docs/USAGE.md](docs/USAGE.md), [docs/CONFIGURATION.md](docs/CONFIGURATION.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/PUBLISHING.md](docs/PUBLISHING.md).

## Lisensi

MIT.

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
