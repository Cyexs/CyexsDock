# Notlar

## 2026-12-23 oturumu (dal: `yerli-temel`)

### Yapılanlar
- 2.0.0 yayınlandı (yerli sürüm, `native/`). Canlı dosyaların özeti ve imzası doğrulandı; site sayfası açık, indirme bağlantısı 2.0.0'a gidiyor.
- GitHub testlerindeki çökme düzeltildi: testler `CoIncrementMTAUsage` çağırıyor ve tek tek çalışıyor. Dile bağlı varsayılan sekme testi de düzeltildi. GitHub testleri geçti.
- Bellek bilgisi düzeltildi: yarım saat kullanımdan sonra 88 MB.
- Sessiz kurulum masaüstü simgesi koymamıştı; kısayol elle eklendi.
- Tanıtım videosu için dock, takvim ve AI sohbeti görselleri çizildi (`../site-malzemesi`), ölçülerle "Cyexs Dev." oturumuna gönderildi.
- Görsel testleri main'e alındı ve gönderildi.
- Dock'ta klasör yığınları ve 1.x ayarlarının taşınması (c9b795c).
- CalDAV takvimleri (0f77c22): Ayarlar > Takvim; 1.x'te bağlı hesap da taşınır. Yalnızca https. Gerçek bir hesapla başarılı giriş hiç denenmedi.
- Kapalı çentikte kedi (78bc0bb): `[island] cat`, `cat_colour`, `cat_hat`; varsayılan açık. 20 saniyelik tek ölçümde yaklaşık 80 ms fazladan işlemci, 2,5 MB fazladan bellek.
- Yeni açılmış 2.0.0'ın belleği: 38 MB (özel çalışma kümesi, iki süreç birlikte). Yarım saat kullanımdan sonra 88 MB.
- Yerel testler: 1147 geçti, 0 hata.

### Kararlar
- Repo herkese açık kalıyor.
- Gönderme, birleştirme ve yayın her seferinde kullanıcı onayıyla yapılır.
- Her gerçek yayından sonra "Cyexs Dev." oturumuna haber verilir.
- Tasarım kararları kullanıcıya sorulmaz, öneriyle ilerlenir.

### Sıradaki işler
1. 2.1.0 hazır (`native/docs/notes-2.1.0.md`), yayınlanmadı. 24 Aralık 2026'da gerçek kurulumla denendi: 1.x ayarları, web uygulaması sabiti ve klasör yığını taşındı, eski "Cyexs" kaldırma kaydı silindi. Yığın listesinin yeni inen .exe'lerde dock'u 4,5 saniye dondurması düzeltildi; liste, CalDAV formu ve kediyi sevme uygulamada görüldü. Gerçek CalDAV girişi denenmedi.
2. Tüm kullanıcılar için kurulmuş 1.11.1'in üstüne 2.0.0 kurulumunu dene.
3. Claude ve OpenAI anahtarıyla gerçek sohbet yanıtlarını dene (anahtarları kullanıcı girer).
4. Yığınlara, CalDAV formuna ve kediye çalışan uygulamada bak.
5. Bu özellikleri onayla main'e al, sonra yeni sürüm.

1.x notları ve planları git geçmişinde: `git show 47a0246:NOTLAR.md`, `git show 47a0246:docs/superpowers`.
