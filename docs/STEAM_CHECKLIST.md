# Insiculous Arcade Steam release checklist

Insiculous Arcade is the studio's first paid release. SteamPipe receives a native desktop build of
the collection. Packaging, the launch flow, supported operating systems, and the up-front price are
Phase J decisions. Valve's requirements below were checked on 2026-12-03.
[Phase J roadmap](../PROJECT_ROADMAP.md#phase-j--mobile-and-the-stores--outline-only)

## Release scope and account

- [ ] Set the included games, how players enter and return from each game, the launch platforms, and
  the up-front price. The paid release follows the Phase G re-skins, human asset cleanup, and the
  free releases described in the roadmap.
- [ ] Complete Steamworks onboarding with the publishing entity's agreement, identity, banking and
  tax information. Budget the Steam Direct fee of US$100 or local equivalent per app. Confirm that
  the release owner has Steamworks permissions to publish app changes and manage pricing.
  [Onboarding](https://partner.steamgames.com/doc/gettingstarted/onboarding) · [Steam Direct fee](https://partner.steamgames.com/doc/gettingstarted/appfee) · [Release permissions](https://partner.steamgames.com/doc/store/releasing)
- [ ] Record the app ID and the release dates allowed by Steamworks. Valve's current onboarding
  lists a 21-day wait after paying the app fee for the first few titles. Allow at least 14 days from
  publishing the approved Coming Soon page. Submit the store page for review at least seven days
  before it needs to go live.
  [Onboarding schedule](https://partner.steamgames.com/doc/gettingstarted/onboarding) · [Review and release order](https://partner.steamgames.com/doc/store/releasing)

## Native package and paid assets

- [ ] Stage the native release executable, its game data, runtime dependencies, and notices for the
  platforms being offered. Run the staged application from outside the source checkout and launch
  every included game. Existing standalone game binaries expect `assets/` beside the executable
  through `game_root!()`. Verify the Arcade's chosen launcher and layout resolve the correct assets
  for every game.
  [Engine asset root](../crates/engine_core/src/assets.rs) · [Steam platform setup](https://partner.steamgames.com/doc/store/application/platforms)
- [ ] Check the actual staged asset tree for every depot going to paid review. Use the working set's
  `deion_assets/scripts/check_no_ai_assets.sh` on each final asset tree. Keep the passing output
  with the build. The check flags `ai_*` files and files under `ai/`. Verify provenance for embedded
  assets and other files the path check cannot identify. The studio's paid-tier rule covers art and
  music, including MIDI and SoundFonts.
  [Phase J paid-release gates](../PROJECT_ROADMAP.md#phase-j--mobile-and-the-stores--outline-only)
- [ ] Put scores, achievements, settings and progress in writable per-user locations for the
  packaged platforms. Confirm they survive restart and an update through Steam. Test fresh profiles
  and any supported migration. If Steam Cloud is offered, test its configured save paths across two
  devices and exclude machine-specific settings.
  [Steam Cloud](https://partner.steamgames.com/doc/features/cloud)
- [ ] Test keyboard and controller from launch through game selection, pause, settings and exit.
  Check readable text, visible focus, audio, and save recovery on the advertised platforms. If Steam
  Deck support is planned, test the intended Windows/Proton or native Linux build on hardware,
  including controller glyphs, legibility and performance. Publish compatibility claims that match
  the tested build and Valve's rating.
  [Steam Deck compatibility criteria](https://partner.steamgames.com/doc/steamhardware/compat)

## SteamPipe and Steamworks

- [ ] Configure the Steam app's depots, install directory and launch options for each shipped OS.
  Check that the Developer Comp and store packages include the same release depots. Use the
  SteamPipe SDK tools and app/depot build definitions to upload the candidate. Record the source
  revision, App ID, Build ID and depot manifests for the tested candidate.
  [SteamPipe upload and setup](https://partner.steamgames.com/doc/sdk/uploading) · [Build review requirements](https://partner.steamgames.com/doc/store/review_process)
- [ ] Set the uploaded candidate live on a private beta branch. Use a tester account with the
  intended package access to install and launch through the Steam client on a clean machine. Test an
  update from the prior build where applicable. Keep the last approved Build ID for rollback and
  check save compatibility before returning to it.
  [Build branches and beta testing](https://partner.steamgames.com/doc/store/application/branches)
- [ ] Record which Steam features the release promises. The Steamworks runtime API is optional for
  distribution. If the Arcade adds achievements, Steam Input, or another integration, configure and
  verify each feature on the actual app ID. Package the applicable redistributable libraries and
  keep development-only `steam_appid.txt` out of the release depot.
  [Steamworks API setup](https://partner.steamgames.com/doc/sdk/api)

## Store page and review

- [ ] Prepare the short description, game roster, platform and system requirements, supported
  features and languages, tags and pricing. Complete the Content Survey using the actual
  player-facing release content and any required disclosures. Keep the store claims aligned with
  what a clean install can play.
  [Store review requirements](https://partner.steamgames.com/doc/store/review_process) · [Content Survey](https://partner.steamgames.com/doc/gettingstarted/contentsurvey)
- [ ] Deliver header, small, main and vertical store capsules, the required Library artwork, and
  client/community icons using Valve's current templates. Capture at least five 16:9 gameplay
  screenshots at 1920 × 1080 or larger. Upload a trailer marked as gameplay and make it visible
  after processing. Preview the media and check title legibility on the smallest capsule.
  [Artwork and templates](https://partner.steamgames.com/doc/store/assets) · [Store artwork rules](https://partner.steamgames.com/doc/store/assets/rules) · [Gameplay trailer requirements](https://partner.steamgames.com/doc/store/review_process)
- [ ] Submit Store Presence first and publish Coming Soon after approval. Put the tested candidate
  on the default branch for the separate Game Build review. Launch it from the Steam library for
  the required five-minute play check and give reviewers clear steps to reach every included game.
  Confirm the approved Build ID, store package and price before the release owner uses Release App.
  After release, install from the default branch with a player account and confirm the page and
  build agree.
  [Review process](https://partner.steamgames.com/doc/store/review_process) · [Release controls](https://partner.steamgames.com/doc/store/releasing)
