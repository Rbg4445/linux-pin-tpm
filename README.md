# linux-pin-tpm

TPM 2.0 destekli PIN doğrulayıcı. **Deneysel sürümdür: yedek şifre girişini
kapatmayın.** v0.1 yalnızca `swtpm` simülatörüne bağlanır, gerçek TPM'e değil.

## Nasıl çalışır?

    PIN ──> HMAC oturumu (şifreli) ──> TPM: imza anahtarı (auth = PIN)
                                         ├─ doğru  : rastgele veriyi imzalar
                                         ├─ yanlış : reddeder, sayacı artırır
                                         └─ sınır  : doğru PIN'i de reddeder

PIN diske yazılmaz. Anahtar dosyası yalnızca onu üreten TPM'de açılır.

## Deneme

Debian: `swtpm tpm2-tools libtss2-dev cargo gcc pkg-config`

    mkdir -p /tmp/tpm
    swtpm socket --tpm2 --flags not-need-init,startup-clear \
      --tpmstate dir=/tmp/tpm \
      --server type=tcp,port=2321,bindaddr=127.0.0.1 \
      --ctrl type=tcp,port=2322,bindaddr=127.0.0.1 &
    cargo run -- enroll test.pinkey
    cargo run -- verify test.pinkey
    cargo run -- status
    cargo test

## Bilinen sınırlar

- Anahtar dosyasını değiştirebilen biri kendi PIN'ini tanımlayabilir.
- TPM'in deneme sayacı ortaktır. Gerçek donanımda LUKS ve BitLocker PIN'lerini
  de etkileyebilir; gerçek TPM desteğinden önce ayrı bir deneme sınırı gerekir.
- Üst anahtarın sahte olmadığı doğrulanmaz; veri yoluna aktif olarak giren bir
  saldırgana karşı koruma yoktur.

## Yol haritası

v0.2 servis ve kullanıcı başına deneme sınırı, v0.3 PAM modülü, sonra passkey.

Lisans: MIT veya Apache-2.0
