# linux-pin-tpm

![linux-pin-tpm: TPM çipinin doğruladığı PIN ile giriş](docs/baslik.svg)

[English](README.md)

Linux'ta Windows Hello gibi PIN ile giriş: PIN'i bilgisayarındaki TPM 2.0 çipi
doğrular, şifren yedekte kalır.

![Yanlış PIN reddedilir, doğrusu ekranı açar, şifre çalışmaya devam eder](docs/lock-screen.gif)

| PIN yazılırken | Yanlış PIN | 5 yanlıştan sonra |
|---|---|---|
| ![Kutuda dört nokta](docs/pin-yaziliyor.png) | ![PIN yanlış uyarısı](docs/pin-yanlis.png) | ![PIN engellendi, şifre isteniyor](docs/pin-engelli.png) |

<sub>Plasma'nın kendi kilit ekranı, deneme ortamında sahte bir kullanıcı
ve sanal TPM ile. Hareketli görüntülerdeki yazılar İngilizce.</sub>

> [!WARNING]
> **Deneysel bir projedir. Şifreyle girişi kapatmayın.** Gerçek bir TPM çipinde
> henüz denenmedi. `sudo` ve KDE kilit ekranı (Plasma 6.8.4) yalnızca ekransız bir
> Arch kapsayıcısında, sanal TPM ile denendi. Kod Claude (yapay zekâ) yardımıyla
> yazıldı, bağımsız bir uzman henüz incelemedi.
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

    ./setup.sh install       # derler, kurar, PIN sorar, KDE kilit ekranında açar
    ./setup.sh enable sudo   # isterseniz sudo'da da
    ./setup.sh status
    ./setup.sh uninstall     # her şeyi geri alır, PIN'leri siler

Güncellemek için `install`'ı yeniden çalıştırın. PIN kutusu bir sonraki oturum
açışta görünür. Açılış ekranına, SSH'a ve `system-auth`'a dokunmaz; şifre her
yerde çalışmaya devam eder.

**Arch paketi.** Henüz AUR'da değil, ama dosyaları [dist/arch](dist/arch)
klasöründe. `setup.sh` ile aynı komutları alan `linux-pin-tpm-setup` programını
kurar. `linux-pin-tpm-setup install` çalıştırılana kadar hiçbir şey açılmaz. Paket
silinirken PIN önce her yerde kapatılır.

## Deneme

Debian: `swtpm tpm2-tools libtss2-dev cargo gcc pkg-config`

    cargo test --workspace   # her test kendi swtpm'ini açar; root ile çalıştırmayın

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

## Katkı

En çok gerçek TPM çipinde deneyecek ve kodu inceleyecek kişilere ihtiyaç var:
[CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce). Kod ve belgeler Claude (yapay zekâ)
yardımıyla yazıldı; bağımsız bir uzman henüz incelemedi.

## Passkey (ilk sürüm)

`./setup.sh enable passkey`, tarayıcılara TPM'in içinde duran bir güvenlik anahtarı
gösterir. Bir pencere PIN'ini sorar; PIN olmadan TPM'in kendisi imza atmaz. Ayrıca
C++ derleyicisi ve Qt 6 gerekir. Şimdilik yalnızca Chromium ve Firefox'la,
bir deneme sitesinde ve aynı sanal ortamda denendi.

![Chromium'da passkey oluşturma ve onunla giriş](docs/passkey.gif)

| Passkey oluştururken | Yanlış PIN | Birden çok hesap |
|---|---|---|
| ![Pencere PIN'i sorar](docs/passkey-create.png) | ![Pencere kalan hakkı gösterir](docs/passkey-wrong.png) | ![İki passkey'lik liste](docs/passkey-choose.png) |

![Site tarayıcıdan ister, PIN penceresi size sorar, TPM çipi yalnızca doğru PIN ile imzalar](docs/passkey-yolu.svg)

- Her sitede başka bir giriş yolu da bırakın. Passkey'ler kopyalanamaz ve
  yedeklenemez; TPM değişirse, PIN silinirse ya da `root` yeni PIN koyarsa
  kaybolur. PIN'i kendiniz değiştirirseniz kalırlar.
- Siteler bunu yerleşik değil, takılan bir güvenlik anahtarı olarak görür.
  Bazıları kabul etmeyebilir.

## Yol haritası

Gerçek TPM çipinde ve gerçek sitelerde denemek, Arch paketini yayımlamak, açılışta PIN.

## Lisans

MIT veya Apache-2.0. Şu dosyalar [Linux Hello](https://github.com/LinuxHello/linux-hello)
projesinden alınıp değiştirildi ve LGPL-3.0-or-later lisanslıdır:
`src/pinkdf.rs`, `src/pinlock.rs`. Servis ve komut satırı programı bunları
içerdiği için derlenmiş halleri LGPL koşullarına da tabidir
([LICENSE-LGPL](LICENSE-LGPL), [LICENSE-GPL](LICENSE-GPL)). PAM modülü bu
dosyaları içermez.
