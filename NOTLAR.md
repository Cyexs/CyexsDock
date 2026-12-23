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
1. 1.11.1'den 2.0.0'a Güncelle düğmesiyle geçişi dene. 1.11.1 kurulumu yönetici izni istiyor; izin penceresi öne gelsin diye `C:\Users\mustafa\cyexs-gecis-deneme\1-kur.cmd` elle açılmalı. Kendi verisini geri koyan: `2-geri.cmd`.
2. Tüm kullanıcılar için kurulmuş 1.11.1'in üstüne 2.0.0 kurulumunu dene.
3. Claude ve OpenAI anahtarıyla gerçek sohbet yanıtlarını dene (anahtarları kullanıcı girer).
4. Yığınlara, CalDAV formuna ve kediye çalışan uygulamada bak.
5. Bu özellikleri onayla main'e al, sonra yeni sürüm.

Aşağıdaki eski notlar 1.x sürümüne aittir.

## 2026-11-25 oturumu (dal: `kedi-maskot`, main'e birleştirilmedi, push yok)

### Yapılanlar
- Masaüstü kedisi kaldırıldı; kedi yalnızca çentikte (0454298).
- Müzik çubukları artık sesi dinlemiyor (WASAPI loopback silindi, Kaspersky mikrofon uyarısı bitti); şarkı çalınca oynuyor, durunca duruyor (7e286ef). Kullanıcı doğruladı.
- Chrome PWA simgeleri (YouTube Music): Chrome AUMID'deki kısaltılmış kimlik (ilk 10 + son 16 harf) tanınıyor, tarayıcı pencerelerinde PWA simgesine önce bakılıyor (12081de). Kullanıcı doğruladı.
- Kaspersky açılmıyordu: kendi arayüzü (avpui) takılmıştı, tepsiden Çıkış + yeniden açma düzeltti; CyexsDock ile ilgisi yok.
- AI sohbet planı (`docs/superpowers/plans/2026-11-25-ai-sohbet.md`) ajanlarla uygulandı: Rust `ai_chat.rs` (Gemini/Claude/OpenAI, anahtar Kimlik Bilgisi Yöneticisi'nde, akış, Durdur, 120 sn sessizlik sınırı), sohbet kısayolu, `src/chat/` (geçmiş + güvenli Markdown), çentikte `NotchChat`, denetim merkezine sohbet düğmesi, rafta "Soru sor" alanı, Ayarlar > Yapay Zekâ sekmesi, 6 dil. Tüm görev denetimleri ve son inceleme temiz.
- 18:00 sürümü kuruldu; Gemini anahtarı çalıştı ("Anahtar çalışıyor").
- Teşhis için (commit edildi, henüz derlenip kurulmadı): kısayol basışı, pencere odağı (SetForegroundWindow sonucu) ve sohbet açılma/kapanma nedeni (`chat_log`: open/close/esc/blur/hidden) loga yazılıyor; varsayılan kısayol `Ctrl+Alt+C`.

### Kararlar
- Varsayılan sohbet kısayolu `Ctrl+Alt+C` (Ctrl+Alt+Space'i Claude masaüstü uygulaması kullanıyor).
- Modeller: `gemini-3.8-flash`, `claude-haiku-5-5`, `gpt-6-luna`; OpenAI'ye `store: false`.
- Her gönderim ayrı kimlik alır (Durdur kaybolmasın); 2 dk veri gelmezse "sunucu hatası".
- Masaüstü kedisi istenmiyor.

### Sıradaki işler
1. Sohbet kısayolu bir kez açıyor, sonra açmıyor: teşhisli sürümü derle (`npm run tauri build -- --no-bundle`), kur, kullanıcı birkaç kez denesin, Masaüstüne kopyalanan `nectar.log`'da `hotkey:`, `keyboard focus:`, `chat ui` satırlarına bak. Şüphe: pencere odağı (blur) ya da SetForegroundWindow'un ikinci seferde reddedilmesi. Çentik akıllı modda olduğu için ekran denetimiyle görülemiyor.
2. Sohbetin kalanını gerçek anahtarla dene: akış, Durdur, Esc ile kapatıp açma, internetsiz, yanlış anahtar, PDF'i "Soru sor"a bırakma, Claude/ChatGPT.
3. Sonra `kedi-maskot` dalını main'e birleştirip sürüm yayını (kullanıcı onayıyla); "Cyexs Dev." oturumuna bildir.
4. Ertelenen küçükler: sohbet açıkken bildirimler gösterilmiyor; başka ekranda silinen sohbet geri gelebilir; akış ortasında kopan bağlantı İngilizce uyarı veriyor; "Tümünü sil" onaysız.
5. Eski askıdakiler: klasör yığınından sürükleme, siyah ekran, Win10 testi.

## 2026-11-23 oturumu (dal: `kedi-maskot`, main'e birleştirilmedi, push yok)

### Yapılanlar
- Coucou (github.com/Louis-CFM/coucou, kod MIT, Mochi karakteri/görselleri lisans dışı) araştırıldı; kedi maskot + çentikten AI sohbet seçildi. Tasarım: `docs/superpowers/specs/2026-11-23-coucou-ozellikleri-design.md`, plan: `docs/superpowers/plans/2026-11-23-kedi-maskot.md`, ajan defteri: `.superpowers/sdd/2026-11-23-kedi-maskot/progress.md`.
- Tam ekran: dock/çentik her modda gizleniyor (139047c); asıl neden Chrome video tam ekranının maximized+caption stili, client alanı ekranı kaplıyorsa tam ekran sayılıyor (fb90b13). Kullanıcı doğruladı: YouTube tam ekran oluyor.
- Kedi: çentikte, tepkiler (1 tık sev, 2 hızlı kız, 3 hızlı baş dönmesi, 2 sn üstünde kalp, boşta kaşınma), gardırop, masaüstü kedisi, "Kediyi göster" ayarı.
- Kedi görünüşü: 3D (Blender) ve piksel reddedildi; Coucou motoru üzerine kodla çizilen kafa (`src/mascot/catEngine.ts`, MIT başlığı korunuyor), 5 renk (`nectar-cat-color`), kendi kıyafetlerimiz: cadı şapkası, yılbaşı şapkası, altın kordonlu fes.
- Test exe: `src-tauri/target/release/cyexs.exe` (12:55 derlemesi, son kod).

### Kararlar
- Kedi yalnızca kafa; Mochi'ye benzememeli; Coucou görsel/ses/kıyafeti kopyalanmaz.
- Bayramlık yalnızca Ramazan/Kurban Bayramı; uyuma = çentiğe 10 dk dokunulmaması.
- Kaspersky her Rust derlemesinde yeniden duraklatılmalı (geri açılınca build script exe'lerini siliyor).

### Sıradaki işler
1. Masaüstü kedisi: sürükleyince kayboluyor; pencere oluşuyor ama gizli kalıyor ve yerine taşınmıyor (`CyexsDock Cat` vis=False, sol üstte). Masaüstündeki `nectar.log`'a bak.
2. Kaspersky penceresi -25600,-25600'de kalıyor, ekrana gelmiyor; CyexsDock ekran dışı pencere kurtarma bunu yakalamıyor olabilir, aynı logda kontrol et.
3. Siyah ekran (bugün ~12:45, test sürümü açıkken; dock kapatınca düzeldi): logda büyük pencere kaydı yok; tahmin: saydam çentik+dock pencereleri siyaha döndü. Kullanıcıdan o anki işlemi öğren.
4. Kedinin çentikte, gardırobun ve masaüstü kedisinin gerçek uygulamada denenmesi (renkler, kıyafetler, tepkiler).
5. Masaüstü gardırobu küçük kediyi kapatıyor (ertelendi).
6. AI sohbet (spec bölüm 2) için plan yazılmadı.
7. Bitince dalı main'e birleştirme ve sürüm yayını kullanıcı onayıyla.

## 2026-11-21 oturumu

### Yapılanlar
- Kendi exe filtresi düzeltildi: "cyexs.exe" artık tam dosya adıyla eşleşiyor (`services.rs` `ends_with("\\cyexs.exe")`, `Dock.tsx` regex). tikcyexs.exe gibi uygulamalar Dock'ta görünüyor; kullanıcı doğruladı.
- `tsc --noEmit` temiz geçti.
- v1.10.9 GitHub'a yayınlandı (setup 7,2 MB, portable zip 10,1 MB).
- Kaspersky, cargo build script exe'lerini `HEUR:Exploit.Win32.Convagent.gen` diye engelledi. Çözüm: korumayı ~30 dk duraklat, `src-tauri/target/release/build/<crate>` klasörlerini sil, yeniden derle.

### Kararlar
- Kaspersky klasör istisnası davranış izlemeyi kapsamıyor; derlemede duraklatma kullanılacak.

### Sıradaki işler
1. "Cyexs Dev." oturumuna 1.10.9 bildirildi; sitede güncellendiğini kontrol et.
2. Kaspersky arayüzü küçültülmüş halde takılıp açılmadı; tekrarlarsa nedenine bak (Dock'tan bağımsız çıktı).
3. 2026-11-20 listesindeki işler sürüyor.

## 2026-11-20 oturumu

### Yapılanlar
- Windows 10 uyumu: pencere önizlemesi sarı çerçeve çıkarsa `PrintWindow`'a düşüyor (`src-tauri/src/capture.rs`).
- Özel kurucu (`installer-app`): Mica yoksa bulanık arka plan; WebView2 yoksa uyarı ve indirme teklifi. Not: yayınlanan NSIS kurulumu bu kurucuyu kullanmıyor.
- Klasik müzik çalar yenilendi: düğmeler başlığın yanında, ses çubuğu yerine tutamaçlı ilerleme çubuğu + şarkı süresi, ses fare tekerleğinde, çentik 340 → 460px.
- Albüm kapağına ⇄ rozeti ve "Oynatıcı görünümünü değiştir" ipucu (6 dil).
- v1.10.8 yayınlandı; "Cyexs Dev." oturumuna indirme bilgisi gönderildi.
- Site görselleri `../site-gorselleri/` altında (dock şeridi + kullanıcının verdiği 8 ekran).
- Siyah pencere olayı (2026-11-19 22:17) logda Claude'un ekran görüntüsü aracıyla aynı ana denk geldi; uygulama hatası bulunmadı.

### Kararlar
- Her gerçek yayından sonra "Cyexs Dev." oturumuna sürüm, dosya adı ve boyut gönderilecek.
- Ekran görüntüsünde şehir adı bulanıklaştırılacak; görseller sitede reklam tasarımı gibi kullanılacak.

### Sıradaki işler
1. Win10 makinede gerçek test (hiç denenmedi).
2. Dock tıklamasının logda 2-3 kez aynı milisaniyede görünmesi: tek tıklamada çift işlem mi, kontrol et.
3. Klasör yığınından dosya sürükleme hatası (askıda).
4. Müzik denetimi için site görseli (yeni klasik görünümle).
5. Acrylic pencerelerin Win10'da sürüklerken takılması.
