# DLSS initialization and evaluation

IMPLEMENTED in the VODKA 0.7 base: NGX Super Resolution/DLAA, separate
Streamline Frame Generation, resource tagging, camera history, exposure/jitter,
depth/motion vectors, temporal reset and provider-specific resize lifetime.
ArgenLARP reuses this implementation; it does not add another DLSS provider.

The running baseline reported `SuperSampling.Available=0`, feature init
`0xBAD00004`, and `LARP_DLSS_PATH unset`. No model DLL directory was installed.
Streamline likewise reported a missing `sl.interposer.dll`. A menu choice
could not repair these missing dependencies in an already initialized process.

Pinned NVIDIA DLLs were downloaded through the exact official VODKA 0.7
`get-runtimes.ps1` component manifest, with hash/publisher validation, into a
separate local directory. The launcher already forwards selected model and
Streamline directories before runtime creation. Streamline must initialize
before the swapchain; it includes the model directory in its NGX search paths.

The native F10 path gates DLSS on actual provider initialization and reports
successful NGX evaluation counts independently of requested state. Source logs
`DLSS: first frame evaluated` with input/output dimensions only after a real
successful evaluation. That log and a gameplay capture are required to certify
a mode. Merely loading an NVIDIA DLL is insufficient.

Modes implemented by the base: DLAA/native where supported, ultra quality,
quality, balanced, performance and ultra performance. Series S native mode has
upstream output/budget restrictions. Native with the game upscaler off is
distinct from DLAA. FG remains off for native/DLSS benchmark cohorts.

Streamline warning 39 (`eWarnOutOfVRAM`) is already treated as nonfatal by the
base when options/state succeed. No warning suppression or capability bypass
was added. DLSS SR works independently of FG; visibility flags never enable or
disable either provider. RTX 40/50 native FG capability is checked by Streamline.

NVIDIA components retain their separate publisher terms and on-demand installer;
they are not committed to source or silently relicensed as GPL. Local validation
can use the separately verified directories. No MFG unlocker is installed.
See `BUILD_VALIDATION.md` for exact initialized/evaluated/tested modes and limits.
