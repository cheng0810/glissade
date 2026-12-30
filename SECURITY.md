# Security policy

Security fixes go into the newest version. Glissade has no security certification.

Report suspected vulnerabilities privately with [Report a vulnerability](https://github.com/cheng0810/glissade/security/advisories/new) on GitHub, not in a public issue. Include the version, reproduction steps and impact. Do not post personal videos, credentials or malicious samples in public issues. Ask before sending a sample.

Films, subtitles and their fonts are read by mpv, FFmpeg and libass inside the process of Glissade. They are not sandboxed, so a prepared file could use a flaw in them. When mpv or FFmpeg repairs such a flaw, a new version of Glissade brings the repaired library. Its version is in `mpv/READ-ME.txt`. Glissade turns off the scripts and yt-dlp of mpv.

Glissade has no background service. It goes online by itself only for updates: at most once a day it asks GitHub over HTTPS for the newest version, which shows GitHub the IP address and nothing about films, and **Check for updates** in the settings turns this off. An update is downloaded only when the user asks for it, and must match the SHA-256 published with the release. That protects against damaged downloads, not against a compromised release. Opening a file from a network path, or a playlist that names addresses, makes mpv access them.

`python security_check.py` checks the pinned mpv archive, known vulnerabilities in the Rust dependencies, and the repository for secrets. The packages are not code-signed, so Windows may show a warning.
