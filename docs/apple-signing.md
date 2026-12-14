# Apple signing, TestFlight and notarization

AVIDES builds its iPad app and its macOS app in CI. Once the Apple secrets below are set in the
repository, the iPad app goes to TestFlight and the macOS dmg is signed and notarized with no
Mac involved. Without the secrets the workflows do nothing (iPad) or ship an ad-hoc signed app (macOS).

## What each workflow does

- **iPad TestFlight** (`.github/workflows/ios-testflight.yml`): runs on every `v*` tag and by hand
  (Actions, "iPad TestFlight", Run workflow). It builds the device library, archives with
  cloud-managed signing (Xcode creates and uses the distribution certificate and provisioning
  profile through the App Store Connect API key) and uploads the build to TestFlight. The build
  number is the workflow run number; the version comes from `Cargo.toml`.
- **Release** (`.github/workflows/release.yml`): signs the macOS app inside-out with the hardened
  runtime, signs the dmg, then notarizes and staples it with `notarytool`.

## One-time setup (Apple Developer account holder)

1. **API key.** App Store Connect, Users and Access, Integrations, App Store Connect API, generate a
   key with the **Admin** role. Note the *Issuer ID* and *Key ID*, and download the `.p8` file
   (it can be downloaded once).
2. **Team ID.** developer.apple.com, Account, Membership details, *Team ID* (ten characters).
3. **App identifier and record** (iPad only).
   Certificates, Identifiers & Profiles, Identifiers, add an *App ID* with the explicit bundle ID
   `io.github.bennygodwinm.aircraftdesigner`. Then App Store Connect, Apps, New App: platform iOS,
   name AVIDES, that bundle ID, any SKU.
4. **Repository secrets** (Settings, Secrets and variables, Actions):
   - `APPLE_API_KEY_P8`: the whole text of the `.p8` file, including the BEGIN and END lines
   - `APPLE_API_KEY_ID`, `APPLE_API_ISSUER_ID`, `APPLE_TEAM_ID`
5. **TestFlight tester.** App Store Connect, the app, TestFlight, Internal Testing: add your Apple ID,
   then install the *TestFlight* app on the iPad. The first build takes 10 to 30 minutes to process.

## macOS Developer ID certificate (without a Mac)

Only the Account Holder can create a *Developer ID Application* certificate. On Windows, in Git Bash:

```bash
openssl req -new -newkey rsa:2048 -nodes -keyout avides.key -out avides.csr \
  -subj "/emailAddress=YOUR_EMAIL/CN=AVIDES/C=US"
```

Upload `avides.csr` at Certificates, Identifiers & Profiles, Certificates, add, *Developer ID
Application*, and download the `.cer`. Then:

```bash
openssl x509 -inform DER -in developerID_application.cer -out cert.pem
openssl pkcs12 -export -inkey avides.key -in cert.pem -out avides.p12 -password pass:CHOOSE_A_PASSWORD \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1
base64 -w0 avides.p12 > avides.p12.b64
```

Add `MACOS_CERT_P12_BASE64` (contents of `avides.p12.b64`) and `MACOS_CERT_PASSWORD` as secrets.
The signing identity is read from the certificate. Notarization uses the same API key secrets as the iPad
workflow. (Alternatively set `APPLE_ID`, `APPLE_TEAM_ID` and an app-specific `APPLE_APP_PASSWORD`.)
Keep `avides.key` and `avides.p12` private and delete them once the secrets are saved.
