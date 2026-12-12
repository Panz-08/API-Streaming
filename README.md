# Kaze Anime API

API buat ambil data anime subtitle Indonesia. Ditulis pakai Rust, jalan sendiri, dan
nggak nyimpen file video apa pun. Sumber datanya baru satu: Otakudesu.

Kalau kamu pernah lihat API sejenis yang isinya banyak sumber, proyek ini belum segitu.
Saya pilih fokus ke satu sumber dulu supaya parser dan bentuk datanya rapi, bukan
setengah-setengah di banyak tempat.

## Status: belum stabil

Versi sekarang `0.1.0` dan masih sering berubah. Ini bukan API yang sudah production-ready.

Yang paling rawan berubah:

- Parser HTML. Kalau Otakudesu mengubah class atau struktur halaman, endpoint bisa
  tiba-tiba balas `PARSE_ERROR` atau data kosong.
- Link streaming. Sumber memakai alur nonce di `admin-ajax.php`, jadi kalau alurnya
  berubah, endpoint `server/{token}` ikut rusak.
- Episode sebelumnya/berikutnya. Kadang sumber nggak menaruh tombolnya di halaman, jadi
  hasilnya bisa kosong walau episode lain ada.
- Genre di halaman batch dan daftar episode. Dua bagian ini paling sering berubah
  markup-nya.
- Pagination. Angka total halaman diambil dari link yang muncul, bukan dari API resmi.
- Domain sumber. Kalau domain pindah, `KAZE_OTAKUDESU_BASE_URL` harus diganti manual.
- Akses dari cloud. Otakudesu dilindungi Cloudflare dan menolak banyak IP datacenter.
  Di Vercel, endpoint data bisa balas `502` dengan kode `SOURCE_BLOCKED` walaupun
  `/health` tetap `200`.

Kalau kamu mau pakai untuk aplikasi yang butuh jaminan, jangan. Pakai ini sebagai
lapisan bantu, siapkan fallback, dan jangan kaget kalau suatu hari error.

## Endpoint

Semua endpoint data ada di `/api/v1/{provider}`. Provider yang tersedia: `otakudesu`.

| Method | Path | Isi |
| --- | --- | --- |
| GET | `/` | Info singkat |
| GET | `/health` | Cek server, selalu terbuka |
| GET | `/api/v1` | Daftar provider dan route |
| GET | `/api/v1/{provider}/home` | Ongoing dan completed dari halaman utama |
| GET | `/api/v1/{provider}/schedule` | Jadwal rilis per hari |
| GET | `/api/v1/{provider}/genres` | Daftar genre |
| GET | `/api/v1/{provider}/anime` | Direktori A-Z (besar, sekitar 1900 entri) |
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

`meta.pagination` cuma muncul di endpoint yang pakai halaman. Kalau gagal:

```json
{
  "success": false,
  "message": "Anime 'contoh' tidak ditemukan",
  "error": { "code": "NOT_FOUND" }
}
```

Kode error yang mungkin muncul: `NOT_FOUND`, `BAD_REQUEST`, `UNAUTHORIZED`,
`RATE_LIMITED`, `UNAVAILABLE`, `UPSTREAM_ERROR`, `PARSE_ERROR`, `INTERNAL_ERROR`.

## Jalanin di lokal

Butuh Rust stable. Kalau belum ada, install lewat [rustup](https://rustup.rs).

```bash
cp .env.example .env
cargo run
```

Default-nya jalan di `http://localhost:3000`. Coba:

```bash
curl http://localhost:3000/health
curl http://localhost:3000/api/v1/otakudesu/home
```

Endpoint lain:

```bash
BASE=http://localhost:3000/api/v1/otakudesu

curl "$BASE/ongoing?page=2"
curl --get --data-urlencode "q=naruto" "$BASE/search"
curl "$BASE/anime/yomi-tsugai-sub-indo"
curl "$BASE/episode/utgs-episode-23-sub-indo"
curl "$BASE/batch/yntgi-batch-sub-indo"
```

### Streaming

Halaman episode mengembalikan daftar server, tapi yang dikirim ke kamu bukan token asli
dari sumber. API membungkusnya jadi token sendiri (base64url). Jadi alurnya:

```bash
TOKEN=$(curl -s "$BASE/episode/utgs-episode-23-sub-indo" \
  | jq -r '.data.servers[0].servers[0].token')

curl -s -X POST "$BASE/server/$TOKEN" | jq -r '.data.url'
```

Nonce diambil baru setiap kali endpoint server dipanggil, jadi token tetap kepakai
walaupun halaman episodenya sudah ada di cache.

## Konfigurasi

Semua lewat environment variable atau file `.env`.

| Variabel | Default | Fungsi |
| --- | --- | --- |
| `KAZE_HOST` | `0.0.0.0` | Alamat bind lokal |
| `KAZE_PORT` | `3000` | Port lokal (`PORT` dipakai kalau ini kosong) |
| `KAZE_OTAKUDESU_BASE_URL` | `https://otakudesu.blog` | Base URL sumber |
| `KAZE_HTTP_TIMEOUT_SECS` | `25` | Timeout request ke sumber |
| `KAZE_CACHE_TTL_SECS` | `300` | Umur cache HTML |
| `KAZE_CACHE_CAPACITY` | `512` | Jumlah halaman yang di-cache |
| `KAZE_USER_AGENT` | UA browser + `KazeAnimeAPI/0.1` | User agent ke sumber |
| `KAZE_API_KEY` | kosong | Kalau diisi, endpoint data wajib pakai kunci |
| `KAZE_RATE_LIMIT_PER_MIN` | `90` | Batas request per IP per menit, `0` = mati |
| `KAZE_TRUST_PROXY` | aktif di Vercel | Percaya `x-forwarded-for` / `x-real-ip` |
| `KAZE_CORS_ALLOW_ORIGIN` | `*` di lokal | Origin yang diizinkan, dipisah koma |
| `RUST_LOG` | `kaze_anime_api=info,tower_http=info` | Level log |

Kalau `KAZE_API_KEY` diisi (minimal 16 karakter), request harus menyertakan salah satu:

```bash
curl -H "x-api-key: kunci-kamu" "$BASE/home"
curl -H "Authorization: Bearer kunci-kamu" "$BASE/home"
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
   KAZE_OTAKUDESU_BASE_URL=https://otakudesu.blog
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

Kalau endpoint data balas `502` dengan kode `SOURCE_BLOCKED`, artinya Otakudesu menolak
request dari IP server (Cloudflare). Itu bukan masalah API key dan bukan bug di router.
`/health` dan `/api/v1` tetap `200` karena keduanya tidak mengambil halaman sumber.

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
- Cache (`moka`) hidup per instance. Instance baru mulai dari kosong, jadi request
  pertama bisa lebih lambat.
- Batas request juga per instance. Bukan pengganti rate limit di level platform.
- Otakudesu memakai Cloudflare dan menolak banyak IP datacenter, termasuk Vercel. Saya
  sudah cek dari beberapa node cloud dan hasilnya `403`. Kalau endpoint data balas
  `SOURCE_BLOCKED`, jalankan API dari jaringan yang tidak diblokir (misalnya komputer
  sendiri atau server rumah), atau ganti sumber data. Menembus proteksinya bukan solusi
  yang saya sarankan: cepat rusak dan bukan cara yang benar.

Saya nggak menambahkan trik untuk menghindari deteksi platform. Selain rawan melanggar
aturan, efeknya cuma sebentar. Kalau Vercel menolak atau membatasi, pakai host lain
(Railway, Fly.io, VPS) dengan Dockerfile yang sudah disediakan.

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
api/kaze.rs            handler Vercel
src/api.rs             router, handler, bentuk response
src/config.rs          konfigurasi environment
src/error.rs           error dan status HTTP
src/security.rs        API key, rate limit, IP
src/http_client.rs     HTTP client + cache
src/models.rs          model data
src/providers/         trait provider + Otakudesu
local/main.rs          server lokal untuk `cargo run`
tests/                 test parser pakai fixture lokal
vercel.json            rewrite ke handler Vercel
Dockerfile             untuk VPS / Railway / Fly.io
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
