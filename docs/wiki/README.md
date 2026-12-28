# GitHub Wiki Source

Files here are canonical source for the user-facing GitHub Wiki. Repository docs remain the engineering source of truth; Wiki pages are shorter user-facing mirrors.

## Pages

- Home
- Getting Started
- Capture Guide
- Reconstruction Workflow
- Outputs and Formats
- Single-Image to 3D
- Drone and Geospatial Projects
- FAQ
- Privacy and AI
- Development

## Publishing and sync

GitHub Wiki pages live in a separate img2mesh.wiki.git repository. Once initialized, clone it, copy Markdown files from this directory to the Wiki root and push. Preserve GitHub page slug conventions and verify links in Wiki context.

Updating docs/wiki does not automatically update GitHub Wiki. After publishing, document the sync procedure and consider adding a CI check that detects source drift.
