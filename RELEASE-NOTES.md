# v0.6.0

## Added
- **Audio Processing Improvements:** Introduced several changes and improvements to the audio processing system itself. These changes aim to improve overall audio handling, processing behaviour, and reliability.
- **Experimental Party Mode:** Added a new experimental feature called Party Mode. The goal is to experiment with boosting external audio and detecting when the player is no longer inside the vehicle. This feature is still a work in progress, and its behaviour may be inconsistent. Use at your own risk!

## Fixed
- **Audio Clipping:** Fixed an issue where audio would begin clipping when using gain settings above 4 dB.
- **Bass Clipping:** Fixed bass distortion and clipping caused by an incorrectly implemented audio limiter.
- **Bass Processing Regression:** Resolved a series of bugs introduced during previous fixes. One fix ended up causing another issue, which was subsequently fixed but introduced yet another problem. After several rounds of debugging, bass processing should now be working correctly again.
