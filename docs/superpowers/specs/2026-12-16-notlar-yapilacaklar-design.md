# Notlar ve Yapılacaklar: tasarım

Tarih: 2026-12-16. Durum: onay bekliyor.

## Amaç ve neden

CyexsDock'u indirenlerin PixelPerch ve Nectar yerine onu seçmesi. İki rakipte de not ya da
yapılacaklar var (PixelPerch: notch'ta iki sekme; Nectar 1.13: takvim penceresinde yapılacaklar).
Bizde ikisi de yok. Kullanıcı kararı: **rakiplerdekiyle aynı kapsam, yapay zekâ bağlantısı yok**
(büyüme ve performans kaygısı).

## Hedefler

- Notch'ta tek panel: **Notlar | Yapılacaklar** sekmeleri.
- Notlar: birden çok kısa not, yazarken kendiliğinden kaydedilir.
- Yapılacaklar: tik atılan işler; isteğe bağlı gün ve saat; geciken kırmızı; bitenler katlanır.
- Günü olan, bitmemiş işler takvimde görünür; saati olanlar vaktinde notch'ta hatırlatılır.
- Altı dilde çalışır (tr, en, de, es, fr, ar).

## Hedef olmayanlar

- Yazılan metinden tarih anlama ("kira cuma"). Kullanıcı hazır düğmeleri seçti.
- Tekrarlayan işler, alt görevler, etiketler, öncelik, sürükleyerek sıralama.
- Bulut eşitleme, başka cihazlar.
- Notlarda zengin metin (kalın, liste); düz metin.
- Notch'un genel yapısının değişmesi (aşağıda "Ayrı proje").

## Başarısızlık sayılacaklar

- Boştaki işlemci ya da bellek kullanımının fark edilir artması (panel kapalıyken iş yapmamalı).
- Yazılan notun kaybolması (kapatma, çökme, iki monitördeki notch'un birbirinin üstüne yazması).
- Notch'ta bir panel daha olduğu için gezinmenin zorlaşması.

## Kısıtlar

- Kayıt, mevcut `save_setting` ile `settings.json`'a gider; değişiklik diğer pencerelere ayar
  izleyicisiyle yayılır (takvim etkinlikleri gibi).
- Takvim kodunun mantığına dokunulmaz; yalnızca bir veri kaynağı eklenir.
- Yeni npm ya da Rust paketi yok. Saf fonksiyonlar `bun test` ile test edilir.

## Yaklaşımlar

1. **Ayrı yapılacaklar listesi, takvim altyapısını kullanarak** — SEÇİLDİ. Kendi ayar anahtarı;
   takvime küçük bir dönüştürücü; hatırlatma mevcut hatırlatma yolundan.
2. İşleri takvim etkinliği olarak kaydetmek: günsüz iş etkinlik değil, takvimin her yerinde istisna
   gerekir; takvimin düzenleme penceresi işleri bozabilir. Elendi.
3. Nectar'ın kodunu almak: işleri Rust'ta ayrı dosyada tutuyor, bizim kayıt/eşitleme düzenimize
   uymuyor. Elendi; yalnızca arayüz fikri alınabilir.

Gün verme için de üç yol konuşuldu (hazır düğmeler / yazarak / ikisi); kullanıcı **hazır düğmeleri**
seçti.

## Kullanıcının verdiği kararlar

- Yer: notch'ta tek panel, iki sekme.
- Gün verme: `Bugün` `Yarın` `Bu hafta` `📅 Tarih seç` düğmeleri, isteğe bağlı saat.
- Yapım: 1. yaklaşım.

## Tasarım

### Panel

- Yeni panel kimliği `notes`, `DEFAULT_PANEL_ORDER`'ın sonuna eklenir; ayarlardaki panel
  sıralamasında ve aç/kapa listesinde kendiliğinden çıkar. Varsayılan: açık.
- Üstte iki sekme; son seçilen sekme hatırlanır (`cyexs-notes-tab`).
- Panel genişliği takvim paneliyle aynı aralıkta.

```
┌──────────────────────────────────────┐
│  Notlar   ▸Yapılacaklar               │
│  ○ Kirayı öde              Cuma   🔴  │
│  ○ Diş randevusu      Yarın 09:30     │
│  ○ Ekmek al                           │
│  ✓ 2 bitti ▾                          │
│  [ Yeni iş...                      ]  │
│  [Bugün] [Yarın] [Bu hafta] [📅] ⏰    │
└──────────────────────────────────────┘
```

### Yapılacaklar

- Kayıt: `cyexs-todos` → `Todo[]`.
  `Todo = { id, text, due?: { day: "YYYY-MM-DD", time?: "HH:MM" }, done: boolean, doneAt?: number, addedAt: number }`
- Ekleme: metin kutusuna yaz, Enter. Altındaki düğmeler seçiliyse gün onlardan gelir.
  - `Bugün`, `Yarın`: o gün.
  - `Bu hafta`: haftanın son günü (haftanın başladığı gün ayarı `WEEK_START_KEY`'e göre);
    bugün zaten son günse bugün.
  - `📅`: küçük ay görünümünden gün seçimi.
  - `⏰`: isteğe bağlı saat (gün seçilmeden açılmaz).
  - Seçili düğmeye tekrar basmak günü kaldırır.
- Sıralama: açık işler önce. Günü olanlar zamanına göre (saati olmayan, o günün saatli işlerinden
  sonra), ardından günsüzler en yeni en üstte. Bitenler en sonda, "N bitti" başlığı altında
  katlanır, en yeni biten en üstte; "Bitenleri temizle" düğmesi.
- Durum: günü geçmiş ve bitmemiş → kırmızı. Saati geçmiş ama günü bugün → kırmızı.
- Düzenleme: satıra tıkla → metin ve gün yerinde değişir; çöp kutusu siler.
- Sınır: en fazla 300 iş, iş başına 500 karakter.

### Notlar

- Kayıt: `cyexs-notes` → `Note[]`, `Note = { id, text, updatedAt }`.
- Liste: başlık ilk dolu satır, en son yazılan en üstte; boş notlar listelenmez ve kaydedilmez.
- Not açılınca düz metin kutusu; yazarken 600 ms gecikmeyle kaydedilir, panel kapanınca ve pencere
  gizlenince hemen kaydedilir.
- Yeni not, sil (onaylı), listeye dön.
- Sınır: en fazla 100 not, not başına 20.000 karakter.
- İki monitördeki notch aynı notu açmışsa son yazan kazanır; açık olan nota dışarıdan gelen
  değişiklik, o not düzenlenmiyorsa yansıtılır, düzenleniyorsa yazana kadar bekletilir.

### Takvim ve hatırlatma

- Günü olan, bitmemiş işler takvime ayrı bir kaynak olarak gider (`__todos`), işaretli bir
  satır olarak; takvimden yalnızca görülür, tıklanınca notch'taki Yapılacaklar açılır.
- Saati olan işler, vakti gelince takvim hatırlatmalarıyla aynı notch bildirimiyle hatırlatılır.
  Saati olmayanlar hatırlatılmaz, yalnızca gün bitince kırmızı olur.
- İş bitince ya da silinince takvimden ve bekleyen hatırlatmadan düşer.

### Performans

- Panel kapalıyken bileşen yüklenmez, zamanlayıcı yok. Hatırlatma, takvim hatırlatmalarının mevcut
  30 saniyelik kontrolüne eklenir; yeni zamanlayıcı yok.

### Dil

- Yeni metinler altı dil dosyasına eklenir. Gün adları ve tarihler mevcut tarih biçimlendiriciyle.

### Test

- Saf fonksiyonlar `src/todos.ts` ve `src/notes.ts` içinde, `bun test` ile: sıralama, "Bu hafta"
  günü (farklı hafta başları), gecikme durumu, takvime dönüştürme, hatırlatma seçimi, sınırlar,
  bozuk kayıt temizleme.
- Arayüz elle denenir: ekle, bitir, sil, gün ver/kaldır, iki monitör, dil değiştirme.

## Kurucuya bırakılanlar

- Simge ve renk seçimi (mevcut panel simgeleriyle uyumlu).
- Ay görünümü bileşeninin takvimdeki mevcut bileşenden mi uyarlanacağı.

## Ayrı proje (bu tasarımın dışında)

Kullanıcı PixelPerch'in notch sistemini daha çok beğendiğini söyledi. Notch'un genel yapısı
(panel geçişi, görünüm) ayrı bir tasarım konusu; bu panel ona taşınabilecek şekilde kendi
bileşeninde tutulur.
