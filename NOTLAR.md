# Notlar

## 2026-12-24 oturumu (dal: `yerli-temel`)

### Yapılanlar
- 2.1.0 yayınlandı (v2.1.0, 7ab3486): kedi, klasör yığınları, CalDAV, 1.x'ten daha geniş geçiş. Canlı dosyalar ve güncelleme imzası doğrulandı, GitHub derlemesi geçti. "Cyexs Dev." oturumuna mesaj gönderildi; siteyi güncellediği görülmedi.
- 1.x kaynağı ve eski dosyalar temizlendi (e7b4ef2).
- 1.11.1'den 2.0.0'a Güncelle düğmesiyle geçiş denendi: çalıştı, ama 1.x ayarlarının çoğu taşınmadı. 2.1.0 taşıyor; gerçek kurulumla denendi.
- Geçişte düzeltilenler: web uygulaması sabiti tarayıcıya dönüşüyordu, kurulu olmayan uygulama boş simge kalıyordu, eski "Cyexs" kaldırma kaydı duruyordu.
- Yığın listesi yeni inen .exe'lerde dock'u 4,5 saniye donduruyordu. Simgeler artık dosya açılmadan, türüne göre alınıyor.
- Yığın listesi, CalDAV formu ve kedi çalışan uygulamada görüldü. Yerel testler: 1149 geçti, 0 hata.

### Kararlar
- Repo herkese açık kalıyor.
- Gönderme, birleştirme ve yayın her seferinde kullanıcı onayıyla yapılır.
- Her gerçek yayından sonra "Cyexs Dev." oturumuna haber verilir.
- Tasarım kararları kullanıcıya sorulmaz, öneriyle ilerlenir.
- `site-gorselleri` ve `site-malzemesi` silinmez.
- 2.0.0'a zaten geçmiş olanların 1.x ayarları yeniden taşınmaz; sürüm notunda yazıyor.

### Sıradaki işler
1. 2.0.0'dan 2.1.0'a Güncelle düğmesiyle geçişi dene.
2. Tüm kullanıcılar için kurulmuş 1.11.1'in üstüne 2.1.0 kurulumunu dene (yönetici iznini kullanıcı verir).
3. Gerçek bir hesapla CalDAV girişini dene (bilgileri kullanıcı girer).
4. Claude ve OpenAI anahtarıyla gerçek sohbet yanıtlarını dene (anahtarları kullanıcı girer).
5. Yalnızca yerelde duran not commit'lerini onayla main'e gönder.

Deneme betikleri ve ayar yedekleri: `C:\Users\mustafa\cyexs-gecis-deneme`.
1.x notları ve planları git geçmişinde: `git show 47a0246:NOTLAR.md`, `git show 47a0246:docs/superpowers`.
