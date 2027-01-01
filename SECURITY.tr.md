# Tehdit modeli

[English](SECURITY.md)

## Kim neyi yapabilir?

| Kişi | Yapabildiği | Yapamaması gereken |
|---|---|---|
| Başka bir yerel kullanıcı | Sokete bağlanmak; kendi PIN'ini yanlış girerek TPM'in ortak sayacını doldurup, buna devam ettiği sürece herkesi şifreye düşürmek | Başkasının PIN'ini denemek, öğrenmek veya durumunu görmek |
| Kullanıcının hesabında çalışan program | PIN denemek: art arda 5 yanlışta engellenir | TPM'e doğrudan ulaşmak, PIN'i öğrenmeden `sudo` almak |
| Kullanıcının hesabına SSH ile giren kişi | Yukarıdaki satırla aynı. SSH'ta PIN sorulmaması kolaylıktır, aşılabilir | Yukarıdaki satırla aynı |
| TPM'in yerine geçen veya araya giren biri | PIN'i kullanılamaz yapmak | Yanlış PIN'i doğru göstermek, PIN'i öğrenmek, TPM'e PIN'in yazıldığı işten başkasını imzalatmak |
| `root` | Her şey | - |

## Korunan kurallar

1. "PIN doğru" yanıtı yalnızca servisin seçtiği rastgele veriyi kayıtlı anahtar
   imzaladıysa verilir. İmzayı TPM değil servis kontrol eder.
2. Kayıtlı bir PIN varken hiçbir PIN, yenisi de olsa, kayıtlı TPM'den başkasına
   gönderilmez. TPM değiştiyse `root` önce PIN'i silmelidir (`remove`).
3. TPM'e PIN'in kendisi değil, Argon2id ile güçlendirilmiş hali gider.
4. Çağıranın kimliği çekirdekten alınır, istekten değil. polkit'in yardımcısı root
   olarak çalışır ve isteyeni değil, şifresi istenen kullanıcıyı bildirir; orada PAM
   modülü bağlantının öbür ucunda kimin olduğuna kendisi bakar.
   GDM de root olarak çalışır ve kimin istediğini bildirmez. Orada PIN yalnızca, GDM'in
   sorduğu ekranda o kullanıcının açık oturumu görünürken sorulur.
5. Yanlış deneme, TPM'e sorulmadan önce sayılır. 5 yanlıştan sonra kullanıcı 5
   dakika engellenir; her yeni engel iki kat uzar (en çok 24 saat).
   Bilgisayarın saatini ileri almak, yeniden başlatılmadıkça engeli bitirmez.
6. Engeli süre, doğru PIN veya `root` kaldırır. Şifreyle giriş kaldırmaz.
7. PAM modülündeki her sorun şifreye düşer; modül hiçbir hatada izin vermez.
8. PIN, iş bitince servisin ve PAM modülünün belleğinde kalmaz. TPM kütüphanesi
   kendi kopyalarını silmediği için bu, servis dosyasındaki `GLIBC_TUNABLES`
   satırına bağlıdır; satırı kaldırmayın. KDE'nin kilit ekranı ise yazılanı kendi
   belleğinden silmez, passkey penceresi de kapanana kadar silmez; şifre için de
   öyledir.
9. TPM bir passkey ile ancak aynı kullanıcının PIN'i girilince imza atar. `root`
   yeni PIN koyarak imza alamaz; bu, passkey'leri kullanılmaz yapar.
10. Kullanıcılar, klavye de oluşturabilen `/dev/uhid` dosyasını almaz.
    `linux-pin-tpm-uhid` yalnızca bir güvenlik anahtarı oluşturur, onu da yalnızca
    PIN'i olan ve ekran başında oturan kullanıcıya. Sistem her güvenlik anahtarını o
    kişinin tarayıcısına verdiği için başkaları anahtar ekleyememelidir: sahibi oturumu
    kapatınca veya ekrana başkası geçince anahtar hemen kaldırılır.

## Korumadıkları

`./setup.sh check` (kurulduktan sonra `linux-pin-tpm-setup check`) bunların bir kısmını
bilgisayarınızda arar: şifresiz disk, başkalarının değiştirebildiği dosyalar, her yerde aynı
PIN ve PIN'in atladığı ikinci doğrulama. Hiçbir şeyi değiştirmez, kötü yazılım da bulamaz.

- **Hesabında çalışan kötü amaçlı program.** Sahte bir PIN ekranı gösterebilir ve
  yerel oturum koşulunu aşabilir. Şifre için de aynısı geçerlidir. Doğru PIN
  sayacı sıfırladığı için, her girişin ardından birkaç deneme daha yapabilir;
  doğum günü gibi tahmin edilebilir PIN'ler seçmeyin. `linux-pin-tpm-watch`'ın
  gösterdiği yanlış PIN bildirimini de gizleyebilir, örneğin ayarlar penceresinin
  tercihlerinizi tuttuğu `~/.config/linux-pin-tpm.ini` içinde kapatarak.
- **`sudo` ve siteler için tek PIN.** Böyle bir program passkey penceresinin nasıl
  başlatıldığını da değiştirip bir site için yazdığınız PIN'i okuyabilir. PIN'i
  `sudo`'da da kullanıyorsanız `root` olabilir. PIN ayarları penceresi de aynı
  yolla taklit edilebilir. Bunların hepsi yönetici izni pencereleri (`admin`) için de
  geçerlidir. Bunu istemiyorsanız PinGuin ayarlarından bir yönetici PIN'i belirleyin:
  orada artık yalnızca o geçerli olur, normal PIN olmaz. Kötü amaçlı program onu da
  yazarken görürse, örneğin bir terminalde, bunun faydası kalmaz. İkisinden birini
  sonradan ötekiyle aynı rakamlara çevirirseniz bu fark edilmez. Ya da PIN'i yalnızca
  birinde kullanın: `./setup.sh disable sudo`.
- **Yeni sürüm sorusu.** `linux-pin-tpm-watch` günde bir kez GitHub'a en yeni sürümün
  numarasını sorar ve yalnızca haber verir. GitHub bilgisayarınızın adresini ve orada
  birinin PinGuin kullandığını öğrenir. Ayarlarda, Hakkında bölümünden kapatılır.
  Servis ve PAM modülü ağı hiç kullanmaz.
- **Bilgisayara girildiyse şifre değiştirmek yetmez.** PIN geçerli kalır. Her hesap
  için `sudo linux-pin-tpm remove --uid NUMARA` da çalıştırın; passkey'leri ve SSH
  anahtarlarını da sitelerden ve sunuculardan kaldırın. En önemlisi budur: `root` olup
  dosyaları kopyalamış biri, burada ne değiştirirseniz değiştirin, eski PIN ile onları
  bu bilgisayarda kullanabilir. Servis, PIN'i kimin koyduğunu
  ve sildiğini günlüğe yazar.
- **Yazabildiğiniz bir klasörden kurmak.** Hesabınızdaki kötü amaçlı program,
  `sudo` ile kurmanızdan önce `setup.sh` dosyasını veya derlenen programları
  değiştirebilir.
- **Aynı kötü amaçlı program ve passkey.** İstediği site için PIN penceresini
  açabilir ya da taklit edebilir. PIN'i yazmadan önce site adına bakın.
  Program aynı siteyi tarayıcınızdan hemen önce isterse bu da yetmez: PIN'iniz sizin
  değil onun girişini imzalar. Donanım anahtarlarında da böyledir. Hangi
  sitelerde passkey olduğu `~/.local/share/linux-pin-tpm` içinde okunabilir.
- **Sessizce soran siteler.** Passkey'iniz olan bir site, donanım anahtarlarında olduğu
  gibi, pencere açılmadan bu bilgisayarda passkey'i olduğunu öğrenebilir.
- **Diski şifresiz bir bilgisayarın çalınması.** Hırsız bilgisayarı başka bir sistemle
  açıp PIN'leri doğrudan TPM'de deneyebilir; servis ve 5 deneme sınırı orada yoktur.
  TPM'in kilit şifresi boşsa, ki genellikle öyledir, TPM'in kendi sınırı da durdurmaz:
  `root` olan herkes sayacı sıfırlayabilir. 6 haneli bir PIN böyle bulunabilir ve
  passkey'ler ile SSH anahtarları o bilgisayarda kullanılabilir. Diski şifreleyin.
  Şifrelemiyorsanız rastgele 12 hane kullanın ve bilgisayar kaybolursa passkey'leri
  sitelerden kaldırın. Bilgisayar olmadan yalnızca disk PIN'i ele vermez, sadece hangi
  sitelerde passkey olduğunu gösterir.
  PIN'in anahtarı açılış bütünlüğüne (PCR) bağlı değildir; TPM değiştirilmiş bir
  sistemi ayırt etmez.
- **Kayıt anı.** İlk PIN tanımlanırken TPM'in yerinde başka bir şey varsa
  anlaşılmaz.
- **`--insecure-swtpm`.** Bu makinedeki her program simülatöre bağlanıp içindeki
  sırları kopyalayabilir, yerine geçebilir. Yalnızca test içindir.
- **Aynı PAM dosyasındaki başka koşullar.** Doğru PIN tek başına yeter. `pam_u2f` gibi
  ikinci bir adım veya `pam_wheel` gibi bir kural eklediyseniz PIN onu atlar.
  `setup.sh enable` orada bulduğu modülleri yazar, ama başka dosyadan eklenenlere bakmaz.
- **SELinux'lu GNOME.** `setup.sh enable gnome`, GDM'in servise ulaşması için gereken bir
  kural ekler. Bu kural GDM'e yalnızca bu servise değil, kendine ait SELinux kuralı olmayan
  bütün sistem servislerine bağlanma izni verir. `disable gnome` kuralı siler.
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
