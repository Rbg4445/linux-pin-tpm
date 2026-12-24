# linux-pin-tpm

TPM 2.0 destekli PIN doğrulama servisi ve PAM modülü. **Deneysel sürümdür:
yedek şifre girişini kapatmayın.** v0.3 yalnızca `swtpm` simülatörüne bağlanır;
simülatör koruma sağlamadığı için gerçek girişte kullanmayın.

## Nasıl çalışır?

    linux-pin-tpm ──Unix soketi──> linux-pin-tpmd ──şifreli oturum──> TPM
     (istemci)                      ├─ çağıran kim? (çekirdekten)      └─ imza anahtarı
                                    └─ kaç hakkı kaldı?                   (auth = PIN)

- PIN diske yazılmaz. Doğru PIN ile TPM rastgele bir veriyi imzalar, servis
  imzayı kendisi kontrol eder.
- `123456` gibi kolay PIN'ler kabul edilmez.
- Herkes yalnızca kendi PIN'ini deneyebilir. İlk PIN'i `root` tanımlar,
  değiştirmek için eski PIN gerekir.
- Art arda 5 yanlış PIN'den sonra kullanıcı engellenir, engeli `root` kaldırır.
- TPM'in deneme sayacı LUKS veya BitLocker PIN'leriyle ortaktır. Servis bu
  yüzden TPM haklarının son çeyreğini hiç kullanmaz.
- PAM modülü yalnızca bilgisayarın başında açık oturumu olan kullanıcıya PIN
  sorar. SSH'ta, `su` ile ve ilk girişte şifre istenir.
- PIN yerine şifre yazılabilir; boş bırakılırsa şifreye geçilir.
- İstemci 5 saniyede yanıt alamazsa vazgeçer. Takılan servis kendini kapatır,
  systemd yeniden başlatır.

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
    target/debug/linux-pin-tpmd --socket /tmp/lpt.sock --state /tmp/lpt &
    sudo target/debug/linux-pin-tpm set-pin --uid $(id -u) --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm verify --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm status --socket /tmp/lpt.sock

`dist/linux-pin-tpmd.service` kısıtlı bir systemd birimidir; programları
`/usr/local/bin` altında bekler. PAM için: [dist/pam-sudo.example](dist/pam-sudo.example).

Güvenlik varsayımları ve korunmayan durumlar: [SECURITY.md](SECURITY.md).

## Bilinen sınırlar

- `swtpm` varsayılan olarak yalnızca 3 deneme verir; servis 2 hatadan sonra durur.
- `root` her PIN'i değiştirebilir ve engeli kaldırabilir.
- Kilit ekranında şifreyle girmek PIN engelini kaldırmaz; `sudo`'da şifreyle
  girmek kaldırır.

## Yol haritası

Kilit ekranında PIN kutusu, gerçek TPM desteği, açılışta PIN, passkey.

Lisans: MIT veya Apache-2.0
