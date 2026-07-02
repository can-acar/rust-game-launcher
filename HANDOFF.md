# HANDOFF — oturum devir belgesi

> Bu dosya repoyla birlikte taşınır. Başka bir makinede bu projeye devam ederken
> **önce bunu, sonra `README.md`'yi** oku. Yerel `~/.claude` hafızası ve plan
> dosyaları makineye özeldir ve **bu makineden dışarı çıkmaz** — kalıcı bağlam
> yalnızca burada ve kodda yaşar.

Son güncelleme: 2026-07-02 · Branch: `main` · Remote:
`https://github.com/can-acar/rust-game-launcher.git`

## Proje nedir

`wgh` — macOS Apple Silicon'da Windows oyunlarını **Wine + DXVK/DXMT (+ opsiyonel
GPTK)** orkestra ederek çalıştıran, açık kaynak, yerel dağıtılabilir bir
**launcher/orkestratör**. Çeviri motoru yeniden yazılmaz; bottle (Wine prefix),
runner, backend ve sync modlarını yönetir, Apple Silicon GPU belleğini ayarlar ve
oyunu doğru ortamla başlatır. Mimari detay için `README.md`.

### Crate düzeni (Cargo workspace)
- `core/` — `wgh-core`: saf çekirdek (bottle/runner/backend/profile/run/prepare/perf/sysenv), UI-bağımsız, birim testli.
- `setup/` — `wgh-setup`: kirli kenar — Homebrew + GitHub indirme/çıkarma (Wine, DXVK, DXMT).
- `cli/` — `wgh`: `wgh-core` üstünde ince clap ön yüzü.
- `gui/` — `wgh-gui`: aynı çekirdek üstünde native egui/eframe masaüstü uygulaması.

Mimari desen: **functional core / imperative shell**.

## Snapshot durumu (bu commit)
- `cargo test` → **19 test geçiyor** (6 suite).
- Önceki doğrulamalar: `cargo clippy -D warnings` temiz, `cargo fmt --check` temiz.
- Tamamlanan eksenler: çalıştırma (bottle/runner/backend + run/install/import/steam),
  uçtan-uca enablement (wineboot init + DXVK/DXMT DLL kurulumu), otomatik kurulum
  (Wine brew + DXVK/DXMT GitHub latest-release), performans (`SyncMode`
  auto/msync/server + `iogpu.wired_limit_mb` + Metal HUD), dağıtım (CI `ci.yml` +
  `release.yml`, `scripts/bundle-app.sh` → `.app`, `Formula/wgh.rb` şablonu),
  imzalama scriptleri (`scripts/sign-notarize.sh`, `scripts/verify-signature.sh`).

## ŞU ANKİ AKTİF İŞ — CS 1.6 uçtan-uca test

Amaç: launcher'ı gerçek bir oyunla (Counter-Strike 1.6) uçtan-uca doğrulamak.
Bu, birim testlerin yakalayamadığı gerçek hataları ortaya çıkardı (ve düzeltildi):
`--no-quarantine` brew bayrağı ve Mono/Gecko prompt dialogları.

### Ortam (bu makinede)
- Wine 11.0 (x86_64, Rosetta ile) → `/opt/homebrew/bin/wine`. `wine64` yok; 32-bit
  yolu WoW64 üstünden çalışıyor.
- GPU: Apple M5, MoltenVK/Metal ayakta.
- Bottle: **`cs16`** (`--backend none` ile oluşturuldu — GoldSrc/OpenGL oyunu,
  DirectX çevirisi gereksiz). Prefix başarıyla init edildi: system32 (~800 DLL) +
  syswow64 mevcut → 32-bit hazır. Konumu için: `wgh bottle list`.
- Oyun dosyaları: `/Users/canacar/game/` → `CS16_Setup.exe` (214MB, Inno Setup
  installer), `cstrike2025.exe` (156MB, alternatif repack).

### AÇIK BLOKER
`CS16_Setup.exe` çalıştırılınca Inno Setup hatası:
`Runtime Error (at -1:0): Cannot Import dll:...\is-XXXX.tmp\ISSkinU.dll`

Sebep: **ISSkin** — Inno Setup sihirbazına kozmetik "tema" giydiren eklenti; Wine 11
onun kullandığı API'yi tam desteklemiyor. CS 1.6 ile veya launcher'la ilgisi yok,
salt paketleme kaynaklı bilinen bir Wine uyumsuzluğu.

### SIRADAKİ KOMUT (bloker'ı aş)
Sessiz mod sihirbaz UI'ını hiç kurmaz → ISSkin yüklenmez → hata yok. `install`
komutu henüz installer'a bayrak geçirmiyor; `run` ise `--`'dan sonrasını exe'ye
iletir, o yüzden:

```sh
cargo run -p wgh -- run cs16 /Users/canacar/game/CS16_Setup.exe -- /VERYSILENT
```

- UI çıkmaz; birkaç saniye/dakika sonra sessizce biter. `err/fixme` normaldir.
- Başarısız olursa: `/SILENT` dene, ya da `cstrike2025.exe`'ye geç.
- Uyarı: `/VERYSILENT` tüm varsayılanları kabul eder → repack'te paketlenmiş ekstra
  bir şey varsa sessizce kurulabilir (ama Wine bottle içinde izole).

### Kurulumdan sonra
1. `hl.exe`'yi bottle içinde bul: `find "<bottle-prefix>/drive_c" -iname hl.exe`.
2. Çalıştır: `cargo run -p wgh -- run cs16 "<...>/hl.exe" -- -game cstrike -windowed -gl`.
3. Gerçek dünya boşluklarını `prepare` modülüne **uyumluluk tarifi** olarak besle
   (ör. ISSkin için silent-installer recipe, gerekirse winetricks/registry shim).

## SONRAKİ YÖN — Developer ID imzalama & notarization

Kod tarafı hazır (`scripts/sign-notarize.sh` + `scripts/verify-signature.sh`,
`bash -n` temiz; README "Signing & notarization" bölümü). Üretilen `.app`/`.dmg`
şu an **imzasız**. Yerel akış:

1. **Önkoşul (kullanıcı):** ücretli **Apple Developer Program** + "Developer ID
   Application" sertifikası. Ücretsiz hesap Developer ID üretemez.
   `security find-identity -v -p codesigning` → "Developer ID Application: NAME (TEAMID)".
2. **Tek sefer:** `xcrun notarytool store-credentials wgh-notary --apple-id
   can.acar@windowslive.com --team-id TEAMID --password <app-specific-password>`
   (şifre appleid.apple.com'dan; **asla repoya/scripte girmez**, sadece Keychain'de).
3. **Akış:**
   ```sh
   bash scripts/bundle-app.sh
   WGH_SIGN_IDENTITY="Developer ID Application: NAME (TEAMID)" bash scripts/sign-notarize.sh
   bash scripts/verify-signature.sh
   ```
4. **Doğrulama:** `spctl --assess` → `accepted, source=Notarized Developer ID`;
   `stapler validate` → "worked". İmzalı `.dmg`'yi temiz bir Mac'te aç → Gatekeeper
   uyarısız açılmalı.

Sonrası: `Formula/wgh.rb` şablonuna gerçek `url`/`sha256` doldur → `homebrew-wgh`
tap'ine push → `brew install can-acar/wgh/wgh`.

## Başka makinede sıfırdan devam adımları
```sh
git clone https://github.com/can-acar/rust-game-launcher.git
cd rust-game-launcher
cargo build --release --workspace
cargo test                 # 19 test yeşil olmalı
cargo run -p wgh -- doctor # ortam kontrolü (Wine vb.)
# Wine yoksa: cargo run -p wgh -- setup wine   (ya da: brew install --cask wine-stable)
```

## Lisans/kısıt notları
- GPTK/D3DMetal Apple lisansı gereği **dağıtılamaz** → varsayılan açık zincir
  (Wine + DXVK/DXMT); GPTK yalnızca kullanıcı-indirir opsiyonel runner
  (`--runner gptk --runner-path <dir>`).
- Kernel-seviye anti-cheat (rekabetçi çok oyunculu) Wine/GPTK altında genelde çalışmaz.
- Kod kuralı: yeni **kod yorumu eklenmez** (açıklamalar sohbette/dokümanda).
