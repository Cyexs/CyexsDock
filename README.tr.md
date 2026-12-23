<div align="center">

<img src="assets/simge/cyexs-1024.png" width="128" alt="CyexsDock logosu" />

# CyexsDock

**Windows 11 için çentik ve dock. Hafif, yerli, ücretsiz.**

[İndir](https://github.com/Cyexs/CyexsDock/releases/latest) · [English](README.md)

<img src="docs/pictures/panels.png" alt="Açık çentikte namaz vakitleri, hızlı denetimler, takvim ve fiyatlar, akşamüstü ışığında" />

</div>

Ekranın üstündeki küçük çentik açılınca müzik, arama, takvim, notlar, pano geçmişi ve daha fazlası gelir. Dock ise Windows görev çubuğunun yerine geçer.

## Neler var

- **Gün ışığı:** Cam ve rengi günün saatini izler: şafak, öğle, akşam, gece. On bir tema daha var.
- **Namaz vakitleri:** Güneşin gün içindeki yolu, kalan süre ve vakit girince haber. Diyanet yöntemi, [Aladhan](https://aladhan.com) servisi. Bir aylık vakit saklanır, internetsiz de görünür.
- **Döviz ve altın:** Sekiz fiyat ve hepsini birden çeviren tek kutu.
- **Takvim ve yapılacaklar:** "Cuma saat 10'da dişçi" yazmanız yeter. Türkiye'nin resmî tatilleri ve bağlantıyla izlenen takvimler.
- **AI sohbet:** Kendi anahtarınızla Gemini, Claude ya da ChatGPT'ye, kuruluysa Claude Code'a sorun; resim, PDF ve metin dosyası ekleyin. Diğer AI siteleri tek tık uzakta.
- **Odak modu:** Çentikteki bildirimleri bekleten, bitince kimden geldiklerini söyleyen zamanlayıcı. Windows'un kendi bildirim pencerelerini durdurmaz.
- **Pano geçmişi:** Yazı, bağlantı, resim ve dosya; arayın, sabitleyin, sürükleyin. Şifre yöneticilerinden kopyalananlar siz istemedikçe saklanmaz.
- **Ayrıca:** Sözleriyle müzik, uygulama ve dosya arama, hava durumu, zamanlayıcı, duvar kâğıtları, ekran görüntüsü, dosya dönüştürme, dosya rafı, görev yöneticisi, ekran süresi, Windows bildirimleri ve hızlı denetimler.
- **Dock:** Sabitlenen ve açık uygulamalar, önizlemeler, tepsi simgeleri, pil ve ses. Saate basınca anımsatıcı yazabildiğiniz aylık ve yıllık takvim açılır. CyexsDock bir gün durursa Windows görev çubuğu kendiliğinden geri gelir.

2. sürüm yaklaşık 3 MB'lık yerli bir Rust programıdır. Tek bilgisayarda, yarım saatlik kullanımdan sonra 88 MB bellek kullandı.

## Kurulum

[Sürümler sayfasından](https://github.com/Cyexs/CyexsDock/releases/latest) `CyexsDock-Setup` dosyasını indirin. Yalnızca sizin için kurulur, yönetici izni istemez. Güncellemeler imzalıdır ve siz onaylayınca kurulur.

Programın ücretli kod imzalama sertifikası yok, bu yüzden Windows "Windows kişisel bilgisayarınızı korudu" diyebilir. Dock, görev çubuğunu gizleyip tuşları dinlediği için bazı antivirüsler de uyarabilir.

### 2. sürümde henüz olmayanlar

1. sürümdeki kedi, CalDAV hesapları ve klasör yığınları. Bunlara ihtiyacınız varsa [1.11.1](https://github.com/Cyexs/CyexsDock/releases/tag/v1.11.1) sürümünde kalın.

## İnternete ne gider

Hesap yok, izleme yok. Yalnızca kullandığınız özellik için istek gider: GitHub (güncelleme), Open-Meteo (hava ve şehir bulma), Aladhan (namaz vakitleri), finans.truncgil.com (fiyatlar), LRCLIB (şarkı sözleri, kapalı gelir), Wallhaven, Picsum ve Bing (duvar kâğıtları) eklediğiniz takvimler ve sohbet ettiğiniz AI hizmeti (mesajınız, ekleri ve o sohbetin geçmişi). AI anahtarları Windows Kimlik Bilgileri Yöneticisi'nde durur.

## Derleme

Rust (stable, MSVC) ve Visual Studio C++ derleme araçları gerekir.

```powershell
cd native
cargo test
cargo build --release
```

Yapısı [native/docs/ARCHITECTURE.md](native/docs/ARCHITECTURE.md) dosyasında. 1. sürümün kodu [v1.11.1](https://github.com/Cyexs/CyexsDock/tree/v1.11.1) etiketinde.

## Lisans ve teşekkür

CyexsDock [GPL-3.0](LICENSE) lisanslıdır. 2. sürüm, Rover1218'in MIT lisanslı [PixelPerch](https://github.com/Rover1218/PixelPerch) projesi üzerine kuruldu ([lisans metni](native/LICENSE-PixelPerch)). 1. sürüm, kua8'in [Nectar](https://github.com/kua8/Nectar) projesi üzerine kurulmuştu.
