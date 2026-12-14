# Kaze Anime API

API buat ambil data anime subtitle Indonesia. Ditulis pakai Rust, jalan sendiri, dan
nggak menyimpan atau meng-host file video apa pun.

Sumber datanya sekarang lebih dari satu:

| Provider | Domain utama | Catatan |
| --- | --- | --- |
| `otakudesu` | `https://otakudesu.show` | Paling lengkap, termasuk batch dan server streaming |
| `kuramanime` | `https://v21.kuramanime.bet` | Katalog besar, tapi jadwal dan batch belum didukung |
| `animeku` | `https://ww2.animeku.lol` | Ringan, streaming lewat iframe langsung |

Tiap provider punya domain cadangan (mirror). Kalau domain utama gagal, API mencoba
mirror berikutnya, lalu memakai cache lama kalau semuanya gagal. Tujuannya sederhana:
satu domain tumbang tidak langsung mematikan semua endpoint.

## Status: belum stabil

Versi sekarang `0.1.0` dan masih sering berubah. Ini bukan API yang sudah
production-ready.

Yang paling rawan berubah:

- Parser HTML. Kalau sumber mengubah class atau struktur halaman, endpoint bisa
  tiba-tiba balas `PARSE_ERROR`, `NOT_FOUND`, atau data kosong.
- Dukungan endpoint tiap provider belum sama. Lihat tabel di bawah.
- Link streaming. Otakudesu memakai alur nonce di `admin-ajax.php`; kalau alurnya
  berubah, endpoint `server/{token}` ikut rusak. Kuramanime memuat server lewat AJAX
  dan belum didukung. AnimeKu memakai iframe langsung, jadi tidak ada token server.
- Episode sebelumnya/berikutnya. Kadang sumber tidak menaruh tombolnya di halaman,
  jadi hasilnya bisa kosong walau episode lain ada.
- Pagination. Angka total halaman diambil dari link yang muncul, bukan dari API resmi.
- Domain sumber. Kalau domain pindah, ganti environment variable-nya.
- Akses dari cloud. Beberapa sumber dilindungi Cloudflare dan menolak banyak IP
  datacenter. Di Vercel, endpoint data bisa balas `502` dengan kode `SOURCE_BLOCKED`
  walaupun `/health` tetap `200`.

Kalau kamu mau pakai untuk aplikasi yang butuh jaminan, jangan. Pakai ini sebagai
lapisan bantu, siapkan fallback di sisi aplikasi, dan jangan kaget kalau suatu hari
error.

## Dukungan endpoint

Semua endpoint data ada di `/api/v1/{provider}`. Provider yang tersedia: `otakudesu`,
`kuramanime`, dan `animeku`.

| Endpoint | Otakudesu | Kuramanime | AnimeKu |
| --- | --- | --- | --- |
| `home` | ya | ya | ya |
| `ongoing` | ya | ya | ya |
| `completed` | ya | ya | ya |
| `search` | ya | ya | ya |
| `genres` | ya | ya | tidak (501) |
| `genres/{id}` | ya | ya | ya |
| `anime/{id}` | ya | ya | ya |
| `episode/{id}` | ya | ya | ya |
| `anime` (direktori A-Z) | ya | tidak (501) | tidak (501) |
| `schedule` | ya | tidak (501) | tidak (501) |
| `batch/{id}` | ya | tidak (501) | tidak (501) |
| `server/{token}` | ya | tidak (501) | tidak (501) |

Endpoint yang belum didukung membalas `501` dengan kode `PROVIDER_UNSUPPORTED`, bukan
data kosong yang menyesatkan.

Catatan kecil untuk Kuramanime: endpoint `episode` jalan dan mengembalikan daftar
episode, prev/next, serta info, tapi `defaultStreamUrl` biasanya kosong karena server
streaming dimuat lewat AJAX. AnimeKu sebaliknya mengisi `defaultStreamUrl` dari iframe
halaman tonton.

### Bentuk ID

ID berbeda antarprovider karena mengikuti sumbernya:

- Otakudesu: slug, misalnya `psyren-sub-indo` atau `pysren-episode-8-sub-indo`.
- Kuramanime: ID anime berupa angka (`5240`). ID episode berupa
  `{anime_id}-{nomor}`, misalnya `5240-1`.
- AnimeKu: slug anime (`detective-conan-auk9mag`) dan slug halaman tonton
  (`detective-conan-episode-1-pb5879p`). Sebagian slug memakai karakter
  non-ASCII; kirim apa adanya sebagai satu segmen path, jangan dipecah.

Karena ID tiap provider berbeda, API tidak memetakan ID dari satu provider ke
provider lain. Fallback yang dimaksud di sini adalah fallback antar-mirror domain
untuk provider yang sama.

## Endpoint

| Method | Path | Isi |
| --- | --- | --- |
| GET | `/` | Info singkat |
| GET | `/health` | Cek server, selalu terbuka |
| GET | `/api/v1` | Daftar provider, mirror, dan route |
| GET | `/api/v1/{provider}/home` | Ongoing dan completed dari halaman utama |
| GET | `/api/v1/{provider}/schedule` | Jadwal rilis per hari |
| GET | `/api/v1/{provider}/genres` | Daftar genre |
| GET | `/api/v1/{provider}/anime` | Direktori A-Z |
| GET | `/api/v1/{provider}/ongoing?page=1` | Ongoing, per halaman |
| GET | `/api/v1/{provider}/completed?page=1` | Completed, per halaman |
| GET | `/api/v1/{provider}/search?q=naruto` | Pencarian |
| GET | `/api/v1/{provider}/genres/{id}?page=1` | Anime per genre |
| GET | `/api/v1/{provider}/anime/{id}` | Detail anime |
| GET | `/api/v1/{provider}/episode/{id}` | Detail episode, server, download |
| GET | `/api/v1/{provider}/batch/{id}` | Detail batch dan download |
| GET/POST | `/api/v1/{provider}/server/{token}` | Ubah token jadi URL video |

Bentuk response selalu sama:

```json
{
  "success": true,
  "message": "OK",
  "data": {},
  "meta": {
    "provider": "otakudesu",
    "pagination": {
      "currentPage": 1,
      "prevPage": null,
      "nextPage": 2,
      "hasPrevPage": false,
      "hasNextPage": true,
      "totalPages": 6
    }
  }
}
```

`meta.pagination` cuma muncul di endpoint yang memakai halaman. Kalau gagal:

```json
{
  "success": false,
  "message": "Anime 'contoh' tidak ditemukan",
  "error": { "code": "NOT_FOUND" }
}
```

Kode error yang mungkin muncul: `NOT_FOUND`, `BAD_REQUEST`, `UNAUTHORIZED`,
`RATE_LIMITED`, `UNAVAILABLE`, `UPSTREAM_ERROR`, `SOURCE_BLOCKED`, `PARSE_ERROR`,
`PROVIDER_UNSUPPORTED`, `INTERNAL_ERROR`.

`PROVIDER_UNSUPPORTED` selalu `501`. `SOURCE_BLOCKED` selalu `502` dan berarti sumber
menolak IP server, biasanya karena Cloudflare, bukan karena API key salah.

## Jalanin di lokal

Butuh Rust stable. Kalau belum ada, install lewat [rustup](https://rustup.rs).

```bash
cp .env.example .env
cargo run
```

Default-nya jalan di `http://localhost:3000`. Coba:

```bash
curl http://localhost:3000/health
curl http://localhost:3000/api/v1
curl http://localhost:3000/api/v1/otakudesu/home
curl http://localhost:3000/api/v1/kuramanime/ongoing?page=1
curl http://localhost:3000/api/v1/animeku/home
```

Contoh endpoint lain:

```bash
OTAKU=http://localhost:3000/api/v1/otakudesu
KURA=http://localhost:3000/api/v1/kuramanime
AKU=http://localhost:3000/api/v1/animeku

curl "$OTAKU/ongoing?page=2"
curl --get --data-urlencode "q=naruto" "$OTAKU/search"
curl "$OTAKU/anime/yomi-tsugai-sub-indo"

curl "$KURA/anime/5240"
curl "$KURA/episode/5240-1"
curl "$KURA/genres/action?page=2"

curl "$AKU/anime/detective-conan-auk9mag"
curl "$AKU/episode/detective-conan-episode-1-pb5879p"
curl "$AKU/genres/drama-z8452sz?page=2"
```

### Streaming Otakudesu

Halaman episode mengembalikan daftar server, tapi yang dikirim ke kamu bukan token
asli dari sumber. API membungkusnya jadi token sendiri (base64url). Jadi alurnya:

```bash
TOKEN=$(curl -s "$OTAKU/episode/pysren-episode-8-sub-indo" \
  | jq -r '.data.servers[0].servers[0].token')

curl -s -X POST "$OTAKU/server/$TOKEN" | jq -r '.data.url'
```

Nonce diambil baru setiap kali endpoint server dipanggil, jadi token tetap kepakai
walaupun halaman episodenya sudah ada di cache.

## Fallback dan cache

Tiap provider punya daftar mirror. `SourceClient` mencoba mirror sesuai urutan:

1. Kalau halaman masih segar di cache (umur di bawah `KAZE_CACHE_TTL_SECS`), langsung
   dikembalikan tanpa request jaringan.
2. Kalau tidak, coba mirror utama.
3. Kalau mirror utama gagal karena masalah sementara (timeout, 5xx, diblokir
   Cloudflare), coba mirror berikutnya.
4. Kalau semua mirror gagal, pakai cache lama asalkan umurnya belum lewat
   `KAZE_CACHE_STALE_TTL_SECS`.
5. Kalau tidak ada cache lama, baru balas error.

Mirror yang gagal tiga kali berturut-turut dilewati selama sekitar 60 detik
(circuit breaker). Respons `404` tidak dihitung sebagai kegagalan mirror, jadi anime
yang memang tidak ada tetap balas `NOT_FOUND` dengan cepat. Mirror yang berhasil
langsung mengulang hitungannya dari nol.

Cache hidup di memori tiap instance. Di Vercel, instance baru mulai dari cache kosong,
jadi request pertama bisa lebih lambat. Ini bukan cache global.

## Konfigurasi

Semua lewat environment variable atau file `.env`.

| Variabel | Default | Fungsi |
| --- | --- | --- |
| `KAZE_HOST` | `0.0.0.0` | Alamat bind lokal |
| `KAZE_PORT` | `3000` | Port lokal (`PORT` dipakai kalau ini kosong) |
| `KAZE_OTAKUDESU_BASE_URL` | `https://otakudesu.show` | Domain utama Otakudesu |
| `KAZE_KURAMANIME_BASE_URL` | `https://v21.kuramanime.bet` | Domain utama Kuramanime |
| `KAZE_ANIMEKU_BASE_URL` | `https://ww2.animeku.lol` | Domain utama AnimeKu |
| `KAZE_OTAKUDESU_FALLBACK_URLS` | `https://otakudesu.blog` | Mirror Otakudesu, dipisah koma |
| `KAZE_KURAMANIME_FALLBACK_URLS` | `https://v9.kuramanime.blog` | Mirror Kuramanime, dipisah koma |
| `KAZE_ANIMEKU_FALLBACK_URLS` | `https://animeku.lol` | Mirror AnimeKu, dipisah koma |
| `KAZE_HTTP_TIMEOUT_SECS` | `25` | Timeout request ke sumber |
| `KAZE_CACHE_TTL_SECS` | `300` | Umur cache yang dianggap segar |
| `KAZE_CACHE_STALE_TTL_SECS` | `21600` | Batas umur cache cadangan saat semua mirror gagal |
| `KAZE_CACHE_CAPACITY` | `512` | Jumlah halaman yang di-cache |
| `KAZE_USER_AGENT` | UA browser + `KazeAnimeAPI/0.1` | User agent ke sumber |
| `KAZE_API_KEY` | kosong | Kalau diisi, endpoint data wajib pakai kunci |
| `KAZE_RATE_LIMIT_PER_MIN` | `90` | Batas request per IP per menit, `0` = mati |
| `KAZE_TRUST_PROXY` | aktif di Vercel | Percaya `x-forwarded-for` / `x-real-ip` |
| `KAZE_CORS_ALLOW_ORIGIN` | `*` di lokal | Origin yang diizinkan, dipisah koma |
| `RUST_LOG` | `kaze_anime_api=info,tower_http=info` | Level log |

Kalau `KAZE_API_KEY` diisi (minimal 16 karakter), request harus menyertakan salah satu:

```bash
curl -H "x-api-key: kunci-kamu" "$OTAKU/home"
curl -H "Authorization: Bearer kunci-kamu" "$OTAKU/home"
```

Di lokal, kalau `KAZE_API_KEY` kosong, API tetap terbuka. Ini sengaja, biar nggak ribet
pas ngoprek. Di Vercel aturannya beda, lihat bagian bawah.

## Deploy ke Vercel

Vercel punya runtime Rust native (masih beta). Proyek ini memakai mode function, bukan
mode server: handler-nya ada di `api/kaze.rs`, dan `vercel.json` mengarahkan semua path
ke handler itu.

Satu hal yang gampang bikin salah: **jangan pilih Framework Preset `Rust`**. Preset itu
khusus proyek yang entrypoint-nya `src/main.rs`, dan di situ Vercel mematikan deteksi
`api/**/*.rs`. Proyek ini menyimpan server lokal di `local/main.rs` justru supaya tidak
salah terdeteksi, tapi kalau preset `Rust` dipilih manual hasilnya tetap kacau: request
menggantung lalu berakhir `500 INTERNAL_FUNCTION_INVOCATION_FAILED`. Pilih **Other**
(atau tanpa framework).

Langkahnya:

1. Import repo ini di Vercel.
2. Biarkan **Framework Preset** di **Other**. Kalau project sudah terlanjur diset `Rust`,
   buka **Settings → Build and Deployment**, ubah ke `Other`, lalu redeploy.
   `vercel.json` di repo juga menyetel `"framework": null` supaya tetap framework-less.
3. Jangan aktifkan override **Build Command**, **Output Directory**, dan
   **Install Command**.
4. Buka Environment Variables, lalu isi:

   ```
   KAZE_API_KEY=string-acak-panjang-minimal-16-karakter
   ```

   Ini wajib. Kalau kosong, semua endpoint data balas `503`. Kalau isinya kurang dari
   16 karakter, function juga balas `503` (bukan `500`) dan alasannya masuk log.
   Health check tetap terbuka.

5. Variabel lain opsional. Yang biasanya perlu:

   ```
   KAZE_OTAKUDESU_BASE_URL=https://otakudesu.show
   KAZE_RATE_LIMIT_PER_MIN=60
   RUST_LOG=kaze_anime_api=info
   ```

   `KAZE_CORS_ALLOW_ORIGIN` sengaja jangan diisi kalau nggak ada frontend lain yang
   memanggil dari browser. Kalau kosong, CORS mati dan hanya same-origin yang bisa akses.

6. Deploy.

7. Tes health dulu, baru endpoint data:

   ```bash
   curl https://project-kamu.vercel.app/health
   curl -H "x-api-key: kunci-kamu" \
     https://project-kamu.vercel.app/api/v1/otakudesu/home
   ```

Kalau `/health` sudah `200` tapi endpoint data `401`, kuncinya belum cocok. Kalau `503`,
`KAZE_API_KEY` belum terbaca atau panjangnya kurang dari 16 karakter; cek Environment
Variables lalu redeploy.

### Sumber mana yang jalan di Vercel?

Ini bagian yang paling sering bikin bingung. Tidak semua sumber bisa diakses dari IP
Vercel:

- `otakudesu.show` biasanya bisa diakses dan mengembalikan data asli.
- `kuramanime.bet` dan `animeku.lol` sering dibalas `403` oleh Cloudflare dari IP
  datacenter, termasuk sebagian IP Vercel. Kalau begitu, endpoint provider tersebut
  akan balas `SOURCE_BLOCKED`, sementara provider lain tetap jalan.
- Mirror hanya membantu kalau mirror-nya juga tidak diblokir dari jaringan yang sama.
  Mirror tidak menembus proteksi Cloudflare.

Karena itu, urutan yang saya sarankan: cek `/api/v1` untuk melihat provider dan mirror
yang aktif, lalu tes `/api/v1/otakudesu/home`. Kalau provider lain kena blokir, jangan
paksa; jalankan API dari jaringan yang tidak diblokir atau ganti domain sumber lewat
environment variable.

Kalau endpoint data balas `502` dengan kode `SOURCE_BLOCKED`, artinya sumber menolak
request dari IP server. Itu bukan masalah API key dan bukan bug di router. `/health`
dan `/api/v1` tetap `200` karena keduanya tidak mengambil halaman sumber.

Kalau mau coba dulu di lokal pakai lingkungan Vercel:

```bash
npm i -g vercel
vercel dev
```

`vercel dev` memakai `api/kaze.rs`. Simpan kunci di `.env.local`, jangan di `.env` yang
ikut kebaca server lokal biasa. (Dua-duanya gitignored, tapi `.env.local` lebih jelas
maksudnya.)

Catatan penting soal Vercel:

- Runtime Rust-nya masih beta. Kalau build gagal karena perubahan runtime, cek dulu
  dokumentasi Vercel sebelum mengubah kode.
- Cache (`moka`) dan circuit breaker hidup per instance. Instance baru mulai dari
  kosong, jadi request pertama bisa lebih lambat.
- Batas request juga per instance. Bukan pengganti rate limit di level platform.
- Saya tidak menambahkan trik untuk menghindari deteksi platform. Selain rawan
  melanggar aturan, efeknya cuma sebentar. Kalau Vercel menolak atau membatasi, pakai
  host lain (Railway, Fly.io, VPS) dengan Dockerfile yang sudah disediakan.

## Keamanan

Yang sudah ada:

- API key dibandingkan dengan cara constant-time, bukan `==` biasa.
- Di Vercel, tanpa `KAZE_API_KEY` endpoint data diblokir (`503`), bukan dibiarkan terbuka.
  Halaman info (`/`), `/health`, dan `/api/v1` tetap terbuka karena tidak menyentuh sumber.
- Rate limit per IP. Di Vercel IP diambil dari `x-forwarded-for`, dan header itu hanya
  dipercaya kalau `KAZE_TRUST_PROXY` aktif (default di Vercel).
- CORS mati secara default di Vercel.
- Header `X-Content-Type-Options`, `Referrer-Policy`, dan `X-Frame-Options` dipasang di
  semua response.
- Pesan error ke client dibuat umum. Detail asli cuma masuk log server.
- ID, halaman, query, dan token server divalidasi sebelum dipakai.
- Token server hanya berisi parameter yang dibutuhkan dan divalidasi asal sumbernya.
  Token Otakudesu diterima kalau referer-nya berasal dari salah satu mirror yang
  dikonfigurasi.

Yang belum ada, dan sebaiknya kamu tambahkan sendiri kalau perlu:

- Rate limit global. Yang sekarang jalan cuma di memori tiap instance.
- Rotasi kunci. Ganti `KAZE_API_KEY` manual lalu redeploy.
- WAF atau proteksi bot. Kalau butuh, taruh Cloudflare di depan.
- Audit log. Log sekarang cuma stdout.

Satu hal yang sering salah: API key itu rahasia server. Jangan ditaruh di JavaScript
frontend. Kalau ada yang butuh akses dari browser, bikin proxy kecil di server kamu
sendiri yang menyimpan kunci.

## Struktur

```
api/kaze.rs                 handler Vercel
src/api.rs                  router, handler, bentuk response
src/config.rs               konfigurasi environment dan mirror
src/error.rs                error dan status HTTP
src/security.rs             API key, rate limit, IP
src/http_client.rs          HTTP client, cache, mirror, circuit breaker
src/models.rs               model data
src/providers/mod.rs        trait provider
src/providers/otakudesu/    adapter + parser Otakudesu
src/providers/kuramanime/   adapter + parser Kuramanime
src/providers/animeku/      adapter + parser AnimeKu
local/main.rs               server lokal untuk `cargo run`
tests/                      test parser pakai fixture lokal
vercel.json                 rewrite ke handler Vercel
Dockerfile                  untuk VPS / Railway / Fly.io
```

Test dan cek kode:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Test parser jalan offline pakai HTML contoh di `tests/fixtures`. Fixture-nya ditulis
sendiri, bukan hasil salin dari proyek lain.

## Soal konten

API ini cuma mengambil halaman publik dan nggak menyimpan atau meng-host video. Semua
konten tetap milik pemiliknya. Pakai secukupnya, jangan jadi beban buat sumbernya.
Cache sudah aktif, tapi tetap jangan polling tiap detik.

## Lisensi

MIT. Lihat [LICENSE](LICENSE).
