# rusted-bg-catalog

The online wallpaper catalog behind the Discover page of Rusted BG. The app reads
`catalog.json` from the `main` branch, so anything added here shows up in Discover.

```
catalog.json            the list of wallpapers
catalog.schema.json     JSON Schema for the list
catalog.template.json   a sample entry with placeholder addresses (they do not work)
thumbnails/             small still pictures, WebP or JPEG, about 640x360
previews/               short muted clips, MP4, about 480x270 and under 1 MB
wallpapers/             the full videos
```

The first six wallpapers were rendered from Rusted BG's own shaders.

Rusted BG uses this repository by default. To use your own copy, fork it and enter its
address in **Settings**. The app never asks for a token, so the repository must be public.

## Add a wallpaper

1. Pick an `id` made of `a-z`, `0-9`, `-` and `_`. **Never change or reuse an id**: the app
   uses it to know what is already installed.
2. Add a thumbnail and, if you like, a short preview.
3. Add the video in one of two ways:
   - **In the repository**, under `wallpapers/`. GitHub refuses files over 100 MB.
   - **As a release asset**, better for large files. Create a release, attach the video and
     write the address as `github-release:TAG/FILE.mp4`, or use the full `https://` address.
4. Fill in `size_bytes` and `sha256`. In PowerShell:

   ```powershell
   (Get-Item .\my-video.mp4).Length
   (Get-FileHash .\my-video.mp4 -Algorithm SHA256).Hash.ToLower()
   ```

5. Add the entry to `catalog.json` and push. GitHub can take about five minutes to serve
   the new version.

If you replace a video, update `size_bytes` and `sha256` too, or downloads will be refused.

H.264 in MP4 plays on every Windows PC. HEVC, AV1 and VP9 may need a codec extension from the
Microsoft Store.

## Fields

| Field | Required | Notes |
| --- | --- | --- |
| `id` | yes | 1 to 80 characters, unique and permanent |
| `title` | yes | up to 100 characters |
| `video_url` | yes | see "Addresses" |
| `author` | no | shown as "Unknown" when missing |
| `description` | no | up to 2000 characters |
| `category` | no | Cinematic, Nature, Anime, Abstract, Space, Gaming, Minimal, Technology, or your own |
| `tags` | no | up to 20 |
| `thumbnail_url` | no | recommended |
| `preview_url` | no | played only on hover or on request |
| `resolution` | no | `"1920x1080"` |
| `duration_seconds` | no | number |
| `size_bytes` | no | number |
| `sha256` | no | 64 hexadecimal digits or `null`; checked after the download |
| `featured` | no | `true` puts it in the large banner |

**Addresses** may be a full `https://` address, a path relative to `catalog.json`, or
`github-release:TAG/FILE`. Plain `http://` is refused.

**Versions.** `schema_version` must be `1`. The app refuses other versions with a message
instead of guessing. An entry with a mistake is left out; the rest of the catalog still loads.
