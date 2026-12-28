# Privacy and Data Handling

## Defaults

No account is required for browser use. Media stays in browser-local storage or memory unless user explicitly selects a remote service. No source image/project/telemetry is sent for analytics. Any future analytics must be opt-in and documented.

## Local storage

Explain IndexedDB/OPFS behavior, browser eviction/quota, backups and deletion. Browser storage is not permanent.

## Remote processing

Before upload, disclose files/categories, size, destination, retention and user-configured endpoint. Require explicit action; offer cancellation and cleanup where possible. Use TLS and authenticated job ownership.

## Sensitive metadata

EXIF/XMP/flight telemetry can reveal home locations, GPS tracks, timestamps, camera serials and identities. Provide metadata review/redaction. Do not log raw telemetry by default.

## AI providers

Disclose images/derived files sent to provider. No silent inference upload. Keys never ship in browser code.

## Deletion and portability

Users can export and remove local project data. Remote jobs/artifacts need deletion/retention policy before hosted service launches.
