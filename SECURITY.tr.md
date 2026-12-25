# Tehdit modeli

[English](SECURITY.md)

## Kim neyi yapabilir?

| Kişi | Yapabildiği | Yapamaması gereken |
|---|---|---|
| Başka bir yerel kullanıcı | Sokete bağlanmak; kendi PIN'ini yanlış girerek TPM'in ortak sayacını doldurup herkesi bir süre şifreye düşürmek | Başkasının PIN'ini denemek, öğrenmek veya durumunu görmek |
| Kullanıcının hesabında çalışan program | PIN denemek: art arda 5 yanlışta engellenir | TPM'e doğrudan ulaşmak, PIN'i öğrenmeden `sudo` almak |
| Kullanıcının hesabına SSH ile giren kişi | Yukarıdaki satırla aynı. SSH'ta PIN sorulmaması kolaylıktır, aşılabilir | Yukarıdaki satırla aynı |
| TPM'in yerine geçen veya araya giren biri | PIN'i kullanılamaz yapmak | Yanlış PIN'i doğru göstermek, PIN'i öğrenmek |
| `root` | Her şey | - |

## Korunan kurallar

1. "PIN doğru" yanıtı yalnızca servisin seçtiği rastgele veriyi kayıtlı anahtar
   imzaladıysa verilir. İmzayı TPM değil servis kontrol eder.
2. Kayıtlı bir PIN varken hiçbir PIN, yenisi de olsa, kayıtlı TPM'den başkasına
   gönderilmez. TPM değiştiyse `root` önce PIN'i silmelidir (`remove`).
3. TPM'e PIN'in kendisi değil, Argon2id ile güçlendirilmiş hali gider.
4. Çağıranın kimliği çekirdekten alınır, istekten değil.
5. Yanlış deneme, TPM'e sorulmadan önce sayılır. 5 yanlıştan sonra kullanıcı 5
   dakika engellenir; her yeni engel iki kat uzar (en çok 24 saat).
6. Engeli süre, doğru PIN veya `root` kaldırır. Şifreyle giriş kaldırmaz.
7. PAM modülündeki her sorun şifreye düşer; modül hiçbir hatada izin vermez.
8. PIN, iş bitince servisin ve PAM modülünün belleğinde kalmaz. TPM kütüphanesi
   kendi kopyalarını silmediği için bu, servis dosyasındaki `GLIBC_TUNABLES`
   satırına bağlıdır; satırı kaldırmayın. KDE'nin kilit ekranı ise yazılanı kendi
   belleğinden silmez; şifre için de öyledir.
9. TPM bir passkey ile ancak aynı kullanıcının PIN'i girilince imza atar. `root`
   yeni PIN koyarak imza alamaz; bu, passkey'leri kullanılmaz yapar.
10. Kullanıcılar, klavye de oluşturabilen `/dev/uhid` dosyasını almaz.
    `linux-pin-tpm-uhid` herkese yalnızca bir güvenlik anahtarı oluşturur.

## Korumadıkları

- **Hesabında çalışan kötü amaçlı program.** Sahte bir PIN ekranı gösterebilir ve
  yerel oturum koşulunu aşabilir. Şifre için de aynısı geçerlidir. Doğru PIN
  sayacı sıfırladığı için, her girişin ardından birkaç deneme daha yapabilir;
  doğum günü gibi tahmin edilebilir PIN'ler seçmeyin.
- **Aynı kötü amaçlı program ve passkey.** İstediği site için PIN penceresini
  açabilir ya da taklit edebilir. PIN'i yazmadan önce site adına bakın. Hangi
  sitelerde passkey olduğu `~/.local/share/linux-pin-tpm` içinde okunabilir.
- **Aynı bilgisayardaki başkaları.** Sistem, güvenlik anahtarlarını ekran başındaki
  kullanıcıya verir. Kullanıcı değiştirince diğeri de anahtarınıza istek
  gönderebilir, ama PIN'iniz olmadan imza alamaz.
- **Şifresiz disk.** Diski söken biri dosyaları okuyabilir ve sistemi değiştirebilir.
- **Kayıt anı.** İlk PIN tanımlanırken TPM'in yerinde başka bir şey varsa
  anlaşılmaz.
- **`--insecure-swtpm`.** Bu makinedeki her program simülatöre bağlanıp içindeki
  sırları kopyalayabilir, yerine geçebilir. Yalnızca test içindir.
- **Kilitlenen hesap.** `passwd -l`, `sudo`'da PIN'i de durdurur. Kilit ekranı
  kullanıcı olarak çalıştığı için bunu göremez; zaten açık olan oturuma dönülür.
  `pam_faillock` PIN'i durdurmaz. Hesabı kapatırken ayrıca
  `linux-pin-tpm remove --uid NUMARA` kullanın.
- **Yarım kopyalanmış PAM modülü.** Kesik bir `.so` dosyası, onu yükleyen `sudo`'yu
  çökertebilir. `setup.sh` dosyayı önce başka adla yazar, sonra yerine koyar;
  elle kopyalarken siz de öyle yapın.
- **Silinip aynı numarayla açılan hesap.** Önce `linux-pin-tpm remove` ile PIN'i silin.

- **Servisi oyalayan yerel kullanıcı.** Servis kullanıcılara sırayla bakar ve PIN'i
  olanlara ayrı bağlantı ayırır; böylece kimse başkasının PIN'ini tamamen
  kapatamaz, ama birkaç saniye geciktirebilir. İşlemci de doluysa yanıt 5 saniyeyi
  aşabilir; o zaman şifre sorulur.

## Bilinen kütüphane uyarıları

- **`crypto-bigint` 0.5.5, RUSTSEC-2026-0387.** Gizli sayılarla yapılan işlemlerin
  süresi bilgi sızdırabilir. Burada yalnızca imza kontrolünde, açık anahtarla
  kullanılır; gizli anahtar TPM'den çıkmaz. Yamalı sürüm Rust 1.87 ister,
  Debian 13'te 1.85 var. `p256` 0.14'e geçince kapanacak.
