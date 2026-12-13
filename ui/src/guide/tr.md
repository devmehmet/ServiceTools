# ServiceTools Kullanım Kılavuzu

## Başlarken

ServiceTools, SOAP/WSDL servislerini çağırmak ve test etmek için bir masaüstü istemcisidir. Her proje diskte düz bir klasördür; Git'e koyup ekibinizle paylaşabilirsiniz.

İlk açılışta **başlangıç ekranı** gelir:

- **Yeni proje** — proje adını sorar, sonra klasörün oluşturulacağı yeri seçersiniz.
- **Proje aç** — daha önce oluşturulmuş bir proje klasörünü açar.
- **SoapUI projesi içe aktar** — SoapUI `.xml` projesini ServiceTools projesine çevirir (servisler, request'ler, değişkenler). Bitince aktarılanların özeti ve varsa notlar gösterilir.
- **Dışa aktarılmış projeyi içe aktar** — tek dosya olarak dışa aktarılmış (`.stproj.yaml`) bir projeden yeni proje klasörü oluşturur.
- **Son projeler** — tek tıkla yeniden açılır.

Bir proje açıkken aynı işlemlere üst çubuktaki **proje adı ▾** menüsünden ulaşırsınız. Bu menüde ayrıca son projeler, **Proje ayarları**, **Tek dosya olarak dışa aktar**, **SoapUI projesi olarak dışa aktar**, **Diskten yeniden yükle** ve **Projeyi kapat** bulunur.

Tipik bir akış:

1. **+ WSDL ekle** ile servisi ekleyin.
2. Soldaki ağaçta operasyonun altındaki **Request 1**'e tıklayın.
3. Gövdedeki `?` yerlerini doldurun ve **▶ Gönder**'e (Ctrl+Enter) basın.
4. Değişiklikleri **Kaydet** (Ctrl+S) ile kaydedin.

## Ekran düzeni

- **Üst çubuk:** aynı zamanda pencerenin başlık çubuğudur (sürükleyerek pencereyi taşırsınız, çift tıklayınca ekranı kaplar). Soldan: **☰** ana menü, proje menüsü, **+ WSDL ekle**, **Ortam** seçimi, **Ortamlar…**, **Log**, **?** bu kılavuz ve ayarlar için **dişli** simgesi.
- **Ana menü:** **☰**'a tıklayınca ya da tek başına **Alt**'a basınca üst çubukta **Dosya / Görünüm / Yardım** belirir. Klavye kısayolları ve Hakkında **Yardım** altındadır.
- **Sol panel:** servis, operasyon ve request ağacı ile test suite'leri.
- **Sağ panel:** açık sekmeler. Her request ve test suite kendi sekmesinde açılır.
- **Log paneli:** HTTP trafiği. **Log** düğmesi ya da Ctrl+L ile açılıp kapanır.

Panellerin arasındaki çizgiyi sürükleyerek boyutlarını değiştirebilirsiniz.

## WSDL ve servisler

### WSDL ekleme

**+ WSDL ekle**'ye basın; bir URL yazın ya da **Gözat…** ile dosya seçin. WSDL'in import/include ettiği tüm şemalar indirilip projeye kaydedilir, böylece proje çevrimdışı da çalışır. WSDL'deki her SOAP binding ağaçta bir servis olur. Her operasyon için WSDL'den örnek gövdeli bir **Request 1** oluşturulur.

Örnek gövdelerin nasıl üretileceğini **⚙ Ayarlar**'dan seçersiniz: opsiyonel elemanlar eklensin mi, `Optional`, `CHOICE` gibi yorumlar eklensin mi.

### Servis ayarları

Servise çift tıklayın ya da sağ tıklayıp **Servis ayarları**'nı seçin:

- **Genel:** binding ve endpoint listesi (her satıra bir adres; ilki varsayılandır). Ortama özel endpoint'ler **Proje ayarları → Ortamlar**'da ayarlanır.
- **Header'lar:** bu servisin tüm request'leriyle gönderilen HTTP header'ları. Request'te aynı adlı bir header varsa request'teki geçerli olur.
- **Varsayılan auth:** request'ler "Servisten devral" seçiliyken bu kimlik doğrulama kullanılır.

### Tanımı güncelleme

Servis değiştiğinde servise sağ tıklayıp **Tanımı kaynaktan güncelle**'yi seçin. Uygulama WSDL'i yeniden indirir ve eskisiyle karşılaştırır. Değişen, eklenen ve kaldırılan operasyonları listeler; isterseniz eski ve yeni örneği yan yana görebilirsiniz.

- Kendi yazdığınız request'lere **asla dokunulmaz**. Değişikliklerden etkilenebilecek olanlar eksik ya da artık olmayan elemanlarıyla birlikte listelenir.
- **Request 1**'i hiç değiştirmediyseniz yeni tanımdan yeniden üretilir. Değiştirdiyseniz üç seçenek sunulur: kendi halini yedekleyip yeni örneği yazmak, üzerine yazmak ya da kendi halini korumak.
- Yeni operasyonlara Request 1 eklenir. WSDL'den kaldırılan operasyonlar ağaçtan gizlenir, ama dosyaları diskte kalır.
- Binding'in adı değiştiyse servisin hangi yeni binding'e eşleneceği sorulur. Request'ler yerinde kalır.

Güncellemeden önce o servisin açık sekmelerinde kaydedilmemiş değişiklik varsa kaydetmeniz istenir.

### Servisi kaldırma

Servise sağ tıklayın → **Servisi kaldır**. Servis, tüm request'leriyle birlikte projeden ve diskten silinir.

## Proje ağacı

- **Filtrele…** kutusu servis, operasyon, request ve test adlarında arar. Filtre varken eşleşen her şey açık gösterilir.
- **Nişangâh — Açık sekmeyi ağaçta göster:** üzerinde çalıştığınız sekmenin ağaçtaki yerini açar ve onu seçer. Filtre o satırı gizliyorsa filtre temizlenir.
- **Tümünü genişlet / Tümünü daralt** (birbirinden uzaklaşan / yaklaşan oklar): ağacın tamamını açar ya da kapatır.
- Servise sağ tıklayınca **Altındakileri genişlet** servisi ve tüm operasyonlarını açar, **Daralt** kapatır.
- Bir request'e tıklayınca sekmesinde açılır. Kaydedilmemiş değişikliği olan request'lerin yanında **●** görünür.
- Bazı ortamlar için ayrı body'si olan request'lerde o ortamların adları rozet olarak görünür.

Sağ tık menüleri:

- **Operasyon:** Yeni request. Operasyonun yanındaki **+** düğmesi de aynı işi yapar.
- **Request:** Aç, Favorilere ekle, Klonla (Ctrl+D), Yeniden adlandır (F2), Test suite'e ekle…, Sil.

Ağaçta seçili bir request üzerindeyken **Enter** açar, **F2** yeniden adlandırır, **Delete** siler.

### Favoriler

Sık kullandığınız request'leri ve test suite'leri ağacın en üstündeki favoriler bölümüne ekleyebilirsiniz:

- Request'e ya da suite'e sağ tıklayıp **Favorilere ekle**'yi seçin. Ağacın en üstünde **⭐ Favoriler** bölümü belirir.
- Sırayı değiştirmek için öğeyi fareyle tutup istediğiniz yere sürükleyin. Sağ tık menüsündeki **Yukarı taşı / Aşağı taşı** da aynı işi yapar.
- Listeden çıkarmak için **Favorilerden çıkar**'ı seçin.
- Favoriler bilgisayarınıza özeldir, Git'e girmez. Request ya da suite yeniden adlandırılınca favori onu takip eder.

## Request düzenleme

Request sekmesinin üst kısmı:

- **Endpoint** kutusu: boş bırakırsanız gri gösterilen adres kullanılır. Öncelik sırası: request'teki adres → seçili ortamın endpoint'i → servisin ilk endpoint'i.
- **▶ Gönder** (Ctrl+Enter). Gönderim sürerken düğme **İptal**'e dönüşür.
- **Kaydet** (Ctrl+S). Yalnızca değişiklik varsa etkindir.
- **Kopyala ▾**: request'i **curl (bash)** ya da **PowerShell** komutu olarak panoya kopyalar. Bu komutlar gerçek kimlik bilgilerini içerir; paylaşırken dikkat edin.
- **Kamera ▾**: request'in görüntüsünü PNG olarak oluşturur. Varsayılan olarak istek ve yanıt yan yana gelir; sadece istek ya da sadece yanıt da seçilebilir. Görüntünün üstünde WSDL'deki servis › metot adı (request'e verdiğiniz ad değil), URL, gönderilme zamanı (saat dilimiyle) ve status code yer alır; altında request ve response içerikleri gelir. Görünenle sınırlı değildir, XML'in tamamını içerir; çok uzun gövdeler 600 satırdan sonra kesilir. **Panoya kopyala** ile istediğiniz yere Ctrl+V ile yapıştırabilir ya da **PNG olarak kaydet** ile dosyaya yazabilirsiniz. Kısayol: **Ctrl+Shift+C** (yan yana, panoya). Gönderilen gövdede değişkenlerin değerleri ve WS-Security bilgileri açık olarak görünür; paylaşırken dikkat edin.

### Alt sekmeler

- **Request:** XML gövde editörü. Ayrıntılar aşağıda.
- **Header'lar:** bu request'e özel HTTP header'ları. Her satır bir onay kutusuyla açılıp kapatılabilir. Değerlerde `${ad}` gibi değişkenler kullanılabilir.
- **Auth:** kimlik doğrulama. Ayrıntılar **Kimlik doğrulama** bölümünde.
- **Değişkenler:** yalnızca bu request için geçerli değişkenler. Ortam ve proje değişkenlerini ezer. Burada seçili ortamdaki geçerli değerleri ve nereden geldiklerini de görürsünüz.
- **Response'tan al:** response'tan değer çekme kuralları. Ayrıntılar **Response'tan değer alma** bölümünde.
- **Seçenekler:** bu request'e özel zaman aşımı (saniye). Boşsa ayarlardaki varsayılan kullanılır.
- **Önizleme:** gönderilecek isteğin son hali: değişkenler çözülmüş, auth header'ları ve WS-Security eklenmiş olarak. Gizli değerler varsayılan olarak maskelidir; **Gizli değerleri göster** ile açabilirsiniz. Nonce, Created ve Timestamp gönderim anında yeniden üretilir.

### XML editörü

- **Biçimlendir** (Ctrl+Shift+F) XML'i düzenli girintiler.
- **Yeniden üret** gövdeyi WSDL'den yeni üretilen örnekle değiştirir. Önce onay istenir.
- `${ad}` biçimindeki değişkenler renklendirilir. Üzerine gelince değeri ve nereden geldiği görünür. Tanımlı olmayan değişkenler ayrıca işaretlenir.
- Ctrl+F ile arama/değiştirme yapılır; Ctrl+Z geri alır. Sekmeler arasında geçince geri alma geçmişi korunur.
- **Sağ tık menüsü:** Kes, Kopyala, Yapıştır, Tümünü seç, Tümünü kopyala ve **Dosyayı Base64 olarak ekle**. Bu sonuncusu seçtiğiniz dosyanın Base64 içeriğini imlecin olduğu yere yazar; ek dosya gönderen servisler için kullanışlıdır.

### Request işlemleri

- **Klonla** (Ctrl+D): request'in bir kopyasını oluşturur.
- **Yeniden adlandır** (F2): ad dosya adı olarak kullanıldığından `< > : " / \ | ? *` gibi karakterler kabul edilmez.
- **Sil:** request'in dosyasını siler. Geri alınamaz.

## Response

Gönderdikten sonra sağ tarafta response görünür. Üstte HTTP durumu, süre (ms) ve boyut yazar. SOAP Fault ve bağlantı hataları ayrıca belirtilir.

Görünümler:

- **Response:** biçimlendirilmiş XML.
- **Ham:** sunucudan gelen gövde, olduğu gibi.
- **Header'lar:** response header'ları. Sağ tıklayarak değeri, adı, `ad: değer` satırını ya da tüm header'ları kopyalayabilirsiniz.
- **Gönderilen:** gerçekten gönderilen istek (URL, header'lar ve gövde).

**Kopyala** düğmesi o an görünen içeriği panoya kopyalar.

Response XML'inde bir elemana sağ tıklayıp **Değişkene ata…**'yı seçerseniz, o elemanın yolu için hazır bir **Response'tan al** kuralı eklenir.

## Ortamlar ve değişkenler

### Ortamlar

Ortamlar (ör. DEV / TEST / PROD) endpoint'ler ve değişkenler arasında tek tıkla geçiş yapmanızı sağlar. Üst çubuktaki **Ortamlar…** ya da **Proje ayarları → Ortamlar** ile yönetilir. Her ortam için:

- **Endpoint'ler:** her servis için o ortamın adresi. Boş bırakılırsa servisin varsayılan endpoint'i kullanılır. Adreslerde `${değişken}` kullanılabilir.
- **Değişkenler:** o ortama özel değerler.

Etkin ortamı üst çubuktaki **Ortam** listesinden seçersiniz.

### Değişkenler

Gövdede, endpoint'te, header'larda ve auth alanlarında `${ad}` yazarak değişken kullanabilirsiniz. Aynı ad birden fazla yerde tanımlıysa, aşağıdaki listede **sonra gelen öncekini ezer**:

1. Proje değişkeni
2. Proje yerel değeri
3. Ortam değişkeni
4. Ortam yerel değeri
5. Response'tan alınan değer (bu oturum)
6. Request değişkeni

Proje değişkenleri **Proje ayarları → Değişkenler** sekmesinde tanımlanır. Bir değişkenin seçili ortamda hangi değeri aldığını ve nereden geldiğini görmek için request'in **Değişkenler** sekmesine bakın.

### Yerel (gizli) değerler

Şifre ve token gibi değerleri **Yerel değerler** altına girin. Bunlar yalnızca bu bilgisayarda, `project.local.yaml` dosyasında tutulur. Git bu dosyayı yok sayar ve dışa aktarmaya dahil edilmez. Önerilen kullanım: auth alanına `${şifre}` yazıp değerini yerel değer olarak girmek.

## Kimlik doğrulama

Request'in **Auth** sekmesinde şu seçenekler vardır:

- **Servisten devral:** servisin varsayılan auth'u kullanılır.
- **Kimlik doğrulama yok**
- **Auth profili:** projede tanımlı paylaşılan bir profil kullanılır.
- **Özel:** bu request'e özel ayar.

Desteklenen türler:

- **HTTP Basic:** kullanıcı adı ve şifre.
- **Bearer token**
- **WS-Security UsernameToken:** kullanıcı adı, şifre, şifre tipi (düz metin ya da digest) ve isteğe bağlı Timestamp süresi. Gönderimde SOAP Header'a eklenir.

**Auth profilleri** (**Proje ayarları → Auth profilleri**) birçok request'in aynı kimlik bilgilerini paylaşmasını sağlar.

## Ortama özel body

Bir request bazı ortamlarda farklı bir gövde göndermeliyse, Request editörünün üstündeki çiplerden ortamı seçin ve **… için ayrı body oluştur**'a basın.

- **Varsayılan** çipi tüm ortamların ortak gövdesidir.
- Ayrı body'si olan ortam seçiliyken **▶ Gönder** düğmesinde o ortamın adı görünür.
- **Varsayılanla karşılaştır** iki gövdeyi yan yana gösterir. **… body'sini kaldır** o ortamı yeniden varsayılan gövdeye bağlar.
- Silinmiş bir ortamın body'si siz kaldırana kadar saklanır ve ayrıca işaretlenir.

## Response'tan değer alma

Bir response'taki değeri (ör. login token'ı) sonraki isteklerde kullanmak için request'in **Response'tan al** sekmesine kural ekleyin:

- **Değişken:** değerin yazılacağı değişkenin adı.
- **Kaynak** ve **Yol / ifade:**
  - **Element:** `soap:Body` altındaki yol, namespace'ten bağımsız. Örnekler: `LoginResponse/Token`, `//Token`, `Items/Item[2]/Id`, `Header/…`
  - **XPath:** XPath 1.0. Örnekler: `//Item[Price > 10]/Id`, `count(//Item)`
  - **Regex:** ham gövdede aranır. Varsa ilk yakalama grubu alınır.
  - **Header:** response header'ının adı.
  - **HTTP status**
- **Son response'taki değer** sütunu, kuralın son response'tan hangi değeri alacağını hemen gösterir.

Alınan değerler o oturum boyunca, o ortam için değişken olarak saklanır ve tanımlı değerleri ezer. Böyle değerler varken üst çubukta **⟳ response'tan N değer** göstergesi çıkar. Tıklayınca **Güncel değerler** listesi açılır. Buradan her değeri:

- **Sıfırla:** tanımlı değere dönülür.
- **Yerel değer yap:** `project.local.yaml`'a yazılır (Git'e girmez).
- **Ortama yaz:** `project.yaml`'a yazılır (projeyle paylaşılır).

Kalıcı yapılmayan değerler uygulama kapanınca silinir.

## Test suite'ler

Test suite'ler birden çok request'i sırayla çalıştırır ve sonuçlarını koşullara göre kontrol eder.

### Oluşturma

- Ağaçta **Test suite'ler** başlığındaki **+** ile yeni suite oluşturun.
- Bir request'e sağ tıklayıp **Test suite'e ekle…** ile onu bir suite'e test case olarak ekleyin. Suite editöründeki **Test case ekle** de aynı işi yapar.
- Suite'e sağ tıklayarak yeniden adlandırabilir ya da silebilirsiniz. Suite'i silmek, çağırdığı request'leri etkilemez.

### Test case

Her case bir request'i çağırır. Ayarları:

- **Ad**, **Devre dışı**
- **Çağrılan:** hangi request'in çalıştırılacağı. **Request'i aç** onu sekmesinde açar.
- **Ortam:** case suite'in ortamında çalışır ya da kendi ortamına sabitlenebilir (📌).
- **Request body:** varsayılan olarak request'in güncel gövdesi gönderilir. **Bu test için özelleştir** ile case'e özel bir kopya oluşturabilirsiniz. Kaynak request sonradan değişirse uyarı çıkar; neyin değiştiğini görebilir, uyarıyı kapatabilir, kopyayı **Request'e geri yaz**abilir ya da **Referansa dön**ebilirsiniz.
- **Response'tan al:** burada alınan değerler aynı çalıştırmadaki sonraki case'lerde kullanılabilir, ör. önce login olup token'ı sonraki çağrılarda kullanmak.

### Koşullar

**Test başarılıdır, eğer** bölümüne koşul ekleyin:

- **HTTP status**, **Element** değeri, **SOAP Fault** var/yok, **Yanıt süresi**, **Body** metni, **Response header'ı**
- Karşılaştırmalar: eşittir, eşit değil, içerir, içermez, regex ile eşleşir, var, yok, <, ≤, >, ≥
- **VE / VEYA** grupları ve iç içe gruplarla `A VE (B VEYA C)` gibi koşullar kurabilirsiniz. Her koşulun **Diğer** menüsünde çoğaltma, gruba alma ve taşıma vardır.
- Koşul yoksa test, HTTP status 400'ün altındaysa ve SOAP Fault yoksa başarılı sayılır.
- Düzenlerken ✓/✗ işaretleri son response'a göre anında güncellenir. **Son response** listesinde bir değerin yanındaki **+** ile o değeri şart koşan bir koşul eklenir.
- Değerlerde, eleman yollarında ve header adlarında `${değişken}` kullanılabilir. Değişkenler case'in request'i gönderilirken nasıl çözülüyorsa öyle çözülür: ortam değişkenleri, önceki case'lerden response ile alınan değerler, request değişkenleri. Tanımlı olmayan bir değişken olduğu gibi kalır ve koşul başarısız olur.

### Koşulları metin olarak yazmak (Hurl)

Koşullar bölümünün üstündeki **Görsel / Metin (Hurl)** geçişiyle aynı koşulları metin olarak düzenleyebilirsiniz. Söz dizimi, API testlerinde yaygın kullanılan **Hurl** aracının assert söz dizimidir:

```
status == 200
xpath "//Fault" not exists
duration < 1000
xpath "GetCustomerResponse/Customer/Id" == "${customerId}"
xpath "//Email" exists
header "Content-Type" contains "xml"
body not contains "Exception"
any {
  xpath "//Code" == "00"
  xpath "//Code" == "01"
}
```

- Her satır bir koşuldur; satırlar **VE** ile bağlanır. `any { … }` **VEYA**, `all { … }` **VE** grubudur ve iç içe yazılabilir.
- Sorgular: `status`, `duration` (ms), `body`, `header "Ad"`, `xpath "yol"`. `xpath "//Fault" not exists` SOAP Fault olmamalı demektir.
- Karşılaştırmalar: `==`, `!=`, `<`, `<=`, `>`, `>=`, `contains`, `not contains`, `matches "regex"` (ya da `/regex/`), `startsWith`, `endsWith`, `exists`, `not exists`.
- Değerler tırnak içinde yazılır; sayılar tırnaksız olabilir. `#` ile başlayan kısım yorumdur.
- `xpath` içine uygulamanın kısa, namespace'siz yollarını yazabilirsiniz (`GetCustomerResponse/Customer/Id`, `//Id`, `Items/Item[2]`).
- Hurl'den bir **[Asserts]** bölümü olduğu gibi yapıştırılabilir: `HTTP 200` satırı, `{{değişken}}` ve `xpath "string(//X)"` biçimleri de anlaşılır. Hurl'ün `jsonpath`, `regex`, `cookie` gibi diğer sorguları ve `| count` gibi filtreleri desteklenmez.
- Hatalı bir satır varsa satır numarasıyla birlikte ne beklendiği yazılır. Hatalar düzelene kadar değişiklik uygulanmaz.

Koşulları başka testlere taşımak için **Koşulları kopyala** ile metni panoya alın, diğer case'te **Yapıştır**'a basın ya da metin moduna yapıştırıp küçük değişiklikleri yapın. Değerleri `${değişken}` olarak yazarsanız aynı metin farklı testlerde değişiklik yapmadan da çalışır.

### Çalıştırma

- **Suite'i çalıştır** (Ctrl+Enter) tüm etkin case'leri sırayla çalıştırır. **Durdur** çalıştırmayı keser.
- Tek bir case için **▶ Çalıştır**'ı kullanın.
- Sonuçlar ağaçta ve suite editöründe ✓ (başarılı), ✗ (başarısız) ve ⊘ (atlandı) olarak görünür.

## Trafik logu

**Log** (Ctrl+L) gönderilen tüm istekleri ve WSDL indirmelerini listeler. Hata sayısı düğmenin üzerinde görünür.

- **Tümü / Sadece hatalar** ve ortam filtresi
- Bir kayıt seçince giden ve gelen header ile gövdeler görünür. 1 MB'tan büyük gövdeler kısaltılır.
- **Temizle** listeyi boşaltır.
- **⚙ Ayarlar → HTTP trafiğini log dosyasına yaz** açıksa kayıtlar ayrıca günlük dosyalara yazılır. Authorization header'ları ve WS-Security şifreleri maskelenir. **Log klasörünü aç** dosyaların bulunduğu klasörü açar.

## Sekmeler

- Orta tık ya da **✕** sekmeyi kapatır. Kaydedilmemiş değişiklik varsa **✕** yerine **●** görünür ve kapatırken sorulur.
- Sekmeye sağ tık: Sekmeyi pinle, Kapat, Diğerlerini kapat, Tümünü kapat, Klonla, Yeniden adlandır.
- Sekmelerin sırasını değiştirmek için sekmeyi tutup sürükleyin.
- **Pinlenen sekmeler** sekme çubuğunun solunda durur ve ✕ yerine 📌 gösterir; 📌'ye tıklamak pini kaldırır. **Diğerlerini kapat**, **Tümünü kapat** ve orta tık pinlenen sekmeleri kapatmaz. Kapatmak için menüden **Kapat**'ı ya da Ctrl+W'yi kullanın.
- Ctrl+PageDown / Ctrl+PageUp sonraki/önceki sekmeye geçer. Ctrl+Shift+T son kapatılan sekmeyi geri açar.
- Farenin geri/ileri yan tuşları (veya Ctrl+Alt+← / →) IDE'lerdeki gibi gezdiğiniz yerler arasında dolaşır: bulunduğunuz sekme ve istek gövdesi ya da yanıttaki satır.
- Sekmeler sığmayınca fare tekerleğiyle yana kaydırabilirsiniz. Sağdaki **▾** tüm açık sekmeleri listeler.
- Açık sekmeler, sekme sırası, pinler, favoriler, seçili ortam ve ağacın açık/kapalı durumu proje başına hatırlanır.

## Ayarlar

**⚙ Ayarlar:**

- **Dil:** Otomatik, English, Türkçe
- **Tema:** Sistem, Açık, Koyu
- **Editör yazı boyutu**
- **Request zaman aşımı:** varsayılan değer. Request'in **Seçenekler** sekmesinden ayrıca değiştirilebilir.
- **Proxy:** ör. `http://proxy:8080`
- **Geçersiz TLS sertifikalarını kabul et:** yalnızca test ortamları için.
- **Örnek üretimi:** opsiyonel elemanlar ve yorumlar.
- **HTTP trafiğini log dosyasına yaz**

## Proje dosyaları ve Git

Bir proje klasörü şunları içerir:

- `project.yaml` — proje ayarları, ortamlar, değişkenler, auth profilleri
- `project.local.yaml` — bu makineye özel gizli değerler (Git'e **girmez**)
- `wsdl/` — indirilen WSDL ve şemaların kopyası
- `services/<servis>/service.yaml` — servis ayarları
- `services/<servis>/<operasyon>/<request>.xml` — request gövdeleri
- `tests/<suite>.yaml` — test suite'leri
- `.servicetools/` — açık sekmeler gibi arayüz durumu (Git'e girmez)

Dosyalar düz metin olduğundan değişiklikleri Git'te rahatça inceleyebilirsiniz. Dosyaları dışarıda değiştirdiyseniz **Diskten yeniden yükle** ile uygulamaya alın.

**Tek dosya olarak dışa aktar** tüm projeyi tek bir `.stproj.yaml` dosyasına yazar. Gizli yerel değerler bu dosyaya dahil edilmez. Karşı taraf bu dosyayı başlangıç ekranındaki **Dışa aktarılmış projeyi içe aktar** ile açar.

### SoapUI'ye aktarma

**proje adı ▾ → SoapUI projesi olarak dışa aktar** projeyi SoapUI'de **Import Project** ile açılabilen bir `-soapui-project.xml` dosyasına yazar.

- **Servisler:** WSDL ve şemalar dosyanın içine gömülür; SoapUI'nin ağa erişmesi gerekmez.
- **İstekler:** Projede ortam varsa her istek her ortam için ayrı kaydedilir: `İstekİsmi-ORTAM`, örneğin `GetCustomer-PROD`. Her kopyada o ortamın endpoint'i, ortama özel gövdesi ve değişken değerleri bulunur. Ortam yoksa istekler kendi adlarıyla kaydedilir. Header'lar ve kimlik doğrulama (Basic, Bearer, WS-Security) da aktarılır.
- **Değişkenler:** Proje değişkenleri SoapUI proje property'si olur ve istekte `${#Project#ad}` olarak kalır. Ortam değişkenleri her kopyaya o ortamın değeriyle yazılır.
- **Gizli değerler:** `project.local.yaml` içindeki değerler dosyaya **yazılmaz**; boş property olarak eklenir. Doldurulması gerekenler aktarım sonunda listelenir.
- **Test suite'ler (isteğe bağlı):** Pencerede **Test suite'leri dahil et** seçiliyse her suite bir TestSuite, her case bir TestCase olur. Testlerin hangi ortamda çalışacağını da seçersiniz; kendi ortamı olan case'ler o ortamı kullanır.
  - Basit koşullar SoapUI assertion'ı olur: HTTP durumu, SOAP Fault, yanıt süresi (Response SLA), Contains / Not Contains, XPath Match.
  - VEYA grupları, header koşulları ve SoapUI'de karşılığı olmayan karşılaştırmalar tek bir **Groovy Script Assertion**'da ServiceTools'taki gibi değerlendirilir.
  - Response'tan değer alma kuralları da bir Script Assertion olur; aldığı değerleri proje property'lerine yazar, sonraki case'ler bunları kullanır.

Dışa aktarma kayıtlı dosyalardan yapılır; kaydedilmemiş değişiklikler dahil edilmez.

## Klavye kısayolları

- **Ctrl+Enter** — Request gönder / suite çalıştır
- **Ctrl+S** — Kaydet
- **Ctrl+D** — Request klonla
- **Ctrl+W** — Sekmeyi kapat
- **Ctrl+Shift+T** — Kapatılan sekmeyi geri aç
- **Ctrl+PageDown / PageUp** — Sonraki / önceki sekme
- **Ctrl+Alt+← / →**, fare yan tuşları — Önceki / sonraki konum
- **Ctrl+Shift+C** — İstek + yanıt görüntüsünü kopyala
- **Ctrl+Shift+F** — XML biçimlendir
- **Ctrl+L** — Trafik logunu göster / gizle
- **F2** — Request'i yeniden adlandır
- **F1** — Bu kılavuzu aç

macOS'ta Ctrl yerine ⌘ kullanılır.
