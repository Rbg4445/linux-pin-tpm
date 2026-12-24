# Tehdit modeli

## Kim neyi yapabilir?

| Kişi | Yapabildiği | Yapamaması gereken |
|---|---|---|
| Başka bir yerel kullanıcı | Sokete bağlanmak, `su` çalıştırmak, boş portları dinlemek | Başkasının PIN'ini denemek, engellemek veya durumunu görmek |
| Kullanıcının hesabında çalışan program | 5 yanlış PIN denemek, böylece PIN'i engellemek | PIN'i öğrenmeden `sudo` almak |
| Uzaktan bağlanan kişi (SSH) | Şifreyle giriş | PIN kullanmak |
| TPM'in yerine geçen veya araya giren biri | PIN'i kullanılamaz yapmak | Yanlış PIN'i doğru göstermek |
| `root` | Her şey | - |

## Korunan kurallar

1. "PIN doğru" yanıtı yalnızca servisin seçtiği rastgele veriyi kayıtlı anahtar
   imzaladıysa verilir. İmzayı TPM değil servis kontrol eder.
2. PIN, anahtarın üretildiği TPM'den başkasına gönderilmez.
3. Çağıranın kimliği çekirdekten alınır, istekten değil.
4. Yanlış deneme, TPM'e sorulmadan önce sayılır.
5. PAM modülündeki her sorun şifreye düşer; modül hiçbir hatada izin vermez.
6. Engeli yalnızca başarılı bir kimlik doğrulaması veya `root` kaldırır.

## Korumadıkları

- **Hesabında çalışan kötü amaçlı program.** Sahte bir PIN ekranı gösterebilir ve
  yerel oturum koşulunu aşabilir. Şifre için de aynısı geçerlidir.
- **Şifresiz disk.** Diski söken biri dosyaları okuyabilir ve sistemi değiştirebilir.
- **Kayıt anı.** İlk PIN tanımlanırken TPM'in yerinde başka bir şey varsa
  anlaşılmaz.
- **`swtpm`.** Simülatördür, donanım koruması vermez. Gerçek girişte kullanmayın.
- **Silinip aynı numarayla açılan hesap.** Eski PIN dosyası elle silinmelidir.
