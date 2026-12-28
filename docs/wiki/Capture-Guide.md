# Capture Guide

Good photographs matter more than a long list of reconstruction settings.

## Object capture

- Move around the subject in overlapping passes.
- Keep subject framed with surrounding context.
- Use consistent focus/exposure; avoid motion blur.
- Capture details from multiple heights and angles.
- Include a scale reference when metric scale matters.
- Avoid changing focal length within a capture set unless calibration is explicit.

## Rooms and interiors

Capture overlapping views with varied camera positions and corners/transitions. Avoid blank walls and repeated patterns without distinctive features. Keep people/pets/moving objects out where practical.

## Drone/aerial capture

Use planned overlapping flight lines; add nadir/oblique imagery where suitable. Retain original EXIF/XMP and flight sidecars. Record camera/lens identity and calibration. Use RTK/PPK or surveyed GCPs when absolute accuracy matters; document reference system and accuracy. Confirm camera/gimbal orientation, altitude datum and time basis before using pose priors.

## Single-image input tips

Use a clear, well-lit object photo with the entire subject visible, a simple background and minimal occlusion. Provide a clean foreground mask when possible. Category hints and references can reduce ambiguity, but the model still has to infer hidden surfaces.

## Common failures

Reflective/transparent surfaces, textureless materials, moving subjects, severe blur, exposure changes, low overlap and weak baseline can reduce geometric reconstruction quality.
