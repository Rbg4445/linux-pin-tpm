# Galeri

[Projeye dön](../README.tr.md)

52 görsel. Pencereler ve Plasma'nın kilit ekranı gerçektir, sahte bir kullanıcıyla bellekte çizilmiştir; GNOME'unki sanal makinedendir.

## Kilit ekranı

| Plasma'nın kilit ekranındaki PIN kutusu | PIN yazılırken |
|---|---|
| ![Plasma'nın kilit ekranındaki PIN kutusu](tr/lock-screen.webp) | ![PIN yazılırken](tr/lock-typing.webp) |

| Yanlış PIN | Engellendi, şifre isteniyor |
|---|---|
| ![Yanlış PIN](tr/lock-wrong.webp) | ![Engellendi, şifre isteniyor](tr/lock-blocked.webp) |

![GNOME'un kilit ekranı PIN veya şifre soruyor](en/gnome-lock.webp)

## Ayarlar ve rehber

| Kurulumdan sonraki rehber | Yalnızca siteler için rehber |
|---|---|
| ![Kurulumdan sonraki rehber](tr/window-guide.webp) | ![Yalnızca siteler için rehber](tr/window-sites.webp) |

| İlk PIN'i belirleme | PIN'in geçerli olduğu her yer için bir düğme |
|---|---|
| ![İlk PIN'i belirleme](tr/window-first.webp) | ![PIN'in geçerli olduğu her yer için bir düğme](tr/window-settings.webp) |

| PIN değiştirirken şu anki PIN yanlış girildi | Kolay tahmin edilen PIN kabul edilmez |
|---|---|
| ![PIN değiştirirken şu anki PIN yanlış girildi](tr/window-wrong.webp) | ![Kolay tahmin edilen PIN kabul edilmez](tr/window-weak.webp) |

| PIN'i silme, unutulduysa da | PIN şimdilik engelli |
|---|---|
| ![PIN'i silme, unutulduysa da](tr/window-forgot.webp) | ![PIN şimdilik engelli](tr/window-blocked.webp) |

| Passkey listesi | Güvenlik denetimi |
|---|---|
| ![Passkey listesi](tr/window-passkeys.webp) | ![Güvenlik denetimi](tr/window-check.webp) |

![Renkler, dil, boyut ve bildirimler](tr/window-look.webp)

## Passkey ve SSH

| Passkey oluşturma | Passkey kaydedildi |
|---|---|
| ![Passkey oluşturma](tr/passkey-create.webp) | ![Passkey kaydedildi](tr/passkey-saved.webp) |

| Giriş yapma | Yanlış PIN ve kalan deneme hakkı |
|---|---|
| ![Giriş yapma](tr/passkey-sign-in.webp) | ![Yanlış PIN ve kalan deneme hakkı](tr/passkey-wrong.webp) |

| Birden çok hesap | Eski bir PIN'e ait passkey |
|---|---|
| ![Birden çok hesap](tr/passkey-choose.webp) | ![Eski bir PIN'e ait passkey](tr/passkey-stale.webp) |

| SSH anahtarı oluşturma | Girişe veya imzaya izin verme |
|---|---|
| ![SSH anahtarı oluşturma](tr/ssh-create.webp) | ![Girişe veya imzaya izin verme](tr/ssh-use.webp) |

## Koyu tema

| Koyu temada ayarlar | Koyu temada rehber |
|---|---|
| ![Koyu temada ayarlar](tr/dark-settings.webp) | ![Koyu temada rehber](tr/dark-guide.webp) |

| Koyu temada giriş | Koyu temada SSH |
|---|---|
| ![Koyu temada giriş](tr/dark-passkey.webp) | ![Koyu temada SSH](tr/dark-ssh.webp) |

## İşleyiş

![Kilit ekranı, sudo: PIN'i yazarsın → PAM modülü: kimin, nereden sorduğuna bakar → PIN servisi: denemeleri sayar ve çipe sorar → TPM çipi: yalnızca doğru PIN ile imzalar](tr/how-it-works.svg)

![Site: passkey ister → Tarayıcı: sıradan bir güvenlik anahtarı görür → PIN penceresi: sitenin adını gösterir, PIN'i sorar → TPM çipi: yalnızca doğru PIN ile imzalar](tr/passkey-flow.svg)

![ssh, git commit -S: imza ister → OpenSSH: anahtarı ecdsa-sk olarak bulur → PIN penceresi: her girişte ve her imzada açılır → TPM çipi: yalnızca doğru PIN ile imzalar](tr/ssh-flow.svg)

![Engel ne kadar sürer? Her engel öncekinin iki katı sürer, en çok 24 saat. Doğru PIN girilince baştan başlar.](tr/block-times.svg)

![Yanlış bir PIN: Daha çipe sorulmadan sayılır.; Bir dakika sonra: Doğrusu girilmediyse masaüstünde bildirim çıkar.; Art arda beş yanlış: PIN her yerde birden engellenir: ekran, sudo, site.; Bu sırada: Şifren her zamanki gibi çalışır.](tr/wrong-pin.svg)

![KDE kilit ekranı: açık / değişmez; sudo: istersen açarsın / değişmez; Yönetici izni pencereleri: istersen açarsın / değişmez; Passkey, SSH, Git: istersen açarsın / açık; Şifren: çalışmaya devam eder / çalışmaya devam eder](tr/install-modes.svg)

![Durdurur: Tahmin etmeyi: 5 yanlış PIN'de engeller; Bilgisayarı olmadan diskten PIN okumayı; Başka bir hesabın PIN'ini denemesini; Passkey'lerini başka bilgisayarda kullanmayı. Durdurmaz: Kendi hesabına bulaşan zararlı programı; Diski şifresiz bir bilgisayarın çalınmasını; Zaten root olmuş birini; PIN'i yazarken seni izleyeni](tr/protects.svg)

![Son haklar hiç kullanılmaz. Çip, disk şifrelemesinin yanlış PIN'lerini de sayar. Örnek: 32 hak veren bir çip.](tr/attempts-kept.svg)

![Beş gerçek sistem, açıldı ve yeniden başlatıldı. madde 5 sanal makinede geçti: 110 / 110; dağıtım kapsayıcıda geçti: 7 / 7; gerçek bilgisayarda denendi: 2](tr/tried-systems.svg)

## Kısaca

| | |
|---|---|
| ![Bu çipe bağlı. PIN başka bilgisayarda hiçbir işe yaramaz. Diski kopyalayan onu da almış olmaz.](tr/card-chip.svg) | ![Şifre yerinde kalır. PIN'i boş geç veya şifreni doğrudan oraya yaz. PIN'e mahkûm değilsin.](tr/card-password.svg) |

| | |
|---|---|
| ![Beş deneme. Sonra PIN 5 dakika engellenir, her seferinde daha uzun. Yeniden başlatmak kaldırmaz.](tr/card-block.svg) | ![Yalnızca sana, yalnızca burada. PIN'ini başka hesap deneyemez. Bilgisayarına SSH ile girişte PIN hiç sorulmaz.](tr/card-here.svg) |

| | |
|---|---|
| ![Hiçbir yere yazılmaz. PIN Argon2id ile güçlendirilir, yalnızca bir kez kullanılır. Hiçbir dosyada bulunmaz.](tr/card-stored.svg) | ![Her yer için bir düğme. Kilit ekranı, sudo, yönetici pencereleri ve siteler için ayrı ayrı aç, istersen kapat.](tr/card-switch.svg) |

| | |
|---|---|
| ![Türkçe ve İngilizce. Pencereler, mesajlar ve kurulum sisteminin diline göre değişir.](tr/card-language.svg) | ![İncelemeye açık. Rust ile yazıldı. Testler her değişiklikten sonra sanal bir çiple gerçekten giriş yapar.](tr/card-open.svg) |

## Başlıklar

![PinGuin: Linux'a, TPM çipinin denetlediği bir PIN ile giriş yap](tr/hero.svg)

![Kararı çip verir. Doğru PIN, bir dosyayla eşleşme değil, TPM'in attığı imzadır.](tr/section-how.svg)

![Tek komutla kurulur, tek komutla kalkar. Şifren önce de, kurulurken de, sonra da çalışır.](tr/section-install.svg)

![Birkaç rakamla işine dön. PIN kutusu, Plasma'nın kendi kilit ekranının içindedir.](tr/section-lock.svg)

![Şifresiz siteler. Anahtar çipin içinde durur, onu yalnızca PIN'in uyandırır.](tr/section-passkeys.svg)

![Sunucular ve commit'ler için aynı anahtar. OpenSSH ve Git, onu donanım anahtarı gibi kullanır.](tr/section-ssh.svg)

![Neyi durdurur, neyi durdurmaz. Kendin fark etmeden önce biz söyleyelim.](tr/section-security.svg)

![Sistemine dokunmadan denenir. Her test kendi sanal TPM'ini getirir.](tr/section-tests.svg)

![Sayılarla proje. Bir program her gün yeniden sayar.](tr/section-numbers.svg)

![Başka bilgisayarlar aranıyor. Şimdiye kadar ikisinde denendi. Üçüncüsü seninki olabilir.](tr/section-join.svg)
