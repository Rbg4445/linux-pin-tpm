# PinGuin

![PinGuin: Linux'a, TPM çipinin denetlediği bir PIN ile giriş yap](docs/tr/hero.svg)

[English](README.md)

[![Testler](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml)
[![son commit](https://img.shields.io/github/last-commit/Rbg4445/linux-pin-tpm?label=son%20commit&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/commits/main)
[![yıldız](https://img.shields.io/github/stars/Rbg4445/linux-pin-tpm?style=flat&label=y%C4%B1ld%C4%B1z&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/stargazers)
[![açık konu](https://img.shields.io/github/issues/Rbg4445/linux-pin-tpm?label=a%C3%A7%C4%B1k%20konu&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/issues)

PIN + penguen. Linux'ta Windows Hello gibi PIN ile giriş: PIN'i bilgisayarındaki TPM 2.0 çipi
doğrular, şifren yedekte kalır. Komutların ve dosyaların adı, projenin ilk adı olan
`linux-pin-tpm` olarak kaldı.

| | |
|---|---|
| ![Bu çipe bağlı. PIN başka bilgisayarda hiçbir işe yaramaz. Diski kopyalayan onu da almış olmaz.](docs/tr/card-chip.svg) | ![Şifre yerinde kalır. PIN'i boş geç veya şifreni doğrudan oraya yaz. PIN'e mahkûm değilsin.](docs/tr/card-password.svg) |
| ![Beş deneme. Sonra PIN 5 dakika engellenir, her seferinde daha uzun. Yeniden başlatmak kaldırmaz.](docs/tr/card-block.svg) | ![Yalnızca sana, yalnızca burada. PIN'ini başka hesap deneyemez. Bilgisayarına SSH ile girişte PIN hiç sorulmaz.](docs/tr/card-here.svg) |
| ![Hiçbir yere yazılmaz. PIN Argon2id ile güçlendirilir, yalnızca bir kez kullanılır. Hiçbir dosyada bulunmaz.](docs/tr/card-stored.svg) | ![Her yer için bir düğme. Kilit ekranı, sudo, yönetici pencereleri ve siteler için ayrı ayrı aç, istersen kapat.](docs/tr/card-switch.svg) |
| ![Türkçe ve İngilizce. Pencereler, mesajlar ve kurulum sisteminin diline göre değişir.](docs/tr/card-language.svg) | ![İncelemeye açık. Rust ile yazıldı. Testler her değişiklikten sonra sanal bir çiple gerçekten giriş yapar.](docs/tr/card-open.svg) |

52 görselin hepsi: [galeri](docs/galeri.md)

> [!WARNING]
> **Deneysel bir projedir. Şifreyle girişi kapatmayın.** Gerçek TPM çipinde
> şimdilik [bizim tek bir bilgisayarımızda denendi, bir kullanıcı da ikincisini bildirdi](#gerçek-çipte-deneme). KDE kilit ekranındaki PIN
> kutusu yalnızca Plasma 6.8.4 ile, GNOME kilit ekranı yalnızca sanal makinelerde denendi. Kod
> Claude (yapay zekâ) yardımıyla yazıldı, bağımsız bir uzman henüz incelemedi.
>
> **Kullanmak kendi sorumluluğunuzdadır.** Hiçbir garanti verilmez. Veri kaybı,
> hesabınıza girememe veya hesabınıza izinsiz girilmesi gibi zararlardan,
> yasaların izin verdiği ölçüde, geliştiriciler sorumlu değildir. Ayrıntı:
> [lisans](#lisans).

## Kilit ekranında

![Birkaç rakamla işine dön. PIN kutusu, Plasma'nın kendi kilit ekranının içindedir.](docs/tr/section-lock.svg)

![Plasma'nın kilit ekranındaki PIN kutusu](docs/tr/lock-screen.webp)

| PIN yazılırken | Yanlış PIN | Engellendi, şifre isteniyor |
|---|---|---|
| ![PIN yazılırken](docs/tr/lock-typing.webp) | ![Yanlış PIN](docs/tr/lock-wrong.webp) | ![Engellendi, şifre isteniyor](docs/tr/lock-blocked.webp) |

<sub>Plasma'nın kendi kilit ekranı, sahte bir kullanıcıyla bellekte çizilmiştir.</sub>

**GNOME (yeni):** `./setup.sh enable gnome` ile GNOME'un kendi kilit ekranı PIN sorar. Şifre de
orada çalışır. PIN yalnızca size ait, o ekranda zaten açık olan oturumun kilidini açar;
bilgisayar açılırken veya kullanıcı değiştirirken yine şifre gerekir.

![GNOME'un kilit ekranı PIN veya şifre soruyor](docs/en/gnome-lock.webp)

<sub>Ubuntu 26.04'te GNOME 50, sanal TPM'li bir sanal makinede. Gerçek bir bilgisayarda deneyen henüz olmadı.</sub>

## Nasıl çalışır?

![Kararı çip verir. Doğru PIN, bir dosyayla eşleşme değil, TPM'in attığı imzadır.](docs/tr/section-how.svg)

![Kilit ekranı, sudo: PIN'i yazarsın → PAM modülü: kimin, nereden sorduğuna bakar → PIN servisi: denemeleri sayar ve çipe sorar → TPM çipi: yalnızca doğru PIN ile imzalar](docs/tr/how-it-works.svg)

- PIN diske yazılmaz ve TPM'e olduğu gibi gitmez, önce Argon2id ile
  güçlendirilir. Doğru PIN ile TPM rastgele bir veriyi imzalar, servis
  imzayı kendisi kontrol eder.
- `123456` gibi kolay PIN'ler kabul edilmez.
- Herkes yalnızca kendi PIN'ini deneyebilir. İlk PIN'i `root` tanımlar,
  değiştirmek için eski PIN gerekir.
- Art arda 5 yanlış PIN'den sonra kullanıcı 5 dakika engellenir. Her yeni engel iki
  kat uzar; süre dolmadan yalnızca `root` kaldırabilir.
- Yanlış PIN'i bir dakika içinde doğrusu izlemezse masaüstünde bildirim çıkar.
- TPM'in deneme sayacı LUKS veya BitLocker PIN'leriyle ortaktır. Servis bu
  yüzden TPM haklarının son çeyreğini hiç kullanmaz.
- PAM modülü yalnızca bilgisayarın başında açık oturumu olan kullanıcıya PIN
  sorar. SSH'ta, `su` ile ve ilk girişte şifre istenir.
- PIN yerine şifre yazılabilir; boş bırakılırsa şifreye geçilir.
- İstemci 5 saniyede yanıt alamazsa vazgeçer. Takılan servis kendini kapatır,
  systemd yeniden başlatır.

![Yanlış bir PIN: Daha çipe sorulmadan sayılır.; Bir dakika sonra: Doğrusu girilmediyse masaüstünde bildirim çıkar.; Art arda beş yanlış: PIN her yerde birden engellenir: ekran, sudo, site.; Bu sırada: Şifren her zamanki gibi çalışır.](docs/tr/wrong-pin.svg)

![Engel ne kadar sürer? Her engel öncekinin iki katı sürer, en çok 24 saat. Doğru PIN girilince baştan başlar.](docs/tr/block-times.svg)

![Son haklar hiç kullanılmaz. Çip, disk şifrelemesinin yanlış PIN'lerini de sayar. Örnek: 32 hak veren bir çip.](docs/tr/attempts-kept.svg)

## Kurulum

![Tek komutla kurulur, tek komutla kalkar. Şifren önce de, kurulurken de, sonra da çalışır.](docs/tr/section-install.svg)

![KDE kilit ekranı: açık / değişmez; sudo: istersen açarsın / değişmez; Yönetici izni pencereleri: istersen açarsın / değişmez; Passkey, SSH, Git: istersen açarsın / açık; Şifren: çalışmaya devam eder / çalışmaya devam eder](docs/tr/install-modes.svg)

**Hazır paketler** Debian 13, Ubuntu 26.04, Fedora ve openSUSE için
[sürüm sayfasında](https://github.com/Rbg4445/linux-pin-tpm/releases/latest), kurma
komutlarıyla birlikte. TPM 2.0 gerekir. Paket kendiliğinden hiçbir şeyi açmaz:

    linux-pin-tpm-setup install         # PIN'iniz ve KDE kilit ekranı
    linux-pin-tpm-setup enable gnome    # KDE yerine GNOME kullananlar için: kilit ekranı

**Kaynaktan**, systemd ve Rust 1.85 olan her dağıtımda: depoyu indirip içinde:

    ./setup.sh packages      # dağıtımınızda gerekenleri kuran komutu yazar
    ./setup.sh install       # derler, kurar, PIN belirletir, KDE kilit ekranında açar
    ./setup.sh enable sudo   # isterseniz sudo'da da
    ./setup.sh enable gnome  # KDE yerine GNOME kullananlar için: kilit ekranı
    ./setup.sh enable admin  # masaüstünün yönetici izni pencerelerinde de (polkit)
    ./setup.sh status
    ./setup.sh check         # PIN'i zayıflatan şeyleri arar, örneğin şifresiz disk
    ./setup.sh report        # hata bildirirken yapıştırılacak bilgiler
    ./setup.sh uninstall     # her şeyi geri alır, PIN'leri siler

Qt 6 ve geliştirme dosyaları varsa kurulum, ilk PIN'inizi belirleten kısa bir
rehberle biter. Qt yoksa PIN'i terminal sorar.

Ayarlar, uygulama menüsündeki "PinGuin" içindedir: PIN'i değiştirme ve silme,
yalnızca `sudo` ve yönetici pencereleri için ikinci bir PIN, PIN'in
geçerli olduğu her yer için bir düğme, passkey listesi, güvenlik denetimi, renkler,
dil, boyut ve bildirimler. Yeni sürüm çıkınca da haber verir.

| Kurulumdan sonraki rehber | PIN'in geçerli olduğu her yer için bir düğme |
|---|---|
| ![Kurulumdan sonraki rehber](docs/tr/window-guide.webp) | ![PIN'in geçerli olduğu her yer için bir düğme](docs/tr/window-settings.webp) |

| Passkey'leriniz, her birinin yanında silme düğmesi | Bu bilgisayarda PIN'i zayıflatan şeyler |
|---|---|
| ![Passkey'leriniz, her birinin yanında silme düğmesi](docs/tr/window-passkeys.webp) | ![Bu bilgisayarda PIN'i zayıflatan şeyler](docs/tr/window-check.webp) |

<details>
<summary><b>Diğer pencereler: ilk PIN, hatalar, koyu tema</b></summary>

| İlk PIN'i belirleme | Yalnızca siteler için rehber |
|---|---|
| ![İlk PIN'i belirleme](docs/tr/window-first.webp) | ![Yalnızca siteler için rehber](docs/tr/window-sites.webp) |

| PIN değiştirirken şu anki PIN yanlış girildi | Kolay tahmin edilen PIN kabul edilmez |
|---|---|
| ![PIN değiştirirken şu anki PIN yanlış girildi](docs/tr/window-wrong.webp) | ![Kolay tahmin edilen PIN kabul edilmez](docs/tr/window-weak.webp) |

| PIN şimdilik engelli | PIN'i silme, unutulduysa da |
|---|---|
| ![PIN şimdilik engelli](docs/tr/window-blocked.webp) | ![PIN'i silme, unutulduysa da](docs/tr/window-forgot.webp) |

| Koyu temada ayarlar | Koyu temada rehber |
|---|---|
| ![Koyu temada ayarlar](docs/tr/dark-settings.webp) | ![Koyu temada rehber](docs/tr/dark-guide.webp) |

| Renkler, dil, boyut ve bildirimler |
|---|
| ![Renkler, dil, boyut ve bildirimler](docs/tr/window-look.webp) |

</details>

Güncellemek için `install`'ı yeniden çalıştırın. PIN kutusu bir sonraki oturum
açışta görünür. Açılış ekranına, SSH'a ve `system-auth`'a dokunmaz; şifre her
yerde çalışmaya devam eder.

**Yalnızca siteler için.** `./setup.sh install passkey` sadece
[passkey](#passkey-ilk-sürüm) özelliğini kurar. PAM modülü hiç kurulmaz (aşağıdaki paketlerde
gelir ama kapalıdır); bilgisayara
giriş, `sudo` ve kilit ekranı olduğu gibi kalır. Bunun için Qt 6 ve bir C++
derleyicisi de gerekir. Güncellemek için aynı komutu yeniden çalıştırın.

### Dağıtımlar

Hepsi için tek kod var, ayrı çatallar yok; böylece her güvenlik düzeltmesi herkese ulaşır.

| | Paket | Otomatik denendiği yerler |
|---|---|---|
| Arch, CachyOS, EndeavourOS, Manjaro | [dist/arch](dist/arch) | Arch, CachyOS |
| Debian, Ubuntu, Mint, KDE neon | [dist/deb](dist/deb) | Debian 13, Ubuntu 26.04 |
| Fedora, Nobara | [dist/rpm](dist/rpm) | Fedora |
| openSUSE | [dist/rpm](dist/rpm) | Tumbleweed, Leap 16.0 |

[Otomatik deneme](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/distributions.yml) şu demek: bir
kapsayıcıda derlenir, testlerden geçer, sanal TPM ve libpam ile giriş yapar; paket de hiçbir
giriş dosyasını değiştirmeden kurulup kaldırılır. Tablodaki diğerleri aynı paketleri
kullanır ama denenmedi.

![Beş gerçek sistem, açıldı ve yeniden başlatıldı. madde 5 sanal makinede geçti: 110 / 110; dağıtım kapsayıcıda geçti: 7 / 7; gerçek bilgisayarda denendi: 2](docs/tr/tried-systems.svg)

[Beşi](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/vm.yml) ayrıca bütün bir sanal makine olarak açılır; SELinux'u açık getirenlerde (Fedora,
openSUSE) SELinux açıktır. Orada paket kurulur; `sudo` ve yönetici izni PIN, yanlış PIN ve
şifreyle denenir; servis durdurulur, makine yeniden başlatılır ve paket kaldırılır. Fedora,
Ubuntu ve Debian ayrıca GNOME ile denenir: bir program, kilit ve giriş ekranına PIN, yanlış PIN
ve şifre yazar. Bunların hiçbiri gerçek çipi ve KDE'nin kilit ekranını **kapsamaz**.

- **Kilit ekranı** KDE Plasma ve GNOME'da PIN kabul eder. Diğer masaüstlerinde `sudo`,
  yönetici pencereleri ve passkey'ler PIN kullanabilir.
- **openSUSE'de** `sudo` sizin değil root'un şifresini isteyebilir; o zaman PIN'inizi hiç
  sormaz. `sudo-policy-wheel-auth-self` paketi bunu `wheel` grubu için değiştirir; sanal
  makinelerde bu paket kuruludur.
- **Eski sistemlerdeki** (Ubuntu 24.04, Mint 22 gibi) Rust yetersizdir;
  [rustup.rs](https://rustup.rs) üzerinden kurun.
- **Desteklenmeyenler:** systemd kullanmayanlar (Void, Alpine, Artix), `/usr` klasörü salt
  okunur olanlar (Fedora Atomic, Bazzite, SteamOS) ve `/usr/lib` düzeni olmayan NixOS.

**Arch paketi** `pinguin`. AUR şu an yeni hesap almadığı için orada değil. Bunun
yerine [dist/arch](dist/arch) klasöründen derleyin; daha önce `setup.sh` ile
kurduysanız önce `./setup.sh uninstall` çalıştırın:

    cd dist/arch && makepkg -si

`setup.sh` ile aynı komutları alan `linux-pin-tpm-setup` programını
kurar. `linux-pin-tpm-setup install` çalıştırılana kadar hiçbir şey açılmaz. Paket
silinirken PIN önce her yerde kapatılır.

**Debian paketi** `pinguin`, Debian 13 ve sonrası için. `dist/deb/build.sh` derler ve
neye ihtiyacı olduğunu yazar. Daha önce `./setup.sh install` ile kurduysanız önce
`./setup.sh uninstall` çalıştırın. Sonra:

    sudo apt install ./pinguin_*.deb
    linux-pin-tpm-setup install

Kilit ekranındaki PIN kutusu yalnızca Plasma 6.8.4'te denendi, Debian 13'ün Plasma'sı
daha eski.

**Fedora ve openSUSE paketi** `pinguin`. `./setup.sh packages` komutunun yazdıklarını ve
`rpm-build` paketini kurun. Daha önce `./setup.sh install` ile kurduysanız önce
`./setup.sh uninstall` çalıştırın. Sonra:

    dist/rpm/build.sh
    sudo dnf install ./pinguin-*.rpm                              # Fedora
    sudo zypper install --allow-unsigned-rpm ./pinguin-*.rpm      # openSUSE
    linux-pin-tpm-setup install

## Deneme

![Sistemine dokunmadan denenir. Her test kendi sanal TPM'ini getirir.](docs/tr/section-tests.svg)

Debian: `swtpm tpm2-tools libtss2-dev cargo gcc pkg-config`

    cargo test --workspace   # her test kendi swtpm'ini açar; root ile çalıştırmayın
    cargo build --workspace && sudo tests/pam.py   # libpam ile girişler, gerçek sistemden ayrı

Elle denemek için:

    mkdir -p /tmp/tpm
    swtpm socket --tpm2 --flags not-need-init,startup-clear \
      --tpmstate dir=/tmp/tpm \
      --server type=tcp,port=2321,bindaddr=127.0.0.1 \
      --ctrl type=tcp,port=2322,bindaddr=127.0.0.1 &
    cargo build
    export TSS2_LOG=all+none
    target/debug/linux-pin-tpmd --insecure-swtpm 2321 --socket /tmp/lpt.sock --state /tmp/lpt &
    sudo target/debug/linux-pin-tpm set-pin --uid $(id -u) --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm verify --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm status --socket /tmp/lpt.sock

Gerçek TPM için servis `/dev/tpmrm0` aygıtını kullanır.

`dist/linux-pin-tpmd.service` kısıtlı bir systemd birimidir; programları
`/usr/local/bin` altında bekler.

## Güvenlik

![Neyi durdurur, neyi durdurmaz. Kendin fark etmeden önce biz söyleyelim.](docs/tr/section-security.svg)

![Durdurur: Tahmin etmeyi: 5 yanlış PIN'de engeller; Bilgisayarı olmadan diskten PIN okumayı; Başka bir hesabın PIN'ini denemesini; Passkey'lerini başka bilgisayarda kullanmayı. Durdurmaz: Kendi hesabına bulaşan zararlı programı; Diski şifresiz bir bilgisayarın çalınmasını; Zaten root olmuş birini; PIN'i yazarken seni izleyeni](docs/tr/protects.svg)

Gerekçeleriyle bütün liste: [SECURITY.tr.md](SECURITY.tr.md).

## Bilinen sınırlar

- `swtpm` varsayılan olarak yalnızca 3 deneme verir; servis 2 hatadan sonra durur.
- `root` her PIN'i değiştirebilir, silebilir ve engeli kaldırabilir.
- 6-12 haneli ve yalnızca rakamdan oluşan bir şifre PIN sayılır; önce boş geçin.

## KDE kilit ekranı

`kde/` klasörü, Plasma'nın kendi kilit ekranına PIN kutusu ekler. KDE'nin
dosyalarını kopyalamaz veya değiştirmez. Kutuda bir sorun çıkarsa Plasma'nın
normal kilit ekranı kalır. Deneme: `kde/test/run.sh`
(sahte girişle, pencere açmaz).

## Gerçek çipte deneme

26-27 Aralık 2026, Intel 12. nesil bir masaüstü bilgisayar, CachyOS, Plasma 6.8.4:

| Deneme | Sonuç |
|---|---|
| PIN belirleme, doğru PIN, servisi yeniden başlatma | ✅ |
| Yanlış PIN reddedildi, çipin kendi sayacı 0'dan 1'e çıktı | ✅ |
| `sudo`: PIN ile, boş PIN'den sonra şifreyle, servis kapalıyken şifreyle | ✅ |
| webauthn.io'da passkey oluşturma | ✅ |
| Plasma kilit ekranını, Plasma'nın kendi şifre alanına yazılan PIN ile açma | ✅ |
| Kilit ekranındaki PIN kutusu: yanlış PIN, ardından doğrusu | ✅ |
| KDE'nin yönetici izni penceresi: PIN ile, şifreyle | ✅ |
| Bilgisayar yeniden başladıktan sonra PIN | ✅ |
| Yanlış PIN'den sonra masaüstü bildirimi | ✅ |
| 5 yanlıştan sonraki engel, kaldırma, rehber ve ayar penceresi | Bu çipte henüz denenmedi |

**Bir kullanıcının bildirdiği:** [glzd](https://github.com/Rbg4445/linux-pin-tpm/issues/4), Windows 11'in yanında Ubuntu 26.04 kurulu bir
ASUS ProArt P16'da (RTX Spark N1X) denedi. Kusursuz çalıştığını, Windows Hello ile de
sorun çıkmadığını yazıyor. Denediği, 0.7.0'dan önceki bir sürümdü; sonra kendi
değişikliklerini ekledi. TPM'i Nuvoton NPCT75x, yazılımı 7.2.4.1. Bunu biz doğrulamadık.

İki bilgisayar, başka çiplerde de çalışacağını göstermez.

## Katkı

![Başka bilgisayarlar aranıyor. Şimdiye kadar ikisinde denendi. Üçüncüsü seninki olabilir.](docs/tr/section-join.svg)

Denedin mi? İyi ya da kötü, [nasıl gittiğini yaz](https://github.com/Rbg4445/linux-pin-tpm/issues/new?template=tried-it.yml).

En çok başka TPM çiplerinde deneyecek ve kodu inceleyecek kişilere ihtiyaç var:
[CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce). Kod ve belgeler Claude (yapay zekâ)
yardımıyla yazıldı; bağımsız bir uzman henüz incelemedi.

## Passkey (ilk sürüm)

![Şifresiz siteler. Anahtar çipin içinde durur, onu yalnızca PIN'in uyandırır.](docs/tr/section-passkeys.svg)

`./setup.sh enable passkey`, tarayıcılara TPM'in içinde duran bir güvenlik anahtarı
gösterir. Bir pencere PIN'ini sorar; PIN olmadan TPM'in kendisi imza atmaz. Ayrıca
C++ derleyicisi ve Qt 6 gerekir. Chromium ve Firefox'la aynı sanal
ortamda, bir deneme sitesinde denendi; gerçek çipte webauthn.io'da passkey
oluşturuldu.

![Site: passkey ister → Tarayıcı: sıradan bir güvenlik anahtarı görür → PIN penceresi: sitenin adını gösterir, PIN'i sorar → TPM çipi: yalnızca doğru PIN ile imzalar](docs/tr/passkey-flow.svg)

| Passkey oluşturma | Giriş yapma |
|---|---|
| ![Passkey oluşturma](docs/tr/passkey-create.webp) | ![Giriş yapma](docs/tr/passkey-sign-in.webp) |

<details>
<summary><b>Devamı: yanlış PIN, birden çok hesap, koyu tema</b></summary>

| Passkey kaydedildi | Yanlış PIN ve kalan deneme hakkı |
|---|---|
| ![Passkey kaydedildi](docs/tr/passkey-saved.webp) | ![Yanlış PIN ve kalan deneme hakkı](docs/tr/passkey-wrong.webp) |

| Birden çok hesap | Eski bir PIN'e ait passkey |
|---|---|
| ![Birden çok hesap](docs/tr/passkey-choose.webp) | ![Eski bir PIN'e ait passkey](docs/tr/passkey-stale.webp) |

| Koyu temada giriş | Koyu temada SSH |
|---|---|
| ![Koyu temada giriş](docs/tr/dark-passkey.webp) | ![Koyu temada SSH](docs/tr/dark-ssh.webp) |

</details>

### SSH ve Git

![Sunucular ve commit'ler için aynı anahtar. OpenSSH ve Git, onu donanım anahtarı gibi kullanır.](docs/tr/section-ssh.svg)

![ssh, git commit -S: imza ister → OpenSSH: anahtarı ecdsa-sk olarak bulur → PIN penceresi: her girişte ve her imzada açılır → TPM çipi: yalnızca doğru PIN ile imzalar](docs/tr/ssh-flow.svg)

| SSH anahtarı oluşturma | Girişe veya imzaya izin verme |
|---|---|
| ![SSH anahtarı oluşturma](docs/tr/ssh-create.webp) | ![Girişe veya imzaya izin verme](docs/tr/ssh-use.webp) |

Aynı güvenlik anahtarı OpenSSH ile de çalışır; orada bu anahtarların adı `ecdsa-sk`.
Her girişte ve her imzada pencere PIN sorar:

    ssh-keygen -t ecdsa-sk -f ~/.ssh/id_pinguin
    ssh-copy-id -i ~/.ssh/id_pinguin.pub siz@sunucu

Git commit'lerini onunla imzalamak için:

    git config --global gpg.format ssh
    git config --global user.signingkey ~/.ssh/id_pinguin.pub
    git commit -S

`~/.ssh/id_pinguin` dosyası, bu bilgisayarın TPM'i ve PIN olmadan işe yaramaz.
Bilgisayarın kendisi çalınırsa PIN'i ancak şifreli disk korur:
[SECURITY.tr.md](SECURITY.tr.md). Her
sunucuya ikinci bir giriş yolu da bırakın. Pencere için masaüstü oturumu gerekir.

### Bilmekte fayda var

- Her sitede başka bir giriş yolu da bırakın. Passkey'ler kopyalanamaz ve
  yedeklenemez; TPM değişirse, PIN silinirse ya da `root` yeni PIN koyarsa
  kaybolur. PIN'i kendiniz değiştirirseniz kalırlar.
- Siteler bunu yerleşik değil, takılan bir güvenlik anahtarı olarak görür.
  Bazıları kabul etmeyebilir.

## Sayılarla

![Sayılarla proje. Bir program her gün yeniden sayar.](docs/tr/section-numbers.svg)

![Test, kod satırı ve commit sayısı; günlere ve dillere göre grafikler](https://raw.githubusercontent.com/Rbg4445/linux-pin-tpm/stats/tr.svg)

<sub>Her gün ve her değişiklikten sonra [kendiliğinden](.github/workflows/stats.yml) yenilenir.</sub>

## Yol haritası

Başka TPM çiplerinde ve daha çok sitede denemek, Arch paketini yayımlamak, açılışta PIN.

## Lisans

MIT veya Apache-2.0. Şu dosyalar [Linux Hello](https://github.com/LinuxHello/linux-hello)
projesinden alınıp değiştirildi ve LGPL-3.0-or-later lisanslıdır:
`src/pinkdf.rs`, `src/pinlock.rs`. Servis ve komut satırı programı bunları
içerdiği için derlenmiş halleri LGPL koşullarına da tabidir
([LICENSE-LGPL](LICENSE-LGPL), [LICENSE-GPL](LICENSE-GPL)). PAM modülü bu
dosyaları içermez.
