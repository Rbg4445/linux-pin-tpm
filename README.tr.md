# PinGuin

![PinGuin: TPM çipinin doğruladığı PIN ile giriş](docs/baslik.svg)

[English](README.md)

[![Testler](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml)
[![son commit](https://img.shields.io/github/last-commit/Rbg4445/linux-pin-tpm?label=son%20commit&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/commits/main)
[![yıldız](https://img.shields.io/github/stars/Rbg4445/linux-pin-tpm?style=flat&label=y%C4%B1ld%C4%B1z&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/stargazers)
[![açık konu](https://img.shields.io/github/issues/Rbg4445/linux-pin-tpm?label=a%C3%A7%C4%B1k%20konu&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/issues)

PIN + penguen. Linux'ta Windows Hello gibi PIN ile giriş: PIN'i bilgisayarındaki TPM 2.0 çipi
doğrular, şifren yedekte kalır. Komutların ve dosyaların adı, projenin ilk adı olan
`linux-pin-tpm` olarak kaldı.

![Yanlış PIN reddedilir, doğrusu ekranı açar, şifre çalışmaya devam eder](docs/lock-screen.gif)

| PIN yazılırken | Yanlış PIN | 5 yanlıştan sonra |
|---|---|---|
| ![Kutuda dört nokta](docs/pin-yaziliyor.png) | ![PIN yanlış uyarısı](docs/pin-yanlis.png) | ![PIN engellendi, şifre isteniyor](docs/pin-engelli.png) |

<sub>Plasma'nın kendi kilit ekranı, deneme ortamında sahte bir kullanıcı
ve sanal TPM ile. Hareketli görüntülerdeki yazılar İngilizce.</sub>

> [!WARNING]
> **Deneysel bir projedir. Şifreyle girişi kapatmayın.** Gerçek TPM çipinde
> şimdilik [tek bir bilgisayarda](#gerçek-çipte-deneme) denendi. KDE kilit ekranındaki PIN
> kutusu yalnızca Plasma 6.8.4 ile denendi. Kod
> Claude (yapay zekâ) yardımıyla yazıldı, bağımsız bir uzman henüz incelemedi.
>
> **Kullanmak kendi sorumluluğunuzdadır.** Hiçbir garanti verilmez. Veri kaybı,
> hesabınıza girememe veya hesabınıza izinsiz girilmesi gibi zararlardan,
> yasaların izin verdiği ölçüde, geliştiriciler sorumlu değildir. Ayrıntı:
> [lisans](#lisans).

## Nasıl çalışır?

![PIN, PAM modülünden servise, oradan TPM çipine gider; her sorunda şifre sorulur](docs/nasil-calisir.svg)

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

![İlk engel 5 dakika sürer; her yenisi iki kat uzar, en çok 24 saat](docs/engel-sureleri.svg)

## Kurulum

Gerekenler: TPM 2.0, Rust 1.85, Arch/CachyOS'ta `tpm2-tss`. Depoyu indirip içinde:

    ./setup.sh install       # derler, kurar, PIN belirletir, KDE kilit ekranında açar
    ./setup.sh enable sudo   # isterseniz sudo'da da
    ./setup.sh enable admin  # masaüstünün yönetici izni pencerelerinde de (polkit)
    ./setup.sh status
    ./setup.sh report        # hata bildirirken yapıştırılacak bilgiler
    ./setup.sh uninstall     # her şeyi geri alır, PIN'leri siler

Qt 6 ve geliştirme dosyaları varsa kurulum, ilk PIN'inizi belirleten kısa bir
rehberle biter. PIN'i sonradan değiştirmek, kilit ekranı, `sudo` ve diğerlerini
düğmeyle açıp kapatmak için uygulama menüsünde "PinGuin" var. Qt yoksa PIN'i
terminal sorar.

| Kurulumdan sonra | Daha sonra |
|---|---|
| ![Rehber PIN'in ne işe yaradığını anlatır](docs/rehber.png) | ![Ayarlarda PIN'in geçerli olduğu her yer için bir düğme var](docs/pin-ayarlari.png) |

Güncellemek için `install`'ı yeniden çalıştırın. PIN kutusu bir sonraki oturum
açışta görünür. Açılış ekranına, SSH'a ve `system-auth`'a dokunmaz; şifre her
yerde çalışmaya devam eder.

**Yalnızca siteler için.** `./setup.sh install passkey` sadece
[passkey](#passkey-ilk-sürüm) özelliğini kurar. PAM modülü hiç kurulmaz (aşağıdaki paketlerde
gelir ama kapalıdır); bilgisayara
giriş, `sudo` ve kilit ekranı olduğu gibi kalır. Bunun için Qt 6 ve bir C++
derleyicisi de gerekir. Güncellemek için aynı komutu yeniden çalıştırın.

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
daha eski. GNOME'un kilit ekranı desteklenmiyor, `sudo` destekleniyor.

## Deneme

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

Güvenlik varsayımları ve korunmayan durumlar: [SECURITY.tr.md](SECURITY.tr.md).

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

Tek bir bilgisayar, başka çiplerde de çalışacağını göstermez.

## Katkı

En çok başka TPM çiplerinde deneyecek ve kodu inceleyecek kişilere ihtiyaç var:
[CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce). Kod ve belgeler Claude (yapay zekâ)
yardımıyla yazıldı; bağımsız bir uzman henüz incelemedi.

## Passkey (ilk sürüm)

`./setup.sh enable passkey`, tarayıcılara TPM'in içinde duran bir güvenlik anahtarı
gösterir. Bir pencere PIN'ini sorar; PIN olmadan TPM'in kendisi imza atmaz. Ayrıca
C++ derleyicisi ve Qt 6 gerekir. Chromium ve Firefox'la aynı sanal
ortamda, bir deneme sitesinde denendi; gerçek çipte webauthn.io'da passkey
oluşturuldu.

![Chromium'da passkey oluşturma ve onunla giriş](docs/passkey.gif)

Kayıt, pencerenin eski tasarımını gösterir. Bugünkü hâli:

| Passkey oluştururken | Yanlış PIN | Birden çok hesap |
|---|---|---|
| ![Pencere PIN'i sorar](docs/passkey-create.png) | ![Pencere kalan hakkı gösterir](docs/passkey-wrong.png) | ![İki passkey'lik liste](docs/passkey-choose.png) |

![Site tarayıcıdan ister, PIN penceresi size sorar, TPM çipi yalnızca doğru PIN ile imzalar](docs/passkey-yolu.svg)

### SSH ve Git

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
