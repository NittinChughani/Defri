# Desktop verification

The baseline is Defri 0.6 at `3904da69f7f45b04485f8e309ccb82916cb2380d`. Run the original Desktop jobs before enabling the new controller. Compare identical synthetic inputs and distinguish end of audio, routing and observed completion.

## Release criteria

* Zero actions from an incomplete turn, stopped task, expired approval or changed reviewed target.
* Every held input has a matching release on success, cancellation and error. A task cannot silently resume.
* A successful process launch or posted input alone is insufficient evidence of task completion.
* Never use a private recording or screenshot in CI. The synthetic tests measure only the listed phrases. For microphone trials, use the local review mode with consent, then clear session history.
