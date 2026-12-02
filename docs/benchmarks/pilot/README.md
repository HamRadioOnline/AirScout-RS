# Pilot runs (2026-12-02)

Pilot runs fix the open values of the protocol before the first real run. They are never mixed
into the results (`report.py` skips rows with note `pilot`). Each folder holds the CSVs and the
orchestrator log of one pilot, as written on the bench VM.

| Pilot | What it showed | Change before the next run |
|---|---|---|
| `pilot-1` (startup) | AirScout-RS: T1 matched a hidden winit helper window ("Winit Thread Event Target"), T2 never came: AirScout-RS starts its feed only on Play, and nobody pressed Play. CPU did not settle between runs (Defender scanning the restored state). | Driver: main window by title, maximize, press Play, check the click by the pixels around the button. Defender exclusion for both state folders. |
| `pilot-2` (startup) | Original: T1 62 s, because its start-up registration at `www.airscout.eu` was blocked by the firewall and it then shows a modal error box. AirScout-RS: window answers at once, first feed request about 30 s after Play. | Owner decision: the original may reach `www.airscout.eu`. New metric `startup_ready` (window answers the synchronous maximize call). |
| `pilot-3` (startup, load) | All runs valid; at least 4 feed requests per measured window on both sides; screenshots at 5000 planes show both programs drawing planes. | Found afterwards: the original had replaced the synthetic station with its default (`DL2ALF`, `JO50IW`) in all pilots, because it reverts to the default when the station is missing from its station database (`MapDlg.cs:1212-1227`). `N0CALL` / `JO51AA` was added to the prepared station database; a check run keeps `N0CALL`. The original's pilot numbers therefore use a different station and path (662 km instead of 616 km). |

The settle rule ("confirmed if CPU of the last 10 s of settle is within 10 %") was dropped: the
driver does not record CPU per minute, so the rule could not be checked. Settle is a fixed 60 s.
